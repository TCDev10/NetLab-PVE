use std::path::{Path, PathBuf};
use std::process::Command;

use crate::error::{AgentError, AgentResult};

/// Abstraction over host commands so unit tests can inject fixtures.
pub trait WifiHost: Send + Sync {
    fn interface_exists(&self, iface: &str) -> bool;
    fn run_iw(&self, args: &[&str]) -> AgentResult<String>;
    fn write_file(&self, path: &Path, contents: &str) -> AgentResult<()>;
    fn run_command(&self, program: &str, args: &[&str]) -> AgentResult<String>;
}

/// Production host that shells out to real `iw` / filesystem.
#[derive(Debug, Default, Clone)]
pub struct RealWifiHost;

impl WifiHost for RealWifiHost {
    fn interface_exists(&self, iface: &str) -> bool {
        PathBuf::from(format!("/sys/class/net/{iface}")).exists()
    }

    fn run_iw(&self, args: &[&str]) -> AgentResult<String> {
        self.run_command("iw", args)
    }

    fn write_file(&self, path: &Path, contents: &str) -> AgentResult<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(path, contents)?;
        Ok(())
    }

    fn run_command(&self, program: &str, args: &[&str]) -> AgentResult<String> {
        let output = Command::new(program)
            .args(args)
            .output()
            .map_err(|e| AgentError::Command(format!("impossibile eseguire {program}: {e}")))?;

        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            return Err(AgentError::Command(format!(
                "{program} {} fallito: {stderr}",
                args.join(" ")
            )));
        }

        Ok(String::from_utf8_lossy(&output.stdout).into_owned())
    }
}
