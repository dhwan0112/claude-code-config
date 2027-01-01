pub mod bridge;
pub mod client;
pub mod deskclient;
pub mod observer;
pub mod paths;
pub mod product;
pub mod query;
pub mod sudo_time;
pub mod taskclient;
pub mod transport;
pub mod wire;

pub use haetty_desktop::wire as desktop;

pub use client::{Client, ConnectError, RemoteHandle, RemoteSession, Reporter};
pub use deskclient::{Desktop, DesktopState, Taken};
pub use observer::ObserverClient;
pub use taskclient::TaskClient;
pub use wire::{ClientMsg, DaemonMsg, Origin, Role, SessionInfo, SessionState};
