pub use kl_protocol::*;

pub const CLIENT_NAME: &str = "kl-sdk";
pub const CLIENT_VERSION: &str = env!("CARGO_PKG_VERSION");

pub const SESSION_BUSY: i64 = error_codes::SESSION_BUSY;
