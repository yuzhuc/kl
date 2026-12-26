mod cli;

use kl_tui::client::ClientError;
use kl_tui::protocol::error_codes;
use std::process::ExitCode;

fn main() -> ExitCode {
    let args = std::env::args().skip(1).collect::<Vec<_>>();
    let options = match cli::parse_args(args) {
        Ok(options) => options,
        Err(error) => {
            eprintln!("kl: {error}");
            return ExitCode::from(64);
        }
    };
    match cli::run(options) {
        Ok(code) => ExitCode::from(code.clamp(0, 255) as u8),
        Err(error) => ExitCode::from(report_error(&error)),
    }
}

fn report_error(error: &cli::CliError) -> u8 {
    match error {
        cli::CliError::Usage(message) => {
            eprintln!("kl: {message}");
            64
        }
        cli::CliError::Config(message) => {
            eprintln!("kl: {message}");
            78
        }
        cli::CliError::Validation(message) => {
            eprintln!("kl: {message}");
            1
        }
        cli::CliError::Cancelled => {
            eprintln!("kl: cancelled");
            130
        }
        cli::CliError::Io(error) => {
            eprintln!("kl: {error}");
            if error.kind() == std::io::ErrorKind::NotFound {
                2
            } else {
                1
            }
        }
        cli::CliError::Client(ClientError::Rpc { code, message, .. })
            if *code == error_codes::PROVIDER_UNAVAILABLE =>
        {
            eprintln!("kl: {message}");
            eprintln!(
                "kl: enable at least one model for this provider in your configuration \
                 (kl provider add or the provider TOML file), then retry."
            );
            1
        }
        cli::CliError::Client(ClientError::Rpc { code, message, .. }) => {
            eprintln!("kl: core error {code}: {message}");
            1
        }
        cli::CliError::Client(ClientError::Io(message)) => {
            eprintln!("kl: {message}");
            if message.contains("could not find") || message.contains("not found") {
                2
            } else {
                1
            }
        }
        cli::CliError::Client(error) => {
            eprintln!("kl: {error}");
            1
        }
    }
}
