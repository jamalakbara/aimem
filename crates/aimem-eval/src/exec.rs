//! Process execution, injected so the harness logic can be tested (17 §3).

use std::io::{self, Read};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};
use wait_timeout::ChildExt;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProcSpec {
    pub program: String,
    pub args: Vec<String>,
    pub cwd: PathBuf,
    pub env: Vec<(String, String)>,
    pub timeout: Duration,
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
        let mut out = child.stdout.take().expect("piped");
        let mut err = child.stderr.take().expect("piped");
        let t_out = std::thread::spawn(move || {
            let mut s = Vec::new();
            let _ = out.read_to_end(&mut s);
            s
        });
        let t_err = std::thread::spawn(move || {
            let mut s = Vec::new();
            let _ = err.read_to_end(&mut s);
            s
        });
        let (code, timed_out) = match child.wait_timeout(spec.timeout)? {
            Some(status) => (status.code(), false),
            None => {
                kill_group(child.id());
                let _ = child.kill();
                let _ = child.wait();
                (None, true)
            }
        };
        let stdout = String::from_utf8_lossy(&t_out.join().unwrap_or_default()).into_owned();
        let stderr = String::from_utf8_lossy(&t_err.join().unwrap_or_default()).into_owned();
        Ok(ProcOutput {
            code,
            stdout,
            stderr,
            timed_out,
            elapsed: start.elapsed(),
        })
    }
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
}
