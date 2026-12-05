//! Process execution, injected so the harness logic can be tested (17 §3).

use crate::sandbox::Policy;
use std::io::{self, Read};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};
use wait_timeout::ChildExt;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProcSpec {
    pub program: String,
    pub args: Vec<String>,
    pub cwd: PathBuf,
    pub env: Vec<(String, String)>,
    pub timeout: Duration,
    /// Required by [`crate::sandbox::SandboxExec`]; refused by [`RealExec`].
    pub sandbox: Option<Policy>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ProcOutput {
    /// Exit code; `None` when killed (timeout or signal).
    pub code: Option<i32>,
    pub stdout: String,
    pub stderr: String,
    pub timed_out: bool,
    pub elapsed: Duration,
}

pub trait Exec {
    fn run(&self, spec: &ProcSpec) -> io::Result<ProcOutput>;
}

/// Runs real processes with stdin closed (06 §5.1) and a hard timeout.
pub struct RealExec;

impl Exec for RealExec {
    fn run(&self, spec: &ProcSpec) -> io::Result<ProcOutput> {
        if spec.sandbox.is_some() {
            // Fail closed: a spec meant for the sandbox never runs bare.
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                format!("{} needs the sandbox (D55)", spec.program),
            ));
        }
        let start = Instant::now();
        let mut command = Command::new(&spec.program);
        // Own process group, so a timeout also stops grandchildren (an
        // agent's test runs) that would otherwise keep the pipes open.
        #[cfg(unix)]
        std::os::unix::process::CommandExt::process_group(&mut command, 0);
        let mut child = command
            .args(&spec.args)
            .current_dir(&spec.cwd)
            .envs(spec.env.iter().map(|(k, v)| (k, v)))
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()?;
        // Drain pipes on threads so a chatty child cannot block on a full pipe.
        let rx_out = drain(child.stdout.take().expect("piped"));
        let rx_err = drain(child.stderr.take().expect("piped"));
        let (code, timed_out) = match child.wait_timeout(spec.timeout)? {
            Some(status) => (status.code(), false),
            None => {
                kill_group(child.id());
                let _ = child.kill();
                let _ = child.wait();
                (None, true)
            }
        };
        // Also after a normal exit: stop what the run left behind in its
        // group (background servers, test runners) so it cannot hold the
        // pipes open or outlive the run.
        kill_group(child.id());
        // A descendant that left the group could still hold the pipes:
        // give output a short grace after cleanup, then stop waiting.
        let deadline = Instant::now() + PIPE_GRACE;
        let stdout = collect(&rx_out, deadline);
        let stderr = collect(&rx_err, deadline);
        let mut note = String::new();
        if stdout.is_none() || stderr.is_none() {
            note = "\n[aimem-eval: output pipe still open after the run; output dropped]\n".into();
        }
        Ok(ProcOutput {
            code,
            stdout: stdout.unwrap_or_default(),
            stderr: stderr.unwrap_or_default() + &note,
            timed_out,
            elapsed: start.elapsed(),
        })
    }
}

/// How long output may keep arriving after the deadline.
const PIPE_GRACE: Duration = Duration::from_secs(2);

fn drain(mut pipe: impl Read + Send + 'static) -> mpsc::Receiver<Vec<u8>> {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let mut buf = Vec::new();
        let _ = pipe.read_to_end(&mut buf);
        let _ = tx.send(buf);
    });
    rx
}

/// The pipe's full contents, or `None` if it is still open at `deadline`
/// (the reader thread is then left to finish on its own).
fn collect(rx: &mpsc::Receiver<Vec<u8>>, deadline: Instant) -> Option<String> {
    let wait = deadline.saturating_duration_since(Instant::now());
    rx.recv_timeout(wait)
        .ok()
        .map(|b| String::from_utf8_lossy(&b).into_owned())
}

#[cfg(unix)]
fn kill_group(pid: u32) {
    let _ = Command::new("kill")
        .args(["-KILL", "--", &format!("-{pid}")])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

#[cfg(not(unix))]
fn kill_group(_pid: u32) {}

#[cfg(test)]
mod tests {
    use super::*;

    fn spec(args: &[&str], timeout_ms: u64) -> ProcSpec {
        ProcSpec {
            program: "sh".into(),
            args: args.iter().map(|s| s.to_string()).collect(),
            cwd: std::env::temp_dir(),
            env: vec![("AIMEM_EVAL_TEST".into(), "x".into())],
            timeout: Duration::from_millis(timeout_ms),
            sandbox: None,
        }
    }

    #[test]
    fn captures_output_env_and_code() {
        let o = RealExec
            .run(&spec(
                &["-c", "echo out $AIMEM_EVAL_TEST; echo err >&2; exit 3"],
                5000,
            ))
            .unwrap();
        assert_eq!(o.code, Some(3));
        assert_eq!(o.stdout, "out x\n");
        assert_eq!(o.stderr, "err\n");
        assert!(!o.timed_out);
    }

    #[test]
    fn stdin_is_closed() {
        let o = RealExec.run(&spec(&["-c", "cat; echo end"], 5000)).unwrap();
        assert_eq!(o.stdout, "end\n");
    }

    #[test]
    fn kills_on_timeout() {
        // The grandchild `sleep` would hold stdout open without group kill.
        let o = RealExec
            .run(&spec(&["-c", "sleep 5; echo never"], 200))
            .unwrap();
        assert!(o.timed_out);
        assert_eq!(o.code, None);
        assert!(o.elapsed < Duration::from_secs(4));
    }

    #[test]
    fn leader_exit_does_not_wait_for_background_child() {
        // The background `sleep` keeps stdout open after `sh` exits.
        let o = RealExec
            .run(&spec(&["-c", "sleep 5 & echo hi"], 10_000))
            .unwrap();
        assert_eq!(o.code, Some(0));
        assert_eq!(o.stdout, "hi\n");
        assert!(o.elapsed < Duration::from_secs(4), "{:?}", o.elapsed);
    }
}
