use serde::{Deserialize, Serialize};

use crate::actions::GuestActionResult;
use crate::error::{AgentError, AgentResult};
use crate::exec::run_argv;
use crate::netlink_ip::parse_ip_address;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DiagnosticKind {
    Ping,
    Traceroute,
    Nslookup,
}

pub fn run_diagnostic_command(
    kind: DiagnosticKind,
    target: &str,
    count: Option<u32>,
) -> AgentResult<GuestActionResult> {
    validate_diagnostic_target(target)?;

    let (program, args_owned): (&str, Vec<String>) = match kind {
        DiagnosticKind::Ping => {
            let c = count.unwrap_or(4).clamp(1, 20).to_string();
            (
                "ping",
                vec!["-c".into(), c, "-W".into(), "2".into(), target.into()],
            )
        }
        DiagnosticKind::Traceroute => (
            "traceroute",
            vec![
                "-n".into(),
                "-w".into(),
                "2".into(),
                "-q".into(),
                "1".into(),
                target.into(),
            ],
        ),
        DiagnosticKind::Nslookup => ("nslookup", vec![target.into()]),
    };

    let args_ref: Vec<&str> = args_owned.iter().map(String::as_str).collect();
    let out = run_argv(program, &args_ref)?;

    Ok(GuestActionResult {
        success: out.success,
        action: format!("run_diagnostic_{}", kind_name(kind)),
        message: if out.success {
            format!("{program} completato verso {target}")
        } else {
            format!("{program} fallito verso {target}")
        },
        equivalent_cli_commands: vec![out.cli],
        stdout: Some(out.stdout),
        stderr: Some(out.stderr),
    })
}

fn kind_name(kind: DiagnosticKind) -> &'static str {
    match kind {
        DiagnosticKind::Ping => "ping",
        DiagnosticKind::Traceroute => "traceroute",
        DiagnosticKind::Nslookup => "nslookup",
    }
}

fn validate_diagnostic_target(target: &str) -> AgentResult<()> {
    let t = target.trim();
    if t.is_empty() || t.len() > 253 {
        return Err(AgentError::ForbiddenDiagnostic(
            "target vuoto o troppo lungo".into(),
        ));
    }
    // Allow IPs or conservative DNS labels — reject shell metacharacters.
    if t.chars().any(|c| {
        matches!(
            c,
            ';' | '|' | '&' | '$' | '`' | '\n' | '\r' | '>' | '<' | '(' | ')' | '{' | '}' | ' '
        )
    }) {
        return Err(AgentError::ForbiddenDiagnostic(format!(
            "caratteri non ammessi nel target '{t}'"
        )));
    }
    if parse_ip_address(t).is_ok() {
        return Ok(());
    }
    if t.chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '.' | '_'))
    {
        return Ok(());
    }
    Err(AgentError::ForbiddenDiagnostic(format!(
        "target non valido: '{t}'"
    )))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_ip_and_hostname_targets() {
        assert!(validate_diagnostic_target("8.8.8.8").is_ok());
        assert!(validate_diagnostic_target("netlab.lab").is_ok());
        assert!(validate_diagnostic_target("2001:db8::1").is_ok());
    }

    #[test]
    fn rejects_shell_metacharacters() {
        assert!(validate_diagnostic_target("a;rm").is_err());
        assert!(validate_diagnostic_target("$(reboot)").is_err());
        assert!(validate_diagnostic_target("host name").is_err());
    }
}
