//! Local KL Core daemon lifecycle shared by the CLI and TUI.

use crate::client::{
    ClientOptions, background_socket_name, connect, discover_endpoint, handshake, locate_core,
    parse_tcp, resolve_home,
};
use crate::protocol::{ServerInfoResult, methods};
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

pub fn status(
    options: &ClientOptions,
    socket: Option<&str>,
) -> Result<Option<ServerInfoResult>, String> {
    let home = resolve_home(options);
    let Some(endpoint) = status_endpoint(options, &home, socket) else {
        return Ok(None);
    };
    match info_at(options, &endpoint) {
        Ok(info) => Ok(Some(info)),
        Err(_) => Ok(None),
    }
}

pub fn start(
    options: &ClientOptions,
    socket: Option<&str>,
) -> Result<(ServerInfoResult, bool), String> {
    if let Some(info) = status(options, socket)? {
        return Ok((info, false));
    }
    let home = resolve_home(options);
    let socket_name = socket
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_owned)
        .unwrap_or_else(|| background_socket_name(&home));
    if parse_tcp(&socket_name).is_some() {
        return Err(
            "daemon start manages local sockets; use `kl-core --serve --listen` for TCP".to_owned(),
        );
    }
    std::fs::create_dir_all(&home)
        .map_err(|error| format!("cannot create {}: {error}", home.display()))?;
    let core = locate_core(options.core_path.as_deref()).map_err(|error| error.to_string())?;
    let mut command = Command::new(&core);
    command
        .arg("--daemon")
        .arg("--socket")
        .arg(&socket_name)
        .arg("--home")
        .arg(&home)
        .env("KL_HOME", &home)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    if let Some(config) = &options.config_path {
        let config = std::path::absolute(config).unwrap_or_else(|_| config.clone());
        command
            .arg("--config")
            .arg(&config)
            .env("KL_CONFIG", &config);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    let status = command
        .status()
        .map_err(|error| format!("cannot start {}: {error}", core.display()))?;
    if !status.success() {
        return Err(format!(
            "kl-core refused to start the background daemon (exit {})",
            status.code().unwrap_or(1)
        ));
    }
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        if let Ok(info) = info_at(options, &socket_name) {
            return Ok((info, true));
        }
        if Instant::now() >= deadline {
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    Err("background core did not publish an endpoint".to_owned())
}

pub fn stop(options: &ClientOptions, socket: Option<&str>) -> Result<bool, String> {
    let home = resolve_home(options);
    let Some(endpoint) = status_endpoint(options, &home, socket) else {
        return Ok(false);
    };
    let mut connection = options.clone();
    connection.endpoint = Some(endpoint.clone());
    let (tx, _events) = mpsc::channel();
    let rpc = match connect(&connection, tx) {
        Ok(rpc) => rpc,
        Err(_) => return Ok(false),
    };
    handshake(&rpc, &connection).map_err(|error| error.to_string())?;
    rpc.request(methods::SHUTDOWN, None)
        .map_err(|error| error.to_string())?;
    let deadline = Instant::now() + Duration::from_secs(3);
    while Instant::now() < deadline {
        if info_at(options, &endpoint).is_err() {
            return Ok(true);
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    Err("daemon acknowledged shutdown but did not stop".to_owned())
}

pub fn restart(options: &ClientOptions, socket: Option<&str>) -> Result<ServerInfoResult, String> {
    let home = resolve_home(options);
    let endpoint = status_endpoint(options, &home, socket);
    if let Some(endpoint) = endpoint.as_deref() {
        if let Ok(before) = info_at(options, endpoint) {
            if matches!(before.transport.as_str(), "tcp" | "tls") {
                return Err(
                    "remote TCP/TLS daemons must be restarted on the server host".to_owned(),
                );
            }
            let _ = stop(options, Some(&before.endpoint))?;
        }
    }
    let socket = socket
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_owned)
        .or_else(|| endpoint.filter(|value| parse_tcp(value).is_none()));
    let (info, _) = start(options, socket.as_deref())?;
    Ok(info)
}

fn status_endpoint(
    options: &ClientOptions,
    home: &std::path::Path,
    socket: Option<&str>,
) -> Option<String> {
    socket
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_owned)
        .or_else(|| options.endpoint.clone())
        .or_else(|| discover_endpoint(home))
}

fn info_at(options: &ClientOptions, endpoint: &str) -> Result<ServerInfoResult, String> {
    let mut connection = options.clone();
    connection.endpoint = Some(endpoint.to_owned());
    let (tx, _events) = mpsc::channel();
    let rpc = connect(&connection, tx).map_err(|error| error.to_string())?;
    handshake(&rpc, &connection).map_err(|error| error.to_string())?;
    let value = rpc
        .request(methods::SERVER_INFO, None)
        .map_err(|error| error.to_string())?;
    serde_json::from_value::<ServerInfoResult>(value)
        .map_err(|error| format!("invalid server.info response: {error}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn socket_choice_is_home_scoped_and_rejects_tcp() {
        let home = std::path::Path::new("D:\\kl-test-home");
        let socket = background_socket_name(home);
        assert!(socket.starts_with("kl-core-"));
        assert!(parse_tcp("127.0.0.1:8787").is_some());
        assert!(parse_tcp("tcp://127.0.0.1:8787").is_some());
        assert!(parse_tcp(&socket).is_none());
    }

    #[test]
    fn explicit_socket_takes_precedence_over_discovery() {
        let options = ClientOptions {
            endpoint: Some("configured".to_owned()),
            ..ClientOptions::default()
        };
        assert_eq!(
            status_endpoint(&options, std::path::Path::new("."), Some("override")),
            Some("override".to_owned())
        );
        assert_eq!(
            status_endpoint(&options, std::path::Path::new("."), None),
            Some("configured".to_owned())
        );
    }
}
