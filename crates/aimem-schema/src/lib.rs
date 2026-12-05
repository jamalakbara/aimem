//! Types and schemas shared by all components (docs/03 is the contract).
//!
//! Nothing here may be added, renamed, or removed without changing docs/03
//! in the same PR (AGENTS.md #1). No internal dependencies (docs/17 §3).

pub mod session_event;

pub use session_event::{Agent, Locator, Role, SessionEvent, ToolInfo};
