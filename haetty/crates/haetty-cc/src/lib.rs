//! Claude Code integration (DESIGN.md §3.13): the `--settings` injected into
//! Claude Code tabs, the `hook` and `statusline` reporters, the per-session
//! state the daemon keeps from them, edit snapshots and diffs, resume.
//! No GUI code; used by the daemon and the GUI.

pub mod agents;
pub mod convo;
pub mod correct;
pub mod edit;
pub mod gitview;
pub mod ide;
pub mod json;
pub mod launch;
pub mod lessons;
pub mod msg;
pub mod orch;
pub mod patch;
pub mod proxy;
pub mod report;
pub mod resume;
pub mod settings;
pub mod shell;
pub mod state;
pub mod toolset;
pub mod transcript;
pub mod winpath;

pub use json::Json;
pub use similar;
pub use state::Claude;
