//! Replay harness and metrics (docs/13). Not used in production.
//!
//! M0 pilot: load synthetic cases (`fixtures/eval/cases`), run Claude Code
//! or Codex headless on a case's follow-up task with memory off or with
//! the oracle memory block, apply the success check, and measure the cost
//! of one extraction per case. Process execution is injected ([`exec`]),
//! and every process runs in an OS sandbox ([`sandbox`], D55).

pub mod case;
pub mod checks;
pub mod exec;
pub mod extract;
pub mod judge;
pub mod login;
pub mod render;
pub mod run;
pub mod sandbox;
