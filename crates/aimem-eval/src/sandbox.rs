//! OS-level isolation for every process an eval run starts (D55, closes
//! Q22): agents, hidden checks (which run agent-written code) and judges.
//!
//! Each process runs under bubblewrap in fresh namespaces. It sees only
//! the system dirs (read-only), its own program, the paths its [`Policy`]
//! names, an empty `HOME` and `/tmp` (tmpfs, gone with the process); the
//! user's home, repos and agent sessions do not exist inside. The
//! environment is cleared. Network is off unless the policy needs it
//! (agents and judges call their API); when on, it is the host's network,
//! so services on the host's loopback are reachable (D55 residual risk).
//!
//! The harness never writes into a path a sandboxed process could write:
//! such a process can plant symlinks there, or race the harness.
//!
//! Open file descriptors the harness inherited from its own parent are
//! passed on by bubblewrap; the command inside starts behind a closer
//! ([`CLOSE_FDS`]) so none reaches agent code (the workspace forbids the
//! `unsafe` a `pre_exec` close would need).
//!
//! Fail closed: [`SandboxExec`] refuses a spec without a policy, and
//! [`crate::exec::RealExec`] refuses a spec with one, so a sandboxed
//! process can never start unsandboxed by mistake.

use crate::exec::{Exec, ProcOutput, ProcSpec};
use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// `HOME` inside every sandbox: an empty tmpfs. Not under `/tmp`, where
/// Codex refuses to set up its helpers.
pub const SANDBOX_HOME: &str = "/home/aimem-eval";

/// What one sandboxed process may see.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Policy {
    /// Mounted read-write at the same path.
    pub writable: Vec<PathBuf>,
    /// Mounted read-only at the same path.
    pub readable: Vec<PathBuf>,
    /// Host file or dir mounted read-only at an inside path (the login
    /// copy; the hidden checks over `work/checks`). Mounted after
    /// `writable`, so it may sit inside a writable dir.
    pub files: Vec<(PathBuf, PathBuf)>,
    pub network: bool,
}

/// System paths mounted read-only. `-try`: absent ones are skipped.
const SYSTEM_RO: &[&str] = &["/usr", "/etc"];
const SYSTEM_RO_TRY: &[&str] = &[
    "/bin",
    "/sbin",
    "/lib",
    "/lib64",
    "/lib32",
    // /etc/resolv.conf points here on systemd-resolved hosts.
    "/run/systemd/resolve",
];
const PATH: &str = "/usr/local/bin:/usr/bin:/bin";

/// Runs first inside the sandbox: closes every descriptor above 2, then
/// execs the command (`"$@"`).
/// No redirection on the loop: bash would park the real stderr on a high
/// descriptor for it, and the loop would close that too.
pub const CLOSE_FDS: &str = r#"for f in /proc/$$/fd/*; do n=${f##*/}; if [ "$n" -gt 2 ] && [ -L "/proc/$$/fd/$n" ]; then exec {n}>&-; fi; done; exec "$@""#;

/// The bubblewrap arguments that run `program` (an absolute host path)
/// with `spec`'s arguments, cwd and environment under `policy`. Pure.
pub fn bwrap_args(policy: &Policy, program: &Path, spec: &ProcSpec) -> Vec<String> {
    let mut a: Vec<String> = Vec::new();
    let mut push = |xs: &[&str]| a.extend(xs.iter().map(|s| s.to_string()));
    for p in SYSTEM_RO {
        push(&["--ro-bind", p, p]);
    }
    for p in SYSTEM_RO_TRY {
        push(&["--ro-bind-try", p, p]);
    }
    push(&["--proc", "/proc", "--dev", "/dev"]);
    push(&["--tmpfs", "/tmp", "--tmpfs", SANDBOX_HOME]);
    let s = |p: &Path| p.to_string_lossy().into_owned();
    // After the tmpfs mounts, so paths under them stay visible.
    a.extend(["--ro-bind".into(), s(program), s(program)]);
    for p in &policy.readable {
        a.extend(["--ro-bind".into(), s(p), s(p)]);
    }
    for p in &policy.writable {
        a.extend(["--bind".into(), s(p), s(p)]);
    }
    for (host, inside) in &policy.files {
        a.extend(["--ro-bind".into(), s(host), s(inside)]);
    }
    a.extend(["--chdir".into(), s(&spec.cwd)]);
    let mut push = |xs: &[&str]| a.extend(xs.iter().map(|s| s.to_string()));
    push(&["--unshare-all"]);
    if policy.network {
        push(&["--share-net"]);
    }
    push(&["--die-with-parent", "--new-session", "--clearenv"]);
    let base = [
        ("PATH", PATH),
        ("HOME", SANDBOX_HOME),
        ("TMPDIR", "/tmp"),
        ("LANG", "C.UTF-8"),
    ];
    for (k, v) in base
        .iter()
        .copied()
        .chain(spec.env.iter().map(|(k, v)| (k.as_str(), v.as_str())))
    {
        push(&["--setenv", k, v]);
    }
    a.extend(["--", "/bin/bash", "-c", CLOSE_FDS, "aimem-close-fds"].map(String::from));
    a.push(s(program));
    a.extend(spec.args.iter().cloned());
    a
}

/// Finds `program` on `path_var` (or takes it as a path if it has a `/`)
/// and resolves symlinks, so the real file can be mounted.
pub fn resolve(program: &str, path_var: &str) -> io::Result<PathBuf> {
    let not_found = || io::Error::new(io::ErrorKind::NotFound, format!("{program} not on PATH"));
    if program.contains('/') {
        return std::fs::canonicalize(program);
    }
    for dir in path_var.split(':').filter(|d| d.starts_with('/')) {
        let p = Path::new(dir).join(program);
        if is_executable(&p) {
            return std::fs::canonicalize(p);
        }
    }
    Err(not_found())
}

fn is_executable(p: &Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::metadata(p).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
    }
    #[cfg(not(unix))]
    {
        p.is_file()
    }
}

/// Runs every process under bubblewrap through `inner`.
pub struct SandboxExec<E> {
    inner: E,
    bwrap: PathBuf,
    /// Host `PATH`, used to find programs (inside, PATH is fixed).
    host_path: String,
}

impl<E: Exec> SandboxExec<E> {
    /// Finds bubblewrap and checks it can create a sandbox here, the same
    /// way runs do. Errors if not: eval runs need it (Linux only, D55).
    pub fn new(inner: E, host_path: &str) -> io::Result<Self> {
        let bwrap = resolve("bwrap", host_path).map_err(|_| {
            io::Error::new(
                io::ErrorKind::NotFound,
                "bubblewrap (bwrap) not found: eval runs need it (Linux only, D55)",
            )
        })?;
        let sx = Self {
            inner,
            bwrap,
            host_path: host_path.to_owned(),
        };
        let probe = sx.run(&ProcSpec {
            program: "/usr/bin/true".into(),
            args: vec![],
            cwd: PathBuf::from("/"),
            env: vec![],
            timeout: Duration::from_secs(10),
            sandbox: Some(Policy::default()),
        })?;
        if probe.code != Some(0) {
            return Err(io::Error::other(format!(
                "bubblewrap cannot create a sandbox here (user namespaces disabled?): {}",
                probe.stderr.trim()
            )));
        }
        Ok(sx)
    }
}

impl<E: Exec> Exec for SandboxExec<E> {
    fn run(&self, spec: &ProcSpec) -> io::Result<ProcOutput> {
        let policy = spec.sandbox.as_ref().ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::PermissionDenied,
                format!("refusing to run {} without a sandbox policy", spec.program),
            )
        })?;
        let program = resolve(&spec.program, &self.host_path)?;
        self.inner.run(&ProcSpec {
            program: self.bwrap.to_string_lossy().into_owned(),
            args: bwrap_args(policy, &program, spec),
            cwd: spec.cwd.clone(),
            env: vec![],
            timeout: spec.timeout,
            sandbox: None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::exec::RealExec;

    fn policy(network: bool) -> Policy {
        Policy {
            writable: vec!["/r/work".into()],
            readable: vec!["/r/oracle.json".into()],
            files: vec![(
                "/r/login/claude.json".into(),
                "/home/aimem-eval/.claude/.credentials.json".into(),
            )],
            network,
        }
    }

    fn spec(sandbox: Option<Policy>) -> ProcSpec {
        ProcSpec {
            program: "agent".into(),
            args: vec!["-p".into(), "do it".into()],
            cwd: "/r/work".into(),
            env: vec![("AIMEM_INTERNAL".into(), "1".into())],
            timeout: Duration::from_secs(5),
            sandbox,
        }
    }

    fn pairs<'a>(args: &'a [String], flag: &str) -> Vec<(&'a str, &'a str)> {
        args.windows(3)
            .filter(|w| w[0] == flag)
            .map(|w| (w[1].as_str(), w[2].as_str()))
            .collect()
    }

    #[test]
    fn args_mount_only_what_the_policy_names() {
        let a = bwrap_args(&policy(false), Path::new("/opt/agent/bin"), &spec(None));
        let binds = pairs(&a, "--bind");
        assert_eq!(binds, [("/r/work", "/r/work")]);
        let ro = pairs(&a, "--ro-bind");
        assert_eq!(
            ro,
            [
                ("/usr", "/usr"),
                ("/etc", "/etc"),
                ("/opt/agent/bin", "/opt/agent/bin"),
                ("/r/oracle.json", "/r/oracle.json"),
                (
                    "/r/login/claude.json",
                    "/home/aimem-eval/.claude/.credentials.json"
                ),
            ]
        );
        assert!(
            !a.iter().any(|x| x == "/home" || x == "/root"),
            "no home mounted: {a:?}"
        );
        let tmpfs: Vec<&String> = a
            .windows(2)
            .filter(|w| w[0] == "--tmpfs")
            .map(|w| &w[1])
            .collect();
        assert_eq!(tmpfs, ["/tmp", SANDBOX_HOME]);
        for flag in [
            "--unshare-all",
            "--die-with-parent",
            "--new-session",
            "--clearenv",
        ] {
            assert!(a.contains(&flag.to_string()), "{flag}");
        }
        assert!(!a.contains(&"--share-net".to_string()));
        let home = a.iter().position(|x| x == SANDBOX_HOME).unwrap();
        let first_bind = a.iter().position(|x| x == "/opt/agent/bin").unwrap();
        assert!(home < first_bind, "binds go on top of the tmpfs mounts");
    }

    #[test]
    fn args_set_env_then_command_last() {
        let a = bwrap_args(&policy(true), Path::new("/opt/agent/bin"), &spec(None));
        assert!(a.contains(&"--share-net".to_string()));
        let env = pairs(&a, "--setenv");
        assert!(env.contains(&("HOME", SANDBOX_HOME)));
        assert!(env.contains(&("AIMEM_INTERNAL", "1")));
        assert_eq!(env[0].0, "PATH");
        let i = a.iter().position(|x| x == "--chdir").unwrap();
        assert_eq!(a[i + 1], "/r/work");
        assert_eq!(
            a[a.len() - 8..],
            [
                "--",
                "/bin/bash",
                "-c",
                CLOSE_FDS,
                "aimem-close-fds",
                "/opt/agent/bin",
                "-p",
                "do it"
            ]
        );
    }

    #[test]
    fn real_exec_refuses_a_sandboxed_spec() {
        let e = RealExec.run(&spec(Some(policy(false)))).unwrap_err();
        assert_eq!(e.kind(), io::ErrorKind::PermissionDenied);
    }

    struct Never;
    impl Exec for Never {
        fn run(&self, _: &ProcSpec) -> io::Result<ProcOutput> {
            panic!("must not run")
        }
    }

    #[test]
    fn sandbox_exec_refuses_a_spec_without_policy() {
        let sx = SandboxExec {
            inner: Never,
            bwrap: "/usr/bin/bwrap".into(),
            host_path: String::new(),
        };
        let e = sx.run(&spec(None)).unwrap_err();
        assert_eq!(e.kind(), io::ErrorKind::PermissionDenied);
    }

    #[test]
    fn resolves_programs_on_path() {
        let sh = resolve("sh", "relative:/usr/bin:/bin").unwrap();
        assert!(sh.is_absolute());
        assert!(resolve("no-such-program-aimem", "/usr/bin").is_err());
    }

    /// The real thing (Linux with bubblewrap). Skipped elsewhere unless
    /// `AIMEM_REQUIRE_BWRAP=1` (set in CI), which makes a missing or
    /// unusable bubblewrap a failure instead.
    #[cfg(target_os = "linux")]
    mod real {
        use super::*;

        fn sandbox() -> Option<SandboxExec<RealExec>> {
            let path = std::env::var("PATH").unwrap_or_default();
            match SandboxExec::new(RealExec, &path) {
                Ok(s) => Some(s),
                Err(e) if std::env::var("AIMEM_REQUIRE_BWRAP").as_deref() == Ok("1") => {
                    panic!("bubblewrap required: {e}")
                }
                Err(e) => {
                    eprintln!("skipping sandbox test: {e}");
                    None
                }
            }
        }

        struct Dirs {
            root: PathBuf,
            outside: PathBuf,
            work: PathBuf,
            ro: PathBuf,
        }

        impl Drop for Dirs {
            fn drop(&mut self) {
                let _ = std::fs::remove_dir_all(&self.root);
            }
        }

        fn dirs(name: &str) -> Dirs {
            let root =
                std::env::temp_dir().join(format!("aimem-sandbox-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&root);
            let d = Dirs {
                outside: root.join("outside"),
                work: root.join("run/work"),
                ro: root.join("run/oracle.json"),
                root,
            };
            std::fs::create_dir_all(&d.outside).unwrap();
            std::fs::create_dir_all(&d.work).unwrap();
            std::fs::write(d.outside.join("canary"), "secret").unwrap();
            std::fs::write(&d.ro, "{}").unwrap();
            d
        }

        fn sh(d: &Dirs, script: &str, network: bool) -> ProcOutput {
            sh_for(d, script, network, Duration::from_secs(20))
        }

        fn sh_for(d: &Dirs, script: &str, network: bool, timeout: Duration) -> ProcOutput {
            let login = d.root.join("login.json");
            std::fs::write(&login, "login").unwrap();
            let sx = sandbox().unwrap();
            sx.run(&ProcSpec {
                program: "sh".into(),
                args: vec!["-c".into(), script.into()],
                cwd: d.work.clone(),
                env: vec![
                    ("OUTSIDE".into(), d.outside.to_string_lossy().into_owned()),
                    ("RO".into(), d.ro.to_string_lossy().into_owned()),
                    (
                        "REAL_HOME".into(),
                        std::env::var("HOME").unwrap_or_else(|_| "/home".into()),
                    ),
                ],
                timeout,
                sandbox: Some(Policy {
                    writable: vec![d.work.clone()],
                    readable: vec![d.ro.clone()],
                    files: vec![(login, PathBuf::from(SANDBOX_HOME).join(".login"))],
                    network,
                }),
            })
            .unwrap()
        }

        #[test]
        fn cannot_see_or_touch_anything_outside_the_policy() {
            if sandbox().is_none() {
                return;
            }
            let d = dirs("hidden");
            let o = sh(
                &d,
                r#"set -u
                   test ! -e "$OUTSIDE/canary" || echo "saw canary"
                   cat "$OUTSIDE/canary" 2>/dev/null && echo "read canary"
                   echo x > "$OUTSIDE/canary" 2>/dev/null && echo "wrote canary"
                   for f in .bashrc .profile .claude .codex .ssh .gitconfig; do
                     test ! -e "$REAL_HOME/$f" || echo "saw real home $f"
                   done
                   echo x > "$RO" 2>/dev/null && echo "wrote read-only"
                   cat "$RO" >/dev/null || echo "cannot read read-only"
                   echo ok > out.txt || echo "cannot write work"
                   touch "$HOME/h" || echo "cannot write home"
                   test "$(cat "$HOME/.login")" = login || echo "no login file"
                   echo x > "$HOME/.login" 2>/dev/null && echo "wrote login"
                   test -z "${CARGO:-}" || echo "parent env leaked"
                   echo to-stderr >&2
                   echo done"#,
                false,
            );
            assert_eq!(o.stdout, "done\n", "stderr: {}", o.stderr);
            assert!(
                o.stderr.ends_with("to-stderr\n"),
                "stderr lost: {}",
                o.stderr
            );
            assert_eq!(o.code, Some(0));
            assert_eq!(
                std::fs::read_to_string(d.outside.join("canary")).unwrap(),
                "secret"
            );
            assert_eq!(std::fs::read_to_string(d.ro.clone()).unwrap(), "{}");
            assert_eq!(
                std::fs::read_to_string(d.work.join("out.txt")).unwrap(),
                "ok\n"
            );
            assert_eq!(
                std::fs::read_to_string(d.root.join("login.json")).unwrap(),
                "login"
            );
        }

        #[test]
        fn network_is_off_unless_the_policy_allows_it() {
            if sandbox().is_none() {
                return;
            }
            let d = dirs("net");
            // A listener on the host's loopback: reachable with the host
            // network (the control), unreachable without it.
            let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
            let port = listener.local_addr().unwrap().port();
            let connect = format!(
                "python3 -c 'import socket; socket.create_connection((\"127.0.0.1\", {port}), 2); print(\"connected\")'"
            );
            let on = sh(&d, &connect, true);
            assert_eq!(on.stdout, "connected\n", "control failed: {}", on.stderr);
            let off = sh(&d, &connect, false);
            assert_ne!(off.code, Some(0));
            assert!(off.stderr.contains("ConnectionRefused"), "{}", off.stderr);
            let o = sh(&d, "cat /proc/net/dev", false);
            assert!(!o.stdout.contains("eth"), "{}", o.stdout);
        }

        #[test]
        fn timeout_stops_everything_inside() {
            if sandbox().is_none() {
                return;
            }
            let d = dirs("timeout");
            // A detached grandchild that would write after the timeout.
            let o = sh_for(
                &d,
                "(sleep 2; echo late > late.txt) & sleep 30",
                false,
                Duration::from_millis(500),
            );
            assert!(o.timed_out);
            std::thread::sleep(Duration::from_secs(3));
            assert!(
                !d.work.join("late.txt").exists(),
                "process survived the timeout"
            );
        }

        #[test]
        fn inherited_descriptors_do_not_reach_the_command() {
            if sandbox().is_none() {
                return;
            }
            let d = dirs("fds");
            let canary = d.outside.join("canary");
            let path = std::env::var("PATH").unwrap_or_default();
            let sx = SandboxExec::new(LeakyEnv(canary.clone()), &path).unwrap();
            let o = sx
                .run(&ProcSpec {
                    program: "sh".into(),
                    args: vec![
                        "-c".into(),
                        "ls /proc/self/fd | tr '\\n' ' '; cat <&7 2>/dev/null && echo leaked"
                            .into(),
                    ],
                    cwd: d.work.clone(),
                    env: vec![],
                    timeout: Duration::from_secs(20),
                    sandbox: Some(Policy {
                        writable: vec![d.work.clone()],
                        ..Policy::default()
                    }),
                })
                .unwrap();
            assert!(!o.stdout.contains("leaked"), "{}", o.stdout);
            assert!(!o.stdout.contains("secret"), "{}", o.stdout);
            // Control: the parent really had fd 7 open.
            let ctl = LeakyEnv(canary)
                .run(&ProcSpec {
                    program: "sh".into(),
                    args: vec!["-c".into(), "cat <&7".into()],
                    cwd: d.work.clone(),
                    env: vec![],
                    timeout: Duration::from_secs(5),
                    sandbox: None,
                })
                .unwrap();
            assert_eq!(ctl.stdout, "secret");
        }

        /// Like a parent with an extra open descriptor: runs the spec's
        /// program with `canary` open as fd 7 (not close-on-exec).
        struct LeakyEnv(PathBuf);
        impl Exec for LeakyEnv {
            fn run(&self, spec: &ProcSpec) -> io::Result<ProcOutput> {
                let mut s = spec.clone();
                s.args = [
                    "-c".to_string(),
                    r#"exec 7<"$0"; exec "$@""#.into(),
                    self.0.to_string_lossy().into_owned(),
                    spec.program.clone(),
                ]
                .into_iter()
                .chain(spec.args.iter().cloned())
                .collect();
                s.program = "/bin/sh".into();
                RealExec.run(&s)
            }
        }
    }
}
