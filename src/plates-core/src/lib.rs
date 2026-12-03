//! The rack's model and its rules, from record/areas/core/01-core.md: tiles in their order,
//! session states driven by Claude Code's hook events, timers on the wall clock, and saving your
//! own tiles. It holds no interface code, so the interface can be replaced without touching it.

pub mod cuts;
pub mod desktop;
pub mod git;
pub mod hooks;
pub mod install;
pub mod pulls;
pub mod rack;
pub mod receiver;
pub mod remote;
pub mod session;
pub mod store;
pub mod tasks;
pub mod timer;
pub mod transcript;

pub use rack::{Body, Need, Own, OwnPlace, Rack, Removed, Tile, TileId};
pub use session::{Session, SessionEvent, SessionState, Tool, WrapUp};
pub use timer::Timer;
