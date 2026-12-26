mod connection;
mod discovery;
mod rpc;
mod transport;

#[cfg(test)]
mod tests;

use crate::protocol::RpcError;
use serde_json::Value;
use std::io;
use std::path::PathBuf;

pub use connection::{
    background_socket_name, connect, connect_or_start, handshake, resolve_endpoint, start_stdio,
};
pub use discovery::{discover_endpoint, locate_core, resolve_home};
pub use rpc::RpcClient;
pub use transport::{TcpEndpoint, normalize_fingerprint, parse_tcp};
#[derive(Debug, Clone, Default)]
pub struct ClientOptions {
    pub client_name: Option<String>,
    pub core_path: Option<PathBuf>,
    pub config_path: Option<PathBuf>,
    pub home_path: Option<PathBuf>,
    pub endpoint: Option<String>,
    pub token: Option<String>,
    pub tls_fingerprint: Option<String>,
    pub verbose: bool,
    pub background_core: bool,
}

#[derive(Debug, Clone)]
pub struct HandshakeInfo {
    pub server_name: String,
    pub server_version: String,
    pub protocol_version: u32,
    pub features: Vec<String>,
}

#[derive(Debug, thiserror::Error)]
pub enum ClientError {
    #[error("io error: {0}")]
    Io(String),
    #[error("core error {code}: {message}")]
    Rpc {
        code: i64,
        message: String,
        data: Option<Value>,
    },
    #[error("configuration error: {0}")]
    Config(String),
    #[error("json error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("request cancelled")]
    Cancelled,
}

impl ClientError {
    pub fn code(&self) -> Option<i64> {
        match self {
            Self::Rpc { code, .. } => Some(*code),
            _ => None,
        }
    }

    pub fn is_io(&self) -> bool {
        matches!(self, Self::Io(_))
    }

    pub fn from_rpc(error: RpcError) -> Self {
        Self::Rpc {
            code: error.code,
            message: error.message,
            data: error.data,
        }
    }
}

impl From<io::Error> for ClientError {
    fn from(error: io::Error) -> Self {
        Self::Io(error.to_string())
    }
}
