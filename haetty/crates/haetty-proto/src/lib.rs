//! Everything the `haetty` processes share about talking to the daemon
//! (DESIGN.md §3.5–3.9): the product name, where sockets and state live, the
//! wire types and their framing, the local transport (Unix socket / named
//! pipe) and a client that mirrors `haetty_core::SessionHandle` over it.

pub mod bridge;
pub mod client;
pub mod observer;
pub mod paths;
pub mod product;
pub mod query;
pub mod transport;
pub mod wire;

pub use client::{Client, ConnectError, RemoteHandle, RemoteSession, Reporter};
pub use observer::ObserverClient;
pub use wire::{ClientMsg, DaemonMsg, Origin, Role, SessionInfo, SessionState};
