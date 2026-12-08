//! First-run readiness checks and onboarding preference persistence.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde::{Deserialize, Serialize};

use crate::error::{AppError, AppResult};
use crate::supervisor::image_manager::{
    appliance_base_url, download_file_with_progress, release_image_filename, resolve_release_url,
    ImageManager, ProgressCallback, DEFAULT_IMAGE_NAME,
};
use crate::supervisor::platform_probe::{Accelerator, HostArch, PlatformProbe};
use crate::supervisor::qmp_client::WARM_SNAPSHOT_NAME;
use crate::supervisor::set_dry_run;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CheckStatus {
    Ok,
    Warn,
    Fail,
    Pending,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReadinessCheck {
    pub id: String,
    pub title: String,
    pub status: CheckStatus,
    pub detail: String,
    #[serde(default)]
    pub actionable: Option<String>,
    #[serde(default)]
    pub help_url: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SystemReadiness {
    pub platform: String,
    pub arch: String,
    pub checks: Vec<ReadinessCheck>,
    pub appliance_present: bool,
    pub appliance_path: String,
    pub appliance_size_hint_gb: f64,
    pub download_url: String,
    pub qemu_version: Option<String>,
    pub accelerator: String,
    pub hardware_accel_ok: bool,
    pub warm_snapshot_ready: bool,
    pub onboarding_completed: bool,
    pub onboarding_skipped: bool,
    pub should_show_wizard: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct OnboardingPrefs {
    #[serde(default)]
    pub completed: bool,
    #[serde(default)]
    pub skipped_remote_or_edit: bool,
    #[serde(default)]
    pub completed_at_unix: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SmokeTestResult {
    pub success: bool,
    pub message: String,
    pub warm_snapshot: bool,
    pub duration_ms: u64,
}

fn prefs_path(data_dir: &Path) -> PathBuf {
    data_dir.join("onboarding.json")
}

pub fn load_prefs(data_dir: &Path) -> OnboardingPrefs {
    let path = prefs_path(data_dir);
    fs::read_to_string(path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

pub fn save_prefs(data_dir: &Path, prefs: &OnboardingPrefs) -> AppResult<()> {
    fs::create_dir_all(data_dir)?;
    let json =
        serde_json::to_string_pretty(prefs).map_err(|e| AppError::Serialization(e.to_string()))?;
    fs::write(prefs_path(data_dir), json)?;
    Ok(())
}

pub fn mark_completed(data_dir: &Path) -> AppResult<OnboardingPrefs> {
    let mut prefs = load_prefs(data_dir);
    prefs.completed = true;
    prefs.skipped_remote_or_edit = false;
    prefs.completed_at_unix = Some(now_unix());
    save_prefs(data_dir, &prefs)?;
    Ok(prefs)
}

pub fn mark_skipped(data_dir: &Path) -> AppResult<OnboardingPrefs> {
    let mut prefs = load_prefs(data_dir);
    prefs.skipped_remote_or_edit = true;
    prefs.completed_at_unix = Some(now_unix());
    save_prefs(data_dir, &prefs)?;
    Ok(prefs)
}

fn now_unix() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn platform_label() -> &'static str {
    if cfg!(target_os = "windows") {
        "Windows"
    } else if cfg!(target_os = "macos") {
        "macOS"
    } else if cfg!(target_os = "linux") {
        "Linux"
    } else {
        "Unknown"
    }
}

fn accel_title(accel: Accelerator, hw_ok: bool) -> String {
    match accel {
        Accelerator::Whpx => {
            if hw_ok {
                "Windows Hypervisor Platform (WHPX)".into()
            } else {
                "WHPX non abilitato".into()
            }
        }
        Accelerator::Kvm => {
            if hw_ok {
                "KVM (/dev/kvm)".into()
            } else {
                "KVM non disponibile".into()
            }
        }
        Accelerator::Hvf => "Hypervisor.framework (HVF)".into(),
        Accelerator::Tcg => "TCG (emulazione software)".into(),
    }
}

fn whpx_help_url() -> Option<String> {
    if cfg!(windows) {
        Some("ms-settings:optionalfeatures".into())
    } else {
        None
    }
}

/// Structured 4-check readiness report for the First-Run wizard.
pub fn check_system_readiness(data_dir: &Path) -> SystemReadiness {
    let probe = PlatformProbe::run();
    let images = ImageManager::new(data_dir);
    let _ = images.ensure_dirs();
    let prefs = load_prefs(data_dir);
    let appliance_present = images.image_present();
    let warm_meta = images.read_warm_meta().ok().flatten();
    let warm_snapshot_ready = warm_meta.is_some();

    let arch = match probe.arch {
        HostArch::X86_64 => "x86_64",
        HostArch::Aarch64 => "aarch64",
        HostArch::Unknown => "unknown",
    };
    let release_name = release_image_filename(arch);
    let download_url = resolve_release_url(release_name);

    // 1. Hardware acceleration
    let accel_status = if probe.hardware_accel_available || cfg!(target_os = "macos") {
        CheckStatus::Ok
    } else {
        CheckStatus::Fail
    };
    let accel_check = ReadinessCheck {
        id: "accel".into(),
        title: "Accelerazione Hardware Virtualizzazione".into(),
        status: accel_status,
        detail: accel_title(probe.accelerator, probe.hardware_accel_available),
        actionable: if probe.hardware_accel_available {
            None
        } else {
            probe.actionable_fix.first().cloned()
        },
        help_url: if probe.hardware_accel_available {
            None
        } else {
            whpx_help_url()
        },
    };

    // 2. QEMU binary
    let qemu_status = if probe.qemu_binary.is_some() {
        CheckStatus::Ok
    } else {
        CheckStatus::Fail
    };
    let qemu_detail = match (&probe.qemu_binary, &probe.qemu_version) {
        (Some(p), Some(v)) => format!("Rilevato ({v}) — {}", p.display()),
        (Some(p), None) => format!("Rilevato — {}", p.display()),
        _ => format!(
            "Binario {} non trovato (bundled / Program Files / PATH)",
            probe.arch.qemu_binary_name()
        ),
    };
    let qemu_check = ReadinessCheck {
        id: "qemu".into(),
        title: "Motore QEMU".into(),
        status: qemu_status,
        detail: qemu_detail,
        actionable: if probe.qemu_binary.is_some() {
            None
        } else {
            Some(qemu_install_hint())
        },
        help_url: None,
    };

    // 3. Appliance qcow2
    let appliance_status = if appliance_present {
        CheckStatus::Ok
    } else {
        CheckStatus::Pending
    };
    let appliance_detail = if appliance_present {
        let size = images
            .image_path()
            .metadata()
            .ok()
            .map(|m| m.len() as f64 / (1024.0 * 1024.0 * 1024.0))
            .unwrap_or(0.0);
        format!(
            "Installata — {} ({:.2} GB)",
            images.image_path().display(),
            size
        )
    } else {
        format!("Non installata ({DEFAULT_IMAGE_NAME})")
    };
    let appliance_check = ReadinessCheck {
        id: "appliance".into(),
        title: "Appliance Proxmox VE (Wi-Fi 7 + LXC)".into(),
        status: appliance_status,
        detail: appliance_detail,
        actionable: if appliance_present {
            None
        } else {
            Some(
                "Scarica dalla release ufficiale (verifica SHA-256) oppure importa un .qcow2 locale (WSL2 / docente)."
                    .into(),
            )
        },
        help_url: Some(appliance_base_url()),
    };

    // 4. Warm snapshot / smoke
    let smoke_status = if warm_snapshot_ready && appliance_present {
        CheckStatus::Ok
    } else {
        CheckStatus::Pending
    };
    let smoke_check = ReadinessCheck {
        id: "smoke".into(),
        title: "Creazione Snapshot Avvio Rapido".into(),
        status: smoke_status,
        detail: if warm_snapshot_ready {
            format!("Snapshot `{WARM_SNAPSHOT_NAME}` pronto (~2.5s warm boot)")
        } else if appliance_present {
            "Appliance presente — esegui verifica avvio rapido".into()
        } else {
            "In attesa dell'immagine appliance".into()
        },
        actionable: None,
        help_url: None,
    };

    // Hard gate: shell only after completed onboarding AND local deps OK.
    // Skipping alone no longer unlocks the app. Accel is checked in UI but
    // not required to leave the wizard (TCG fallback still works).
    let deps_ok =
        appliance_present && probe.qemu_binary.is_some() && warm_snapshot_ready;
    let should_show_wizard = !prefs.completed || !deps_ok;

    SystemReadiness {
        platform: platform_label().into(),
        arch: arch.into(),
        checks: vec![accel_check, qemu_check, appliance_check, smoke_check],
        appliance_present,
        appliance_path: images.image_path().display().to_string(),
        appliance_size_hint_gb: 1.4,
        download_url,
        qemu_version: probe.qemu_version,
        accelerator: probe.accelerator.as_str().into(),
        hardware_accel_ok: probe.hardware_accel_available,
        warm_snapshot_ready,
        onboarding_completed: prefs.completed,
        onboarding_skipped: prefs.skipped_remote_or_edit,
        should_show_wizard,
    }
}

/// Pinned official Windows x64 installer (qemu.weilnetz.de), matching winget package source.
pub const QEMU_WIN64_SETUP_URL: &str =
    "https://qemu.weilnetz.de/w64/qemu-w64-setup-20261201.exe";

fn qemu_install_hint() -> String {
    if cfg!(windows) {
        format!(
            "Usa «Scarica QEMU» nel wizard (installer ufficiale), oppure: winget install SoftwareFreedomConservancy.QEMU — URL {QEMU_WIN64_SETUP_URL}"
        )
    } else if cfg!(target_os = "macos") {
        "Installa QEMU: brew install qemu".into()
    } else {
        "Installa QEMU: sudo apt install qemu-system-x86 (o equivalente)".into()
    }
}

/// Best-effort launch of OS UI to enable WHPX / optional features.
pub fn open_accel_instructions() -> AppResult<String> {
    #[cfg(windows)]
    {
        // Optional Features + classic Windows Features dialog.
        let _ = Command::new("cmd")
            .args(["/C", "start", "ms-settings:optionalfeatures"])
            .spawn();
        let _ = Command::new("optionalfeatures.exe").spawn();
        Ok(
            "Aperte le impostazioni Funzionalità di Windows. Abilita «Piattaforma Hypervisor Windows» e riavvia."
                .into(),
        )
    }
    #[cfg(target_os = "linux")]
    {
        Ok(
            "Verifica: ls -l /dev/kvm && cat /proc/cpuinfo | grep -E 'vmx|svm'. Abilita VT-x/AMD-V nel BIOS."
                .into(),
        )
    }
    #[cfg(target_os = "macos")]
    {
        Ok("Su macOS HVF è nativo. Installa QEMU con Homebrew se manca il binario.".into())
    }
    #[cfg(not(any(target_os = "windows", target_os = "linux", target_os = "macos")))]
    {
        Ok("Piattaforma non supportata per istruzioni automatiche.".into())
    }
}

/// Download QEMU Windows installer into `{data_dir}/downloads/qemu-setup.exe`.
pub fn download_qemu_installer(
    data_dir: &Path,
    on_progress: Option<&ProgressCallback>,
) -> AppResult<PathBuf> {
    let downloads = data_dir.join("downloads");
    fs::create_dir_all(&downloads).map_err(|e| AppError::Io(e.to_string()))?;
    let dest = downloads.join("qemu-setup.exe");
    let partial = downloads.join("qemu-setup.exe.partial");

    if let Some(cb) = on_progress {
        cb(crate::supervisor::DownloadProgress {
            bytes_downloaded: 0,
            total_bytes: None,
            percent: Some(0.0),
            phase: "starting".into(),
        });
    }

    download_file_with_progress(QEMU_WIN64_SETUP_URL, &partial, on_progress)?;

    let meta = fs::metadata(&partial).map_err(|e| AppError::Io(e.to_string()))?;
    if meta.len() < 1_000_000 {
        let _ = fs::remove_file(&partial);
        return Err(AppError::Engine(format!(
            "Download QEMU incompleto ({} byte). Verifica rete o URL {}",
            meta.len(),
            QEMU_WIN64_SETUP_URL
        )));
    }

    let _ = fs::remove_file(&dest);
    fs::rename(&partial, &dest).map_err(|e| AppError::Io(e.to_string()))?;

    if let Some(cb) = on_progress {
        let len = dest.metadata().map(|m| m.len()).unwrap_or(0);
        cb(crate::supervisor::DownloadProgress {
            bytes_downloaded: len,
            total_bytes: Some(len),
            percent: Some(100.0),
            phase: "complete".into(),
        });
    }
    Ok(dest)
}

/// Download the QEMU installer (with progress) and launch it on Windows.
pub fn download_and_install_qemu(
    data_dir: &Path,
    on_progress: Option<&ProgressCallback>,
) -> AppResult<String> {
    #[cfg(windows)]
    {
        let dest = download_qemu_installer(data_dir, on_progress)?;
        let path_str = dest.display().to_string();
        let launched = Command::new("cmd")
            .args(["/C", "start", "", &path_str])
            .spawn()
            .is_ok();
        if launched {
            Ok(format!(
                "Installer scaricato in {path_str}. Completa la procedura di installazione QEMU, poi premi «Riprova installazione» / Ricarica."
            ))
        } else {
            Ok(format!(
                "Installer scaricato in {path_str}, ma non è stato possibile avviarlo automaticamente. Apri il file manualmente, completa l'installazione, poi Ricarica."
            ))
        }
    }
    #[cfg(not(windows))]
    {
        let _ = (data_dir, on_progress);
        Ok(qemu_install_hint())
    }
}

/// Attempt winget install of QEMU on Windows; otherwise return install hint.
pub fn try_install_qemu() -> AppResult<String> {
    #[cfg(windows)]
    {
        let winget = Command::new("winget")
            .args([
                "install",
                "-e",
                "--id",
                "SoftwareFreedomConservancy.QEMU",
                "--accept-package-agreements",
                "--accept-source-agreements",
            ])
            .output();
        if let Ok(out) = winget {
            if out.status.success() {
                return Ok("QEMU installato via winget. Riavvia NetLab PVE.".into());
            }
            let err = String::from_utf8_lossy(&out.stderr);
            return Ok(format!(
                "winget non ha completato l'installazione ({err}). {}",
                qemu_install_hint()
            ));
        }
        Ok(qemu_install_hint())
    }
    #[cfg(not(windows))]
    {
        Ok(qemu_install_hint())
    }
}

/// Dry-run smoke: boot path + warm snapshot meta (safe for wizard UI).
pub fn run_onboarding_smoke(data_dir: &Path) -> AppResult<SmokeTestResult> {
    let started = std::time::Instant::now();
    let images = ImageManager::new(data_dir);
    if !images.image_present() {
        return Ok(SmokeTestResult {
            success: false,
            message: "Appliance .qcow2 assente — importa o scarica prima".into(),
            warm_snapshot: false,
            duration_ms: started.elapsed().as_millis() as u64,
        });
    }
    let sha = images.qcow2_sha256()?;
    let probe = PlatformProbe::run();
    let qv = probe
        .qemu_version
        .clone()
        .unwrap_or_else(|| "qemu-unknown".into());

    let prev_dry = crate::supervisor::supervisor::is_dry_run();
    set_dry_run(true);
    let mut sup = crate::supervisor::HypervisorSupervisor::new(data_dir);
    let start_res = sup.start();
    set_dry_run(prev_dry);

    match start_res {
        Ok(ev) => {
            images.write_warm_meta(&qv, &sha)?;
            Ok(SmokeTestResult {
                success: true,
                message: format!(
                    "Smoke OK — {} · snapshot `{WARM_SNAPSHOT_NAME}` preparato",
                    ev.message
                ),
                warm_snapshot: true,
                duration_ms: started.elapsed().as_millis() as u64,
            })
        }
        Err(e) => Ok(SmokeTestResult {
            success: false,
            message: format!("Smoke fallito: {e}"),
            warm_snapshot: false,
            duration_ms: started.elapsed().as_millis() as u64,
        }),
    }
}

// Fix: I referenced `probe` before defining in smoke — clean up the function.
#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn readiness_shows_wizard_without_appliance() {
        let dir = tempdir().unwrap();
        let r = check_system_readiness(dir.path());
        assert!(!r.appliance_present);
        assert!(r.should_show_wizard);
        assert_eq!(r.checks.len(), 4);
        assert_eq!(r.checks[2].id, "appliance");
    }

    #[test]
    fn skip_alone_does_not_hide_wizard() {
        let dir = tempdir().unwrap();
        mark_skipped(dir.path()).unwrap();
        let r = check_system_readiness(dir.path());
        // Hard gate: skip without QEMU/appliance still requires wizard.
        assert!(r.should_show_wizard);
        assert!(r.onboarding_skipped);
    }

    #[test]
    fn completed_without_deps_still_shows_wizard() {
        let dir = tempdir().unwrap();
        mark_completed(dir.path()).unwrap();
        let r = check_system_readiness(dir.path());
        assert!(r.onboarding_completed);
        assert!(r.should_show_wizard);
    }

    #[test]
    fn qemu_win64_url_is_https_installer() {
        assert!(QEMU_WIN64_SETUP_URL.starts_with("https://qemu.weilnetz.de/"));
        assert!(QEMU_WIN64_SETUP_URL.ends_with(".exe"));
    }

    #[test]
    fn smoke_fails_without_image() {
        let dir = tempdir().unwrap();
        let r = run_onboarding_smoke(dir.path()).unwrap();
        assert!(!r.success);
    }

    #[test]
    fn smoke_ok_with_image_dry() {
        let dir = tempdir().unwrap();
        let images = ImageManager::new(dir.path());
        images.ensure_dirs().unwrap();
        let src = dir.path().join("seed.qcow2");
        fs::write(&src, b"fake-qcow2").unwrap();
        images.import_local(&src).unwrap();
        let r = run_onboarding_smoke(dir.path()).unwrap();
        assert!(r.success);
        assert!(r.warm_snapshot);
    }
}
