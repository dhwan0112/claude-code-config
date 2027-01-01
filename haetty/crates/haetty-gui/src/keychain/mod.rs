mod auth;
pub mod scan;
mod secret;
mod store;
#[cfg(windows)]
mod webauthn;
mod worker;

pub use auth::platform;
#[cfg(test)]
pub use auth::{Fake, FakeAnswer};
pub use secret::{Secret, Typed};
#[cfg(test)]
pub use store::add_open_at;
pub use store::{plain_name, HostKey, Label, Store, MAX_HOST, MAX_USER};
pub use worker::{Job, Outcome, Worker};
