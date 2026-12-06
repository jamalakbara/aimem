//! aimem-hook entry point. Always exits 0 (fail-open, docs/11 §1).

use std::io;
use std::process::ExitCode;

fn main() -> ExitCode {
    // Silence the default panic message: a hook must never write noise the
    // agent could surface. Panics are caught below and still exit 0.
    std::panic::set_hook(Box::new(|_| {}));
    let _ = std::panic::catch_unwind(|| {
        let internal = std::env::var_os("AIMEM_INTERNAL").is_some_and(|v| v == "1");
        let args: Vec<String> = std::env::args_os()
            .skip(1)
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        #[cfg(unix)]
        if args == ["capture", "claude-code"] {
            if !internal {
                let _ = aimem_hook::capture::run();
            }
            return;
        }

        #[cfg(unix)]
        if let [command, agent, workspace, root] = args.as_slice()
            && command == "briefing"
            && agent == "claude-code"
        {
            if !internal {
                let _ = aimem_hook::briefing::run(workspace, root, io::stdout().lock());
            }
            return;
        }

        let _ = aimem_hook::run(&args, internal, io::stdout().lock());
    });
    ExitCode::SUCCESS
}
