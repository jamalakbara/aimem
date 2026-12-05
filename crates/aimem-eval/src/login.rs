//! Agent logins inside the sandbox (D55). The user's credential files are
//! never mounted. Each process gets a copy of only what the agent needs
//! (layout and contents from the adapter), without a usable refresh token:
//! a refresh would rotate the token and log the user's own agent out, so
//! the copy makes one impossible. The copy lives in a harness-owned dir
//! outside every writable mount, is mounted read-only into the sandbox's
//! tmpfs home, and is removed after the process ([`sweep`] removes copies
//! left by a harness that was killed).
//!
//! A run whose login would expire before it could end is refused up
//! front (it would only fail); the user then uses the agent once so it
//! refreshes in their own setup.

use crate::run::AgentKind;
use crate::sandbox::SANDBOX_HOME;
use aimem_adapters::headless::SandboxLogin;
use aimem_adapters::{claude_code, codex};
use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Extra validity required on top of a process timeout.
pub const MARGIN: Duration = Duration::from_secs(5 * 60);

/// Where the user's logins are, and the clock (injected, 17 §3).
#[cfg_attr(test, derive(Clone))]
pub struct Logins {
    /// `~/.claude/.credentials.json` (agent runs and the judge).
    pub claude: Option<PathBuf>,
    /// `$CODEX_HOME/auth.json`.
    pub codex: Option<PathBuf>,
    /// Current Unix time in seconds.
    pub now: fn() -> u64,
}

/// Name of the per-process login dir the harness creates.
pub const LOGIN_DIR: &str = "login";

/// A login copy ready to mount; removes it when dropped.
pub struct Installed {
    /// Environment the agent needs.
    pub env: Vec<(String, String)>,
    /// (host copy, path inside the sandbox), for [`crate::sandbox::Policy::files`].
    pub file: (PathBuf, PathBuf),
    dir: PathBuf,
}

impl Drop for Installed {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// Removes login copies a killed harness left behind under the output
/// dir `out`: exactly `{runs,extract}/<id>/login` and
/// `{runs,extract}/<id>/judge/attempt-<n>/login`. Never follows a symlink.
/// Call only while holding [`OutLock`], so no live run is swept.
pub fn sweep(out: &Path) {
    /// Real (not symlinked) subdirs of `p` whose names pass `keep`.
    fn dirs(p: &Path, keep: fn(&str) -> bool) -> Vec<PathBuf> {
        if !std::fs::symlink_metadata(p).is_ok_and(|m| m.is_dir()) {
            return vec![];
        }
        std::fs::read_dir(p)
            .into_iter()
            .flatten()
            .flatten()
            // `DirEntry::file_type` does not follow symlinks.
            .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
            .filter(|e| e.file_name().to_str().is_some_and(keep))
            .map(|e| e.path())
            .collect()
    }
    // `remove_dir_all` removes a symlink itself, never its target.
    let remove = |dir: &Path| {
        let _ = std::fs::remove_dir_all(dir.join(LOGIN_DIR));
    };
    for tree in ["runs", "extract"] {
        for run in dirs(&out.join(tree), |_| true) {
            remove(&run);
            let attempt = |n: &str| {
                n.strip_prefix("attempt-")
                    .is_some_and(|d| !d.is_empty() && d.bytes().all(|b| b.is_ascii_digit()))
            };
            for a in dirs(&run.join("judge"), attempt) {
                remove(&a);
            }
        }
    }
}

/// Exclusive use of an output dir by one `aimem-eval` process, held
/// through every run and its credential cleanup: an OS file lock on
/// `<out>/.lock` (the file stays; the lock ends with the process, also
/// when it is killed).
#[derive(Debug)]
pub struct OutLock(#[allow(dead_code)] std::fs::File);

impl OutLock {
    pub fn take(out: &Path) -> Result<Self, String> {
        let path = out.join(".lock");
        let f = std::fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(false)
            .open(&path)
            .map_err(|e| format!("{}: {e}", path.display()))?;
        match f.try_lock() {
            Ok(()) => Ok(Self(f)),
            Err(std::fs::TryLockError::WouldBlock) => {
                Err(format!("another aimem-eval is using {}", out.display()))
            }
            Err(std::fs::TryLockError::Error(e)) => Err(format!("{}: {e}", path.display())),
        }
    }
}

fn name(agent: AgentKind) -> &'static str {
    match agent {
        AgentKind::Claude => "Claude Code",
        AgentKind::Codex => "Codex",
    }
}

impl Logins {
    /// The sandbox login for `agent`, if it stays valid for `need`.
    pub fn check(&self, agent: AgentKind, need: Duration) -> Result<SandboxLogin, String> {
        let path = match agent {
            AgentKind::Claude => &self.claude,
            AgentKind::Codex => &self.codex,
        }
        .as_ref()
        .ok_or_else(|| format!("no {} login configured", name(agent)))?;
        let raw = std::fs::read_to_string(path)
            .map_err(|e| format!("{} login {}: {e}", name(agent), path.display()))?;
        let login = match agent {
            AgentKind::Claude => claude_code::headless::sandbox_login(&raw)?,
            AgentKind::Codex => codex::headless::sandbox_login(&raw)?,
        };
        let now = (self.now)();
        let need = need.as_secs();
        if login.valid_until < now.saturating_add(need) {
            let left = login.valid_until.saturating_sub(now) / 60;
            return Err(format!(
                "{} login needs a refresh within {left} min, before this run could end \
                 (needs {} min); use {} once so it refreshes its login, then rerun. \
                 The sandbox never refreshes logins (D55)",
                name(agent),
                need / 60,
                name(agent)
            ));
        }
        Ok(login)
    }

    /// Checks the login and writes its copy to `<parent>/login/` (dir
    /// 0700, file 0600). `parent` must be harness-owned and outside every
    /// writable mount. Returns where to mount it and the agent's env.
    pub fn install(
        &self,
        agent: AgentKind,
        parent: &Path,
        need: Duration,
    ) -> Result<Installed, String> {
        let login = self.check(agent, need)?;
        let home = Path::new(SANDBOX_HOME);
        let (inside, env) = match agent {
            AgentKind::Claude => (home.join(claude_code::headless::CREDENTIALS_FILE), vec![]),
            AgentKind::Codex => {
                let iso = codex::headless::isolation(home);
                (iso.auth_file, iso.env)
            }
        };
        let dir = parent.join(LOGIN_DIR);
        let host = dir.join("login.json");
        let mut b = std::fs::DirBuilder::new();
        #[cfg(unix)]
        std::os::unix::fs::DirBuilderExt::mode(&mut b, 0o700);
        // Not recursive: a fresh dir, or fail (never reuse one).
        b.create(&dir)
            .map_err(|e| format!("{} login copy: {e}", name(agent)))?;
        let installed = Installed {
            env,
            file: (host.clone(), inside),
            dir,
        };
        let mut o = std::fs::OpenOptions::new();
        o.write(true).create_new(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut o, 0o600);
        o.open(&host)
            .and_then(|mut f| io::Write::write_all(&mut f, login.contents.as_bytes()))
            .map_err(|e| format!("{} login copy: {e}", name(agent)))?;
        Ok(installed)
    }
}

/// A synthetic JWT with `exp` 9999999999 and no signature (tests).
#[cfg(test)]
pub const FAKE_ACCESS: &str = "eyJhbGciOiJub25lIn0.eyJleHAiOiA5OTk5OTk5OTk5fQ.";

/// Synthetic logins in a fresh dir (tests): Claude valid until
/// `valid_until`, Codex for 7 days after the fake `now` (1_000_000).
#[cfg(test)]
pub fn test_logins(dir: &Path, valid_until: u64) -> Logins {
    std::fs::create_dir_all(dir).unwrap();
    let claude = dir.join("claude-credentials.json");
    std::fs::write(
        &claude,
        serde_json::json!({"claudeAiOauth": {"accessToken": "fake", "expiresAt": valid_until * 1000},
            "mcpOAuth": {"x": {"accessToken": "mcp-fake"}}})
        .to_string(),
    )
    .unwrap();
    let codex = dir.join("codex-auth.json");
    // access token exp 9999999999; last_refresh = the fake `now`.
    std::fs::write(
        &codex,
        serde_json::json!({"OPENAI_API_KEY": null, "last_refresh": "1970-01-12T13:46:40Z",
            "tokens": {"access_token": FAKE_ACCESS, "refresh_token": "fake-refresh"}})
        .to_string(),
    )
    .unwrap();
    Logins {
        claude: Some(claude),
        codex: Some(codex),
        now: || 1_000_000,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("aimem-login-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    #[test]
    fn refuses_a_login_that_would_need_a_refresh_during_the_run() {
        let d = tmp("expiring");
        // now = 1_000_000; valid for 20 more minutes.
        let l = test_logins(&d, 1_000_000 + 20 * 60);
        assert!(
            l.check(AgentKind::Claude, Duration::from_secs(15 * 60))
                .is_ok()
        );
        let e = l
            .check(AgentKind::Claude, Duration::from_secs(25 * 60))
            .unwrap_err();
        assert!(e.contains("within 20 min"), "{e}");
        assert!(!e.contains("fake"), "{e}");
        assert!(
            l.install(AgentKind::Claude, &d, Duration::from_secs(25 * 60))
                .is_err()
        );
        assert!(!d.join(LOGIN_DIR).exists(), "nothing written when refused");
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn installs_a_private_minimal_copy_and_removes_it() {
        use std::os::unix::fs::PermissionsExt;
        let d = tmp("install");
        let l = test_logins(&d, u64::MAX / 1000);
        let run = d.join("run");
        std::fs::create_dir_all(&run).unwrap();
        let i = l
            .install(AgentKind::Claude, &run, Duration::from_secs(60))
            .unwrap();
        assert!(i.env.is_empty());
        let (host, inside) = i.file.clone();
        assert_eq!(host, run.join("login/login.json"));
        assert_eq!(
            inside,
            Path::new("/home/aimem-eval/.claude/.credentials.json")
        );
        let text = std::fs::read_to_string(&host).unwrap();
        assert!(text.contains("claudeAiOauth") && !text.contains("mcp-fake"));
        let mode = |p: &Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode(&host), 0o600);
        assert_eq!(mode(&run.join("login")), 0o700);
        // A second copy in the same place is refused, never reused.
        assert!(
            l.install(AgentKind::Claude, &run, Duration::from_secs(60))
                .is_err()
        );
        drop(i);
        assert!(!run.join("login").exists());

        let i = l
            .install(AgentKind::Codex, &run, Duration::from_secs(60))
            .unwrap();
        assert!(
            i.env
                .contains(&("CODEX_HOME".into(), "/home/aimem-eval/.codex".into()))
        );
        assert_eq!(i.file.1, Path::new("/home/aimem-eval/.codex/auth.json"));
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn sweep_removes_leftover_copies_only() {
        let d = tmp("sweep");
        for p in [
            "runs/r1/login",
            "runs/r1/work/login",
            "runs/r2/judge/attempt-1/login",
            "runs/r2/judge/notes/login",
            "extract/e1/judge/attempt-2/login",
        ] {
            std::fs::create_dir_all(d.join(p)).unwrap();
            std::fs::write(d.join(p).join("login.json"), "x").unwrap();
        }
        std::fs::write(d.join("runs/r1/agent.stdout"), "keep").unwrap();
        sweep(&d);
        assert!(!d.join("runs/r1/login").exists());
        assert!(!d.join("runs/r2/judge/attempt-1/login").exists());
        assert!(!d.join("extract/e1/judge/attempt-2/login").exists());
        assert!(
            d.join("runs/r1/work/login").exists(),
            "agent files untouched"
        );
        assert!(d.join("runs/r2/judge/notes/login").exists());
        assert!(d.join("runs/r1/agent.stdout").is_file());
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn sweep_never_follows_symlinks() {
        let d = tmp("sweep-links");
        let target = d.join("elsewhere");
        std::fs::create_dir_all(target.join("attempt-1/login")).unwrap();
        std::fs::create_dir_all(target.join("login")).unwrap();
        std::fs::create_dir_all(d.join("out/runs/r1")).unwrap();
        std::os::unix::fs::symlink(&target, d.join("out/runs/r1/judge")).unwrap();
        std::os::unix::fs::symlink(&target, d.join("out/runs/r2")).unwrap();
        std::os::unix::fs::symlink(&target, d.join("out/extract")).unwrap();
        sweep(&d.join("out"));
        assert!(target.join("attempt-1/login").exists());
        assert!(target.join("login").exists());
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn out_lock_is_exclusive_until_released() {
        let d = tmp("lock");
        std::fs::create_dir_all(&d).unwrap();
        let held = OutLock::take(&d).unwrap();
        assert!(
            OutLock::take(&d)
                .unwrap_err()
                .contains("another aimem-eval")
        );
        drop(held);
        let _again = OutLock::take(&d).unwrap();
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn missing_login_is_an_error() {
        let l = Logins {
            claude: None,
            codex: Some("/nonexistent/auth.json".into()),
            now: || 0,
        };
        assert!(
            l.check(AgentKind::Claude, MARGIN)
                .unwrap_err()
                .contains("no Claude")
        );
        assert!(l.check(AgentKind::Codex, MARGIN).is_err());
    }
}
