//! Execute FRR `vtysh` with argv vectors; expose Cisco-like equivalent CLI.

use crate::actions::GuestActionResult;
use crate::error::{AgentError, AgentResult};
use crate::exec::{format_cli_command, run_argv, run_argv_allow_failure};

/// Format a list of configure-mode lines as vtysh `-c` invocations (and a joined script form).
pub fn vtysh_equivalent_commands(lines: &[String]) -> Vec<String> {
    let mut out = Vec::with_capacity(lines.len() + 1);
    for line in lines {
        if line.starts_with('!') {
            out.push(line.clone());
            continue;
        }
        out.push(format_cli_command("vtysh", &["-c", line]));
    }
    // Also include a single multi -c form commonly used in automation.
    if !lines.is_empty() {
        let mut args: Vec<&str> = Vec::new();
        let owned: Vec<String> = lines
            .iter()
            .filter(|l| !l.starts_with('!'))
            .cloned()
            .collect();
        for l in &owned {
            args.push("-c");
            args.push(l.as_str());
        }
        out.push(format_cli_command("vtysh", &args));
    }
    out
}

pub fn run_vtysh_lines(lines: &[String]) -> AgentResult<GuestActionResult> {
    let filtered: Vec<&str> = lines
        .iter()
        .filter(|l| !l.starts_with('!'))
        .map(String::as_str)
        .collect();

    if filtered.is_empty() {
        return Err(AgentError::InvalidArgument(
            "nessun comando vtysh da eseguire".into(),
        ));
    }

    let mut argv: Vec<&str> = Vec::with_capacity(filtered.len() * 2);
    for line in &filtered {
        argv.push("-c");
        argv.push(line);
    }

    let out = run_argv("vtysh", &argv)?;
    let equiv = vtysh_equivalent_commands(lines);

    if !out.success {
        return Err(AgentError::Command(format!(
            "vtysh fallito: {}",
            out.stderr.trim()
        )));
    }

    Ok(GuestActionResult::ok(
        "frr_vtysh_apply",
        "configurazione FRR applicata via vtysh",
        equiv,
    )
    .with_output(out.stdout, out.stderr))
}

pub fn write_memory() -> AgentResult<GuestActionResult> {
    let lines = vec!["write memory".to_string()];
    let out = run_argv("vtysh", &["-c", "write memory"])?;
    let mut equiv = vtysh_equivalent_commands(&lines);
    equiv.push("! persists to /etc/frr/frr.conf".into());
    if !out.success {
        return Err(AgentError::Command(out.stderr));
    }
    Ok(GuestActionResult::ok(
        "frr_write_memory",
        "running-config salvata in /etc/frr/frr.conf",
        equiv,
    )
    .with_output(out.stdout, out.stderr))
}

/// Erase FRR startup-config (`write erase`).
pub fn erase_startup_config() -> AgentResult<GuestActionResult> {
    let lines = vec!["write erase".to_string()];
    let out = run_argv_allow_failure("vtysh", &["-c", "write erase"])?;
    let mut equiv = vtysh_equivalent_commands(&lines);
    equiv.push("rm -f /etc/frr/frr.conf".into());
    if out.success {
        let _ = std::fs::remove_file("/etc/frr/frr.conf");
    }
    Ok(GuestActionResult::ok(
        "frr_erase_config",
        "startup-config FRR cancellata (write erase)",
        equiv,
    )
    .with_output(out.stdout, out.stderr))
}

pub fn show_running_config() -> AgentResult<String> {
    let out = run_argv_allow_failure("vtysh", &["-c", "show running-config"])?;
    Ok(out.stdout)
}

pub fn show_startup_config() -> AgentResult<String> {
    match std::fs::read_to_string("/etc/frr/frr.conf") {
        Ok(s) => Ok(s),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            let out = run_argv_allow_failure("vtysh", &["-c", "show startup-config"])?;
            Ok(out.stdout)
        }
        Err(e) => Err(e.into()),
    }
}

pub fn vtysh_show(command: &str) -> String {
    let out = run_argv_allow_failure("vtysh", &["-c", command]).unwrap_or_else(|_| {
        crate::exec::CommandOutput {
            stdout: String::new(),
            stderr: String::new(),
            success: false,
            cli: format_cli_command("vtysh", &["-c", command]),
        }
    });
    out.stdout
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn equivalent_cli_uses_vtysh_dash_c() {
        let lines = vec![
            "configure terminal".into(),
            "router ospf".into(),
            "end".into(),
        ];
        let equiv = vtysh_equivalent_commands(&lines);
        assert!(
            equiv[0].contains("vtysh -c 'configure terminal'")
                || equiv[0].contains("vtysh -c configure")
        );
        assert!(equiv.iter().any(|c| c.contains("router ospf")));
        assert!(equiv.last().unwrap().matches("-c").count() >= 3);
    }
}
