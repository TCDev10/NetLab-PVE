//! Host platform / accelerator detection for the embedded QEMU engine.

use std::path::{Path, PathBuf};
use std::process::Command;

use serde::{Deserialize, Serialize};

use crate::error::{AppError, AppResult};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HostArch {
    X86_64,
    Aarch64,
    Unknown,
}

impl HostArch {
    pub fn detect() -> Self {
        match std::env::consts::ARCH {
            "x86_64" => Self::X86_64,
            "aarch64" => Self::Aarch64,
            _ => Self::Unknown,
        }
    }

    pub fn qemu_binary_name(self) -> &'static str {
        match self {
            Self::X86_64 => "qemu-system-x86_64",
            Self::Aarch64 => "qemu-system-aarch64",
            Self::Unknown => "qemu-system-x86_64",
        }
    }

    #[allow(dead_code)]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::X86_64 => "x86_64",
            Self::Aarch64 => "aarch64",
            Self::Unknown => "unknown",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Accelerator {
    Kvm,
    Whpx,
    Hvf,
    Tcg,
}

impl Accelerator {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Kvm => "kvm",
            Self::Whpx => "whpx",
            Self::Hvf => "hvf",
            Self::Tcg => "tcg",
        }
    }

    pub fn qemu_accel_arg(self) -> &'static str {
        self.as_str()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlatformProbe {
    pub arch: HostArch,
    pub qemu_binary: Option<PathBuf>,
    pub qemu_version: Option<String>,
    pub accelerator: Accelerator,
    pub hardware_accel_available: bool,
    pub diagnostics: Vec<String>,
    pub actionable_fix: Vec<String>,
}

impl PlatformProbe {
    pub fn run() -> Self {
        let arch = HostArch::detect();
        let mut diagnostics = Vec::new();
        let mut actionable = Vec::new();

        let qemu_binary = find_qemu_binary(arch);
        let qemu_version = qemu_binary
            .as_ref()
            .and_then(|p| probe_qemu_version(p).ok());

        if qemu_binary.is_none() {
            diagnostics.push(format!(
                "Binario {} non trovato in PATH",
                arch.qemu_binary_name()
            ));
            actionable.push(
                "Installa QEMU (es. winget install SoftwareFreedomConservancy.QEMU, \
                 apt install qemu-system, brew install qemu) e riavvia NetLab."
                    .into(),
            );
        } else if let Some(v) = &qemu_version {
            diagnostics.push(format!("QEMU rilevato: {v}"));
        }

        let (accelerator, hw_ok) = detect_accelerator(arch, &mut diagnostics, &mut actionable);

        Self {
            arch,
            qemu_binary,
            qemu_version,
            accelerator,
            hardware_accel_available: hw_ok,
            diagnostics,
            actionable_fix: actionable,
        }
    }

    pub fn require_qemu(&self) -> AppResult<PathBuf> {
        self.qemu_binary.clone().ok_or_else(|| {
            AppError::Engine(format!(
                "QEMU non disponibile. {}",
                self.actionable_fix.first().cloned().unwrap_or_default()
            ))
        })
    }
}

fn find_qemu_binary(arch: HostArch) -> Option<PathBuf> {
    let name = arch.qemu_binary_name();
    let exe = if cfg!(windows) {
        format!("{name}.exe")
    } else {
        name.to_string()
    };

    // 1) Bundled next to the NetLab binary / resources
    if let Ok(exe_path) = std::env::current_exe() {
        if let Some(dir) = exe_path.parent() {
            for rel in [
                PathBuf::from(&exe),
                PathBuf::from("qemu").join(&exe),
                PathBuf::from("resources").join("qemu").join(&exe),
                PathBuf::from("..").join("qemu").join(&exe),
            ] {
                let c = dir.join(rel);
                if c.is_file() {
                    return Some(c);
                }
            }
        }
    }

    // 2) PATH
    if let Ok(p) = which(name) {
        return Some(p);
    }

    // 3) Common Windows install locations
    #[cfg(windows)]
    {
        let candidates = [
            PathBuf::from(r"C:\Program Files\qemu").join(&exe),
            PathBuf::from(r"C:\Program Files (x86)\qemu").join(&exe),
        ];
        for c in candidates {
            if c.is_file() {
                return Some(c);
            }
        }
    }
    None
}

fn which(name: &str) -> AppResult<PathBuf> {
    #[cfg(windows)]
    let cmd = Command::new("where").arg(name).output();
    #[cfg(not(windows))]
    let cmd = Command::new("which").arg(name).output();

    let out = cmd.map_err(|e| AppError::Io(e.to_string()))?;
    if !out.status.success() {
        return Err(AppError::Message(format!("{name} non in PATH")));
    }
    let line = String::from_utf8_lossy(&out.stdout);
    let first = line.lines().next().unwrap_or("").trim();
    if first.is_empty() {
        return Err(AppError::Message(format!("{name} non in PATH")));
    }
    Ok(PathBuf::from(first))
}

pub fn probe_qemu_version(binary: &Path) -> AppResult<String> {
    let out = Command::new(binary)
        .arg("--version")
        .output()
        .map_err(|e| AppError::Io(e.to_string()))?;
    if !out.status.success() {
        return Err(AppError::Engine("qemu --version fallito".into()));
    }
    let text = String::from_utf8_lossy(&out.stdout);
    let line = text.lines().next().unwrap_or("").trim();
    Ok(line.to_string())
}

fn detect_accelerator(
    arch: HostArch,
    diagnostics: &mut Vec<String>,
    actionable: &mut Vec<String>,
) -> (Accelerator, bool) {
    #[cfg(target_os = "linux")]
    {
        let _ = arch;
        if Path::new("/dev/kvm").exists() {
            diagnostics.push("Acceleratore KVM disponibile (/dev/kvm)".into());
            return (Accelerator::Kvm, true);
        }
        diagnostics.push("KVM non disponibile: /dev/kvm assente".into());
        actionable.push(
            "Abilita la virtualizzazione nel BIOS/UEFI (Intel VT-x / AMD-V) e assicurati \
             che il modulo kvm sia caricato (modprobe kvm_intel|kvm_amd)."
                .into(),
        );
        return (Accelerator::Tcg, false);
    }

    #[cfg(target_os = "windows")]
    {
        let _ = arch;
        if whpx_likely_available() {
            diagnostics.push("Acceleratore WHPX rilevato (Windows Hypervisor Platform)".into());
            return (Accelerator::Whpx, true);
        }
        diagnostics.push("WHPX non disponibile o non abilitato".into());
        actionable.push(
            "In Attiva o disattiva funzionalità di Windows abilita \
             «Piattaforma Hypervisor Windows» e «Piattaforma macchina virtuale», \
             poi riavvia. Verifica anche che la virtualizzazione sia attiva nel BIOS."
                .into(),
        );
        (Accelerator::Tcg, false)
    }

    #[cfg(target_os = "macos")]
    {
        let _ = arch;
        diagnostics.push("Acceleratore HVF (Hypervisor.framework) su macOS".into());
        (Accelerator::Hvf, true)
    }

    #[cfg(not(any(target_os = "linux", target_os = "windows", target_os = "macos")))]
    {
        let _ = (arch, diagnostics, actionable);
        (Accelerator::Tcg, false)
    }
}

#[cfg(windows)]
fn whpx_likely_available() -> bool {
    // Best-effort: presence of WinHvPlatform.dll or Hyper-V / WHP optional feature.
    let system_root = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
    let dll = Path::new(&system_root)
        .join("System32")
        .join("WinHvPlatform.dll");
    if dll.is_file() {
        return true;
    }
    // Fallback probe via systeminfo is slow; prefer dll check.
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_arch_and_runs_probe() {
        let probe = PlatformProbe::run();
        assert_ne!(probe.arch, HostArch::Unknown);
        assert!(!probe.accelerator.as_str().is_empty());
    }
}
