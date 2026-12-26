use super::discovery::{absolute_string, env_non_empty, locate_core};
use super::{ClientError, ClientOptions, RpcClient};
use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::pki_types::{CertificateDer, ServerName, UnixTime};
use rustls::{
    ClientConfig, ClientConnection, DigitallySignedStruct, Error as TlsError, SignatureScheme,
    StreamOwned,
};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::io::{self, Read, Write};
use std::net::ToSocketAddrs;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex, mpsc};
use std::time::Duration;
pub(super) fn start_stdio_core(
    options: &ClientOptions,
    event_tx: mpsc::Sender<Value>,
) -> Result<RpcClient, ClientError> {
    let core = locate_core(options.core_path.as_deref())?;
    let mut command = Command::new(&core);
    command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if let Some(config) = &options.config_path {
        command.env("KL_CONFIG", absolute_string(config));
    }
    if let Some(home) = &options.home_path {
        command.env("KL_HOME", absolute_string(home));
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    let mut child = command
        .spawn()
        .map_err(|error| ClientError::Io(format!("cannot start {}: {error}", core.display())))?;
    let stdin = child
        .stdin
        .take()
        .ok_or_else(|| ClientError::Io("core stdin unavailable".to_owned()))?;
    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| ClientError::Io("core stdout unavailable".to_owned()))?;
    let stderr = child
        .stderr
        .take()
        .map(|stream| Box::new(stream) as Box<dyn Read + Send>);
    Ok(RpcClient::new(
        Box::new(stdout),
        Box::new(stdin),
        Some(child),
        stderr,
        event_tx,
    ))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TcpEndpoint {
    pub host: String,
    pub port: u16,
    pub tls: bool,
}

pub fn parse_tcp(endpoint: &str) -> Option<TcpEndpoint> {
    let trimmed = endpoint.trim();
    let lower = trimmed.to_ascii_lowercase();
    let (tls, rest) = if lower.starts_with("tls://") {
        (true, &trimmed[6..])
    } else if lower.starts_with("tcp://") {
        (false, &trimmed[6..])
    } else {
        if trimmed.contains('/') || trimmed.contains('\\') || trimmed.contains("://") {
            return None;
        }
        (false, trimmed)
    };
    let (host, port_text) = if let Some(rest) = rest.strip_prefix('[') {
        let (host, tail) = rest.split_once("]:")?;
        (host.to_owned(), tail)
    } else {
        let (host, port) = rest.rsplit_once(':')?;
        (host.to_owned(), port)
    };
    if host.is_empty()
        || port_text.is_empty()
        || !port_text.chars().all(|value| value.is_ascii_digit())
    {
        return None;
    }
    let port: u16 = port_text.parse().ok()?;
    Some(TcpEndpoint { host, port, tls })
}

pub fn normalize_fingerprint(fingerprint: &str) -> String {
    fingerprint
        .trim()
        .chars()
        .filter(|value| *value != ':' && *value != '-' && !value.is_whitespace())
        .flat_map(char::to_uppercase)
        .collect()
}

pub(super) fn connect_endpoint(
    endpoint: &str,
    options: &ClientOptions,
    home: &Path,
    event_tx: mpsc::Sender<Value>,
) -> Result<RpcClient, ClientError> {
    if let Some(tcp) = parse_tcp(endpoint) {
        return connect_tcp(&tcp, endpoint, options, event_tx);
    }
    let stream = connect_local(home, endpoint)?;
    use interprocess::local_socket::traits::Stream as _;
    let (reader, writer) = stream.split();
    Ok(RpcClient::new(
        Box::new(reader),
        Box::new(writer),
        None,
        None,
        event_tx,
    ))
}

fn connect_tcp(
    tcp: &TcpEndpoint,
    endpoint: &str,
    options: &ClientOptions,
    event_tx: mpsc::Sender<Value>,
) -> Result<RpcClient, ClientError> {
    let tls: Option<(ClientConfig, ServerName<'static>)> = if tcp.tls {
        let fingerprint = options
            .tls_fingerprint
            .clone()
            .or_else(|| env_non_empty("KL_CORE_TLS_FINGERPRINT"))
            .ok_or_else(|| {
                ClientError::Config(
                    "tls:// endpoints require the server's SHA-256 certificate fingerprint"
                        .to_owned(),
                )
            })?;
        let expected = decode_fingerprint(&fingerprint)?;
        let provider = Arc::new(rustls::crypto::ring::default_provider());
        let config = ClientConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()
            .map_err(|error| ClientError::Config(error.to_string()))?
            .dangerous()
            .with_custom_certificate_verifier(Arc::new(FingerprintVerifier { expected }))
            .with_no_client_auth();
        let server_name = ServerName::try_from(tcp.host.clone())
            .map_err(|error| ClientError::Config(format!("invalid TLS server name: {error}")))?;
        Some((config, server_name))
    } else {
        None
    };

    let address = (tcp.host.as_str(), tcp.port)
        .to_socket_addrs()
        .map_err(|error| ClientError::Io(format!("cannot resolve {}: {error}", tcp.host)))?
        .next()
        .ok_or_else(|| ClientError::Io(format!("cannot resolve {}", tcp.host)))?;
    let stream = std::net::TcpStream::connect_timeout(&address, Duration::from_secs(5))
        .map_err(|error| ClientError::Io(format!("cannot connect to {endpoint}: {error}")))?;
    let _ = stream.set_nodelay(true);
    let Some((config, server_name)) = tls else {
        let writer = stream
            .try_clone()
            .map_err(|error| ClientError::Io(error.to_string()))?;
        return Ok(RpcClient::new(
            Box::new(stream),
            Box::new(writer),
            None,
            None,
            event_tx,
        ));
    };
    let connection = ClientConnection::new(Arc::new(config), server_name)
        .map_err(|error| ClientError::Config(error.to_string()))?;
    stream
        .set_read_timeout(Some(Duration::from_millis(15)))
        .map_err(|error| ClientError::Io(error.to_string()))?;
    let stream = Arc::new(Mutex::new(StreamOwned::new(connection, stream)));
    let reader = TlsReader(stream.clone());
    let writer = TlsWriter(stream);
    Ok(RpcClient::new(
        Box::new(reader),
        Box::new(writer),
        None,
        None,
        event_tx,
    ))
}
fn decode_fingerprint(fingerprint: &str) -> Result<[u8; 32], ClientError> {
    let normalized = normalize_fingerprint(fingerprint);
    if normalized.len() != 64 {
        return Err(ClientError::Config(
            "TLS fingerprint must be a 64-character SHA-256 hex string".to_owned(),
        ));
    }
    let mut bytes = [0u8; 32];
    for (index, pair) in normalized.as_bytes().chunks_exact(2).enumerate() {
        let text =
            std::str::from_utf8(pair).map_err(|error| ClientError::Config(error.to_string()))?;
        bytes[index] = u8::from_str_radix(text, 16).map_err(|_| {
            ClientError::Config("TLS fingerprint contains non-hex characters".to_owned())
        })?;
    }
    Ok(bytes)
}

#[derive(Clone)]
struct TlsReader(Arc<Mutex<StreamOwned<ClientConnection, std::net::TcpStream>>>);

impl Read for TlsReader {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let mut stream = self.0.lock().unwrap_or_else(|error| error.into_inner());
        match stream.read(buffer) {
            Err(error)
                if error.kind() == io::ErrorKind::WouldBlock
                    || error.kind() == io::ErrorKind::TimedOut =>
            {
                Err(io::Error::new(
                    io::ErrorKind::WouldBlock,
                    "tls read timeout",
                ))
            }
            other => other,
        }
    }
}

struct TlsWriter(Arc<Mutex<StreamOwned<ClientConnection, std::net::TcpStream>>>);

impl Write for TlsWriter {
    fn write(&mut self, buffer: &[u8]) -> io::Result<usize> {
        self.0
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .write(buffer)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.0
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .flush()
    }
}

#[derive(Debug)]
struct FingerprintVerifier {
    expected: [u8; 32],
}

impl ServerCertVerifier for FingerprintVerifier {
    fn verify_server_cert(
        &self,
        end_entity: &CertificateDer<'_>,
        _intermediates: &[CertificateDer<'_>],
        _server_name: &ServerName<'_>,
        _ocsp_response: &[u8],
        _now: UnixTime,
    ) -> Result<ServerCertVerified, TlsError> {
        let actual = Sha256::digest(end_entity.as_ref());
        if actual.as_slice() == self.expected {
            Ok(ServerCertVerified::assertion())
        } else {
            Err(TlsError::General(
                "TLS certificate fingerprint mismatch".to_owned(),
            ))
        }
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, TlsError> {
        rustls::crypto::verify_tls12_signature(
            message,
            cert,
            dss,
            &rustls::crypto::ring::default_provider().signature_verification_algorithms,
        )
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, TlsError> {
        rustls::crypto::verify_tls13_signature(
            message,
            cert,
            dss,
            &rustls::crypto::ring::default_provider().signature_verification_algorithms,
        )
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        rustls::crypto::ring::default_provider()
            .signature_verification_algorithms
            .supported_schemes()
    }
}

fn connect_local(
    home: &Path,
    endpoint: &str,
) -> Result<interprocess::local_socket::Stream, ClientError> {
    use interprocess::local_socket::prelude::*;
    #[cfg(windows)]
    {
        use interprocess::local_socket::GenericNamespaced;
        let _ = home;
        let name = endpoint
            .strip_prefix(r"\\.\pipe\")
            .unwrap_or(endpoint)
            .to_ns_name::<GenericNamespaced>()?;
        Ok(LocalSocketStream::connect(name)?)
    }
    #[cfg(unix)]
    {
        use interprocess::local_socket::GenericFilePath;
        let path = if Path::new(endpoint).is_absolute() {
            std::path::PathBuf::from(endpoint)
        } else {
            home.join(format!("{endpoint}.sock"))
        };
        let text = path.to_string_lossy().into_owned();
        let name = text.as_str().to_fs_name::<GenericFilePath>()?;
        Ok(LocalSocketStream::connect(name)?)
    }
}
