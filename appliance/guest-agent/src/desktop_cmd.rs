//! Allowlisted desktop Command Prompt / IDE commands inside the guest.

use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::actions::GuestActionResult;
use crate::error::{AgentError, AgentResult};
use crate::exec::{format_cli_command, run_argv, run_argv_allow_failure};
use crate::services_manager::process::is_dry_run;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DesktopCommandKind {
    Ping,
    Traceroute,
    IpAddr,
    IpConfig,
    Nslookup,
    Arp,
    WgShow,
    /// Raw allowlisted argv: program must be in the safe list.
    Raw,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DesktopCommandRequest {
    pub kind: DesktopCommandKind,
    #[serde(default)]
    pub target: Option<String>,
    #[serde(default)]
    pub count: Option<u32>,
    /// For `Raw`: program name (python3, node, wg, ip, …).
    #[serde(default)]
    pub program: Option<String>,
    #[serde(default)]
    pub args: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RunScriptRequest {
    pub language: String,
    pub source: String,
}

fn validate_target(target: &str) -> AgentResult<()> {
    let t = target.trim();
    if t.is_empty() || t.len() > 253 {
        return Err(AgentError::ForbiddenDiagnostic("target non valido".into()));
    }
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
    Ok(())
}

fn allowed_program(program: &str) -> bool {
    matches!(
        program,
        "ping"
            | "traceroute"
            | "tracepath"
            | "ip"
            | "nslookup"
            | "arp"
            | "wg"
            | "python3"
            | "python"
            | "node"
            | "nodejs"
            | "curl"
            | "nft"
    )
}

pub fn run_desktop_command(req: &DesktopCommandRequest) -> AgentResult<GuestActionResult> {
    if is_dry_run() {
        let cli = format!("# dry-run {:?}", req.kind);
        return Ok(GuestActionResult::ok(
            "run_desktop_command",
            "dry-run desktop command",
            vec![cli.clone()],
        )
        .with_output(format!("[dry-run] {:?} ok\n", req.kind), String::new()));
    }

    let (program, args_owned): (&str, Vec<String>) = match req.kind {
        DesktopCommandKind::Ping => {
            let target = req.target.as_deref().unwrap_or("");
            validate_target(target)?;
            let c = req.count.unwrap_or(4).clamp(1, 20).to_string();
            (
                "ping",
                vec!["-c".into(), c, "-W".into(), "2".into(), target.into()],
            )
        }
        DesktopCommandKind::Traceroute => {
            let target = req.target.as_deref().unwrap_or("");
            validate_target(target)?;
            (
                "traceroute",
                vec![
                    "-n".into(),
                    "-w".into(),
                    "2".into(),
                    "-q".into(),
                    "1".into(),
                    target.into(),
                ],
            )
        }
        DesktopCommandKind::IpAddr | DesktopCommandKind::IpConfig => {
            ("ip", vec!["-br".into(), "addr".into()])
        }
        DesktopCommandKind::Nslookup => {
            let target = req.target.as_deref().unwrap_or("");
            validate_target(target)?;
            ("nslookup", vec![target.into()])
        }
        DesktopCommandKind::Arp => ("ip", vec!["neigh".into(), "show".into()]),
        DesktopCommandKind::WgShow => ("wg", vec!["show".into(), "all".into()]),
        DesktopCommandKind::Raw => {
            let program = req
                .program
                .as_deref()
                .ok_or_else(|| AgentError::InvalidArgument("program richiesto".into()))?;
            if !allowed_program(program) {
                return Err(AgentError::ForbiddenDiagnostic(format!(
                    "programma non consentito: {program}"
                )));
            }
            for a in &req.args {
                if a.chars()
                    .any(|c| matches!(c, ';' | '|' | '&' | '`' | '\n' | '\r'))
                {
                    return Err(AgentError::ForbiddenDiagnostic(
                        "argomenti non sicuri".into(),
                    ));
                }
            }
            (program, req.args.clone())
        }
    };

    let args_ref: Vec<&str> = args_owned.iter().map(String::as_str).collect();
    let out = run_argv_allow_failure(program, &args_ref)?;
    Ok(GuestActionResult {
        success: out.success,
        action: "run_desktop_command".into(),
        message: if out.success {
            format!("{program} ok")
        } else {
            format!("{program} exit non-zero")
        },
        equivalent_cli_commands: vec![out.cli],
        stdout: Some(out.stdout),
        stderr: Some(out.stderr),
    })
}

pub fn run_guest_script(req: &RunScriptRequest) -> AgentResult<GuestActionResult> {
    let lang = req.language.trim().to_ascii_lowercase();
    let (program, ext) = match lang.as_str() {
        "python" | "python3" | "py" => ("python3", "py"),
        "javascript" | "js" | "node" => ("node", "js"),
        _ => {
            return Err(AgentError::InvalidArgument(format!(
                "linguaggio non supportato: {}",
                req.language
            )))
        }
    };
    if req.source.len() > 256_000 {
        return Err(AgentError::InvalidArgument(
            "script troppo grande (max 256KB)".into(),
        ));
    }

    if is_dry_run() {
        return Ok(GuestActionResult::ok(
            "run_guest_script",
            format!("dry-run {lang}"),
            vec![format!("{program} /tmp/script.{ext}")],
        )
        .with_output(format!("[dry-run] executed {lang} script\n"), String::new()));
    }

    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let path = PathBuf::from(format!("/tmp/netlab-ide-{stamp}.{ext}"));
    fs::write(&path, &req.source)?;
    let path_str = path.display().to_string();
    let out = run_argv(program, &[&path_str]);
    let _ = fs::remove_file(&path);
    let out = out?;
    Ok(GuestActionResult {
        success: out.success,
        action: "run_guest_script".into(),
        message: format!("{program} terminato"),
        equivalent_cli_commands: vec![format_cli_command(program, &[&path_str])],
        stdout: Some(out.stdout),
        stderr: Some(out.stderr),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_shell_meta_in_target() {
        assert!(validate_target("a;b").is_err());
        assert!(validate_target("netlab.lab").is_ok());
    }
}
