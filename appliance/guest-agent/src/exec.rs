//! Safe process execution: argv vectors only, never `sh -c` with unsanitized input.

use std::ffi::OsStr;
use std::process::{Command, Output, Stdio};

use crate::error::{AgentError, AgentResult};

/// Format an argv vector as a shell-like string for `equivalent_cli_commands`.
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
    if value
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | '/' | ':' | '=' | '@'))
    {
        return value.to_string();
    }
    format!("'{}'", value.replace('\'', "'\\''"))
}

#[derive(Debug, Clone)]
pub struct CommandOutput {
    pub stdout: String,
    pub stderr: String,
    pub success: bool,
    pub cli: String,
}

pub fn run_argv(program: &str, args: &[&str]) -> AgentResult<CommandOutput> {
    let cli = format_cli_command(program, args);
    let output = Command::new(program)
        .args(args.iter().map(OsStr::new))
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
        .map_err(|e| AgentError::Command(format!("impossibile eseguire `{cli}`: {e}")))?;

    Ok(to_command_output(cli, output))
}

pub fn run_argv_allow_failure(program: &str, args: &[&str]) -> AgentResult<CommandOutput> {
    let cli = format_cli_command(program, args);
    match Command::new(program)
        .args(args.iter().map(OsStr::new))
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
    {
        Ok(output) => Ok(to_command_output(cli, output)),
        Err(e) => Ok(CommandOutput {
            stdout: String::new(),
            stderr: e.to_string(),
            success: false,
            cli,
        }),
    }
}

fn to_command_output(cli: String, output: Output) -> CommandOutput {
    CommandOutput {
        stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
        stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
        success: output.status.success(),
        cli,
    }
}

/// Validate Linux interface names (IFNAMSIZ-safe subset).
pub fn validate_iface_name(name: &str) -> AgentResult<()> {
    if name.is_empty() || name.len() > 15 {
        return Err(AgentError::InvalidInterface(format!(
            "'{name}' lunghezza non valida (1–15)"
        )));
    }
    if !name
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-' | ':'))
    {
        return Err(AgentError::InvalidInterface(format!(
            "'{name}' contiene caratteri non ammessi"
        )));
    }
    if name == "." || name == ".." {
        return Err(AgentError::InvalidInterface(name.into()));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_cli_with_quotes_when_needed() {
        assert_eq!(
            format_cli_command("ip", &["addr", "add", "10.0.0.1/24", "dev", "eth0"]),
            "ip addr add 10.0.0.1/24 dev eth0"
        );
        assert_eq!(
            format_cli_command("ping", &["-c", "1", "host name"]),
            "ping -c 1 'host name'"
        );
    }

    #[test]
    fn rejects_unsafe_iface_names() {
        assert!(validate_iface_name("eth0").is_ok());
        assert!(validate_iface_name("br-lan").is_ok());
        assert!(validate_iface_name("../x").is_err());
        assert!(validate_iface_name("eth0;rm").is_err());
        assert!(validate_iface_name("").is_err());
    }
}
