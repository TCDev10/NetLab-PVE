//! Safe argv execution with timeout — never `sh -c` with unsanitized input.

use std::ffi::OsStr;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::time::Duration;

use crate::error::{HostError, HostResult};

pub const DEFAULT_CMD_TIMEOUT: Duration = Duration::from_secs(15);

static DRY_RUN: AtomicBool = AtomicBool::new(false);

/// When enabled, `run_checked` / `run_allow_failure` do not spawn processes.
pub fn set_dry_run(enabled: bool) {
    DRY_RUN.store(enabled, Ordering::SeqCst);
}

pub fn is_dry_run() -> bool {
    DRY_RUN.load(Ordering::SeqCst)
        || std::env::var("NETLAB_HOST_DRY_RUN").ok().as_deref() == Some("1")
}

fn dry_run() -> bool {
    is_dry_run()
}

#[derive(Debug, Clone)]
pub struct CommandOutput {
    pub stdout: String,
    pub stderr: String,
    pub success: bool,
    pub cli: String,
}

pub fn format_cli_command(program: &str, args: &[&str]) -> String {
    let mut parts = Vec::with_capacity(args.len() + 1);
    parts.push(shell_quote(program));
    for arg in args {
        parts.push(shell_quote(arg));
    }
    parts.join(" ")
}

fn shell_quote(value: &str) -> String {
    if value.is_empty() {
        return "''".into();
    }
    if value.chars().all(|c| {
        c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | '/' | ':' | '=' | '@' | '%')
    }) {
        return value.to_string();
    }
    format!("'{}'", value.replace('\'', "'\\''"))
}

pub fn validate_iface_name(name: &str) -> HostResult<()> {
    if name.is_empty() || name.len() > 15 {
        return Err(HostError::InvalidArgument(format!(
            "nome interfaccia non valido: '{name}'"
        )));
    }
    if !name
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-' | ':'))
    {
        return Err(HostError::InvalidArgument(format!(
            "caratteri non ammessi in interfaccia '{name}'"
        )));
    }
    Ok(())
}

pub fn validate_link_id(link_id: &str) -> HostResult<()> {
    if link_id.is_empty() || link_id.len() > 128 {
        return Err(HostError::InvalidArgument(
            "link_id vuoto o troppo lungo".into(),
        ));
    }
    if !link_id
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
    {
        return Err(HostError::InvalidArgument(format!(
            "link_id non valido: '{link_id}'"
        )));
    }
    Ok(())
}

fn run_argv_timeout(program: &str, args: &[&str], timeout: Duration) -> HostResult<CommandOutput> {
    let cli = format_cli_command(program, args);
    let program_owned = program.to_string();
    let args_owned: Vec<String> = args.iter().map(|s| (*s).to_string()).collect();

    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let result = Command::new(&program_owned)
            .args(args_owned.iter().map(OsStr::new))
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .output();
        let _ = tx.send(result);
    });

    match rx.recv_timeout(timeout) {
        Ok(Ok(output)) => Ok(CommandOutput {
            stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
            stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
            success: output.status.success(),
            cli,
        }),
        Ok(Err(e)) => Err(HostError::Command(format!(
            "impossibile eseguire `{cli}`: {e}"
        ))),
        Err(mpsc::RecvTimeoutError::Timeout) => Err(HostError::Timeout(cli)),
        Err(mpsc::RecvTimeoutError::Disconnected) => Err(HostError::Command(format!(
            "canale comando chiuso per `{cli}`"
        ))),
    }
}

pub fn run_checked(program: &str, args: &[&str]) -> HostResult<CommandOutput> {
    let cli = format_cli_command(program, args);
    if dry_run() {
        return Ok(CommandOutput {
            stdout: String::new(),
            stderr: String::new(),
            success: true,
            cli,
        });
    }
    let out = run_argv_timeout(program, args, DEFAULT_CMD_TIMEOUT)?;
    if !out.success {
        return Err(HostError::Command(format!(
            "{}: {}",
            out.cli,
            out.stderr.trim()
        )));
    }
    Ok(out)
}

pub fn run_allow_failure(program: &str, args: &[&str]) -> HostResult<CommandOutput> {
    let cli = format_cli_command(program, args);
    if dry_run() {
        // br-exists returns failure in dry-run so add-br path is exercised.
        let success = !(program == "ovs-vsctl" && args.first() == Some(&"br-exists"));
        return Ok(CommandOutput {
            stdout: String::new(),
            stderr: String::new(),
            success,
            cli,
        });
    }
    match run_argv_timeout(program, args, DEFAULT_CMD_TIMEOUT) {
        Ok(out) => Ok(out),
        Err(HostError::Timeout(cli)) => Ok(CommandOutput {
            stdout: String::new(),
            stderr: "timeout".into(),
            success: false,
            cli,
        }),
        Err(e) => Err(e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_names() {
        assert!(validate_iface_name("veth0").is_ok());
        assert!(validate_iface_name("veth;rm").is_err());
        assert!(validate_link_id("link-1").is_ok());
        assert!(validate_link_id("../x").is_err());
    }
}
