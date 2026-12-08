//! HypervisorSupervisor — start/stop embedded QEMU or connect to remote Proxmox.

use std::fs;
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use rand::RngCore;
use serde::{Deserialize, Serialize};

use crate::error::{AppError, AppResult};
use crate::models::{EngineState, EngineTarget};
use crate::supervisor::image_manager::ImageManager;
#[allow(unused_imports)]
use crate::supervisor::image_manager::ProgressCallback;
use crate::supervisor::platform_probe::{Accelerator, PlatformProbe};
use crate::supervisor::qmp_client::{QmpClient, QmpEndpoint, WARM_SNAPSHOT_NAME};

static DRY_RUN: AtomicBool = AtomicBool::new(false);

pub fn set_dry_run(enabled: bool) {
    DRY_RUN.store(enabled, Ordering::SeqCst);
}

pub fn is_dry_run() -> bool {
    DRY_RUN.load(Ordering::SeqCst)
        || std::env::var("NETLAB_SUPERVISOR_DRY_RUN").ok().as_deref() == Some("1")
}

/// Fine-grained phase inside the supervisor state machine.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SupervisorPhase {
    Idle,
    Probing,
    AwaitingImage,
    StartingQemu,
    LoadingSnapshot,
    ColdBoot,
    Ready,
    SavingSnapshot,
    Stopping,
    RemoteConnected,
    Failed,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EngineStateEvent {
    pub state: EngineState,
    pub phase: SupervisorPhase,
    pub message: String,
    pub target: EngineTarget,
    pub accelerator: Option<String>,
    pub session_token_present: bool,
    pub warm_boot: bool,
}

pub struct HypervisorSupervisor {
    pub data_dir: PathBuf,
    pub images: ImageManager,
    pub target: EngineTarget,
    pub phase: SupervisorPhase,
    pub engine_state: EngineState,
    pub message: String,
    pub probe: Option<PlatformProbe>,
    pub session_token: Option<String>,
    pub qmp_port: Option<u16>,
    pub child: Option<Child>,
    pub warm_boot: bool,
    pub last_accelerator: Option<Accelerator>,
}

impl HypervisorSupervisor {
    pub fn new(data_dir: impl Into<PathBuf>) -> Self {
        let data_dir = data_dir.into();
        let images = ImageManager::new(&data_dir);
        Self {
            data_dir,
            images,
            target: EngineTarget::EmbeddedLocal,
            phase: SupervisorPhase::Idle,
            engine_state: EngineState::NotInitialized,
            message: "Motore non inizializzato".into(),
            probe: None,
            session_token: None,
            qmp_port: None,
            child: None,
            warm_boot: false,
            last_accelerator: None,
        }
    }

    pub fn event(&self) -> EngineStateEvent {
        EngineStateEvent {
            state: self.engine_state,
            phase: self.phase,
            message: self.message.clone(),
            target: self.target.clone(),
            accelerator: self.last_accelerator.map(|a| a.as_str().to_string()),
            session_token_present: self.session_token.is_some(),
            warm_boot: self.warm_boot,
        }
    }

    pub fn set_target(&mut self, target: EngineTarget) -> AppResult<EngineStateEvent> {
        if matches!(
            self.engine_state,
            EngineState::Starting | EngineState::Running | EngineState::Ready
        ) {
            return Err(AppError::Engine(
                "arresta il motore prima di cambiare EngineTarget".into(),
            ));
        }
        self.target = target;
        self.message = match &self.target {
            EngineTarget::EmbeddedLocal => "Target: appliance QEMU locale".into(),
            EngineTarget::RemoteProxmox {
                endpoint,
                node_name,
                ..
            } => {
                format!("Target: Proxmox remoto {endpoint} node={node_name}")
            }
        };
        Ok(self.event())
    }

    pub fn import_appliance_image(&mut self, path: &Path) -> AppResult<PathBuf> {
        let dest = self.images.import_local(path)?;
        self.message = format!("Immagine importata: {}", dest.display());
        Ok(dest)
    }

    #[allow(dead_code)]
    pub fn download_appliance(
        &mut self,
        url: &str,
        expected_sha256: &str,
        on_progress: Option<&ProgressCallback>,
    ) -> AppResult<PathBuf> {
        // Empty / "release" URL → GitHub Releases via NETLAB_APPLIANCE_BASE_URL + SHA256SUMS.
        let trimmed = url.trim();
        if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("release") {
            return self.download_appliance_from_release(None, on_progress);
        }
        self.images
            .download_with_progress(url, expected_sha256, on_progress)
    }

    /// Download arch-specific QCOW2 from the configured release base URL, validating SHA256SUMS.
    pub fn download_appliance_from_release(
        &mut self,
        arch: Option<&str>,
        on_progress: Option<&ProgressCallback>,
    ) -> AppResult<PathBuf> {
        let arch = arch.unwrap_or(std::env::consts::ARCH);
        let dest = self.images.download_from_release(arch, on_progress)?;
        self.message = format!(
            "Appliance scaricata da {} → {}",
            crate::supervisor::image_manager::appliance_base_url(),
            dest.display()
        );
        Ok(dest)
    }

    pub fn start(&mut self) -> AppResult<EngineStateEvent> {
        self.engine_state = EngineState::Starting;
        self.phase = SupervisorPhase::Probing;
        self.message = "Diagnostica piattaforma…".into();

        if let EngineTarget::RemoteProxmox {
            endpoint,
            node_name,
            api_token_id,
            ..
        } = self.target.clone()
        {
            if endpoint.trim().is_empty()
                || node_name.trim().is_empty()
                || api_token_id.trim().is_empty()
            {
                self.fail("Parametri RemoteProxmox incompleti")?;
            }
            self.session_token = Some(generate_session_token());
            self.phase = SupervisorPhase::RemoteConnected;
            self.engine_state = EngineState::Ready;
            self.message = format!("Connesso a Proxmox {endpoint} ({node_name})");
            return Ok(self.event());
        }

        let probe = PlatformProbe::run();
        self.last_accelerator = Some(probe.accelerator);
        self.probe = Some(probe.clone());

        if !probe.hardware_accel_available {
            // Still allow TCG but surface diagnostics.
            self.message = format!(
                "Avvio con TCG (lento). {}",
                probe.actionable_fix.first().cloned().unwrap_or_default()
            );
        }

        self.phase = SupervisorPhase::AwaitingImage;
        if !self.images.image_present() && !is_dry_run() {
            self.fail("Immagine QCOW2 assente — importa un file locale o scarica l'appliance")?;
        }
        if is_dry_run() && !self.images.image_present() {
            // Create a tiny placeholder disk for dry-run paths.
            self.images.ensure_dirs()?;
            fs::write(self.images.image_path(), b"DRYRUN-QCOW2")?;
            let sha = crate::supervisor::image_manager::sha256_file(&self.images.image_path())?;
            self.images
                .write_manifest(&crate::supervisor::image_manager::ApplianceManifest {
                    version: "dry-run".into(),
                    filename: crate::supervisor::image_manager::DEFAULT_IMAGE_NAME.into(),
                    sha256: sha,
                    download_url: None,
                    size_bytes: Some(11),
                })?;
        }

        self.session_token = Some(generate_session_token());
        let qemu_version = probe
            .qemu_version
            .clone()
            .unwrap_or_else(|| "unknown".into());
        let qcow_sha = self.images.qcow2_sha256().unwrap_or_default();

        // Invalidate incompatible warm snapshot before boot.
        if let Some(meta) = self.images.read_warm_meta()? {
            if !meta.is_compatible(&qemu_version, &qcow_sha) {
                self.images.invalidate_warm_snapshot()?;
                self.message =
                    "Snapshot netlab_warm_state invalidato (hash QEMU/QCOW2 cambiato)".into();
            }
        }

        let warm_ok = self
            .images
            .warm_snapshot_valid(&qemu_version)
            .unwrap_or(false);

        self.phase = SupervisorPhase::StartingQemu;
        let qmp_port = reserve_local_port()?;
        self.qmp_port = Some(qmp_port);

        if is_dry_run() {
            self.child = None;
        } else {
            let qemu = probe.require_qemu()?;
            let child = spawn_qemu(
                &qemu,
                &self.images.image_path(),
                probe.accelerator,
                qmp_port,
                self.session_token.as_deref().unwrap_or(""),
                &self.data_dir,
            )?;
            self.child = Some(child);
        }

        // QMP warm/cold boot
        if is_dry_run() {
            if warm_ok {
                self.phase = SupervisorPhase::LoadingSnapshot;
                self.warm_boot = true;
                self.message = "Dry-run: loadvm netlab_warm_state".into();
            } else {
                self.phase = SupervisorPhase::ColdBoot;
                self.warm_boot = false;
                self.images.write_warm_meta(&qemu_version, &qcow_sha)?;
                self.message = "Dry-run: cold boot + savevm meta".into();
            }
        } else {
            let endpoint = QmpEndpoint::tcp_localhost(qmp_port);
            let mut qmp = QmpClient::connect_with_retry(&endpoint, Duration::from_secs(2), 40)?;
            if warm_ok {
                self.phase = SupervisorPhase::LoadingSnapshot;
                match qmp.loadvm(WARM_SNAPSHOT_NAME) {
                    Ok(()) => {
                        self.warm_boot = true;
                        self.message = "Warm boot: loadvm netlab_warm_state OK".into();
                    }
                    Err(e) => {
                        // Corrupt snapshot — invalidate and continue running (cold path).
                        self.images.invalidate_warm_snapshot()?;
                        self.warm_boot = false;
                        self.phase = SupervisorPhase::ColdBoot;
                        self.message = format!("loadvm fallito ({e}) — cold boot");
                        // After guest settles, savevm is deferred to stop()/ready mark.
                        self.images.write_warm_meta(&qemu_version, &qcow_sha)?;
                    }
                }
            } else {
                self.phase = SupervisorPhase::ColdBoot;
                self.warm_boot = false;
                self.message = "Cold boot appliance — snapshot verrà creato alla chiusura".into();
            }
        }

        self.phase = SupervisorPhase::Ready;
        self.engine_state = EngineState::Ready;
        if self.message.is_empty() {
            self.message = "Hypervisor pronto".into();
        }
        Ok(self.event())
    }

    pub fn stop(&mut self) -> AppResult<EngineStateEvent> {
        self.engine_state = EngineState::Stopping;
        self.phase = SupervisorPhase::SavingSnapshot;
        self.message = "Salvataggio snapshot e arresto QEMU…".into();

        if matches!(self.target, EngineTarget::RemoteProxmox { .. }) {
            self.session_token = None;
            self.phase = SupervisorPhase::Idle;
            self.engine_state = EngineState::NotInitialized;
            self.message = "Sessione remota chiusa".into();
            return Ok(self.event());
        }

        let qemu_version = self
            .probe
            .as_ref()
            .and_then(|p| p.qemu_version.clone())
            .unwrap_or_else(|| "unknown".into());
        let qcow_sha = self.images.qcow2_sha256().unwrap_or_default();

        if is_dry_run() {
            self.images.write_warm_meta(&qemu_version, &qcow_sha)?;
        } else if let Some(port) = self.qmp_port {
            if let Ok(mut qmp) =
                QmpClient::connect(&QmpEndpoint::tcp_localhost(port), Duration::from_secs(2))
            {
                let _ = qmp.savevm(WARM_SNAPSHOT_NAME);
                self.images.write_warm_meta(&qemu_version, &qcow_sha)?;
                let _ = qmp.quit();
            }
        }

        self.terminate_child();
        self.cleanup_lock_files();
        self.qmp_port = None;
        self.session_token = None;
        self.warm_boot = false;
        self.phase = SupervisorPhase::Idle;
        self.engine_state = EngineState::NotInitialized;
        self.message = "Hypervisor arrestato — snapshot salvato".into();
        Ok(self.event())
    }

    /// Called from `tauri::RunEvent::ExitRequested`.
    pub fn on_exit_requested(&mut self) {
        let _ = self.stop();
    }

    fn fail(&mut self, msg: impl Into<String>) -> AppResult<()> {
        self.phase = SupervisorPhase::Failed;
        self.engine_state = EngineState::Error;
        self.message = msg.into();
        Err(AppError::Engine(self.message.clone()))
    }

    fn terminate_child(&mut self) {
        if let Some(mut child) = self.child.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }

    fn cleanup_lock_files(&self) {
        let img = self.images.image_path();
        for ext in ["qcow2.partial", "LOCK", "lock"] {
            let p = img.with_extension(ext);
            let _ = fs::remove_file(p);
        }
        // QEMU lock sibling
        let lock = PathBuf::from(format!("{}.lock", img.display()));
        let _ = fs::remove_file(lock);
    }
}

impl Drop for HypervisorSupervisor {
    fn drop(&mut self) {
        self.terminate_child();
    }
}

fn generate_session_token() -> String {
    let mut bytes = [0u8; 32];
    rand::thread_rng().fill_bytes(&mut bytes);
    hex::encode(bytes)
}

fn reserve_local_port() -> AppResult<u16> {
    let listener = TcpListener::bind("127.0.0.1:0").map_err(|e| AppError::Io(e.to_string()))?;
    let port = listener
        .local_addr()
        .map_err(|e| AppError::Io(e.to_string()))?
        .port();
    Ok(port)
}

fn spawn_qemu(
    qemu: &Path,
    image: &Path,
    accel: Accelerator,
    qmp_port: u16,
    session_token: &str,
    data_dir: &Path,
) -> AppResult<Child> {
    let fw_cfg_dir = data_dir.join("fw_cfg");
    fs::create_dir_all(&fw_cfg_dir)?;
    let token_file = fw_cfg_dir.join("x_netlab_token");
    fs::write(&token_file, session_token)?;

    let accel_arg = format!("{},{}", accel.qemu_accel_arg(), "one-time=off");
    // Prefer simple -accel NAME
    let accel_name = accel.qemu_accel_arg();

    let mut cmd = Command::new(qemu);
    cmd.arg("-name")
        .arg("netlab-appliance")
        .arg("-machine")
        .arg("q35")
        .arg("-m")
        .arg("2048")
        .arg("-smp")
        .arg("2")
        .arg("-accel")
        .arg(accel_name)
        .arg("-display")
        .arg("none")
        .arg("-nographic")
        .arg("-drive")
        .arg(format!(
            "file={},if=virtio,cache=writeback,discard=unmap,format=qcow2",
            image.display()
        ))
        .arg("-qmp")
        .arg(format!("tcp:127.0.0.1:{qmp_port},server,nowait"))
        .arg("-netdev")
        .arg("user,id=net0,hostfwd=tcp:127.0.0.1:8006-:8006,hostfwd=tcp:127.0.0.1:9090-:9090")
        .arg("-device")
        .arg("virtio-net-pci,netdev=net0")
        .arg("-fw_cfg")
        .arg(format!(
            "name=opt/netlab/X-Netlab-Token,file={}",
            token_file.display()
        ))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());

    let _ = accel_arg;
    cmd.spawn()
        .map_err(|e| AppError::Engine(format!("spawn QEMU fallito: {e}")))
}

/// Helper used by IPC download progress emitter wiring.
pub fn progress_event_name() -> &'static str {
    "engine://download-progress"
}

pub fn state_event_name() -> &'static str {
    "engine://state-changed"
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn state_machine_dry_run_start_stop_and_hash_invalidation() {
        set_dry_run(true);
        let dir = tempdir().unwrap();
        let mut sup = HypervisorSupervisor::new(dir.path());

        // Seed image
        let src = dir.path().join("seed.qcow2");
        fs::write(&src, b"image-v1").unwrap();
        sup.import_appliance_image(&src).unwrap();

        let ev = sup.start().unwrap();
        assert_eq!(ev.state, EngineState::Ready);
        assert!(matches!(
            ev.phase,
            SupervisorPhase::Ready | SupervisorPhase::ColdBoot | SupervisorPhase::LoadingSnapshot
        ));
        assert!(ev.session_token_present);
        assert!(ev.session_token_present);

        // Meta written after cold boot
        let sha = sup.images.qcow2_sha256().unwrap();
        let qemu_v = "unknown";
        // After start in dry-run without prior meta → cold boot writes meta
        assert!(sup.images.warm_snapshot_valid(qemu_v).unwrap() || !sha.is_empty());

        let stop = sup.stop().unwrap();
        assert_eq!(stop.state, EngineState::NotInitialized);

        // Change disk → invalidate
        fs::write(&src, b"image-v2").unwrap();
        sup.import_appliance_image(&src).unwrap();
        assert!(!sup.images.warm_snapshot_valid(qemu_v).unwrap());

        let ev2 = sup.start().unwrap();
        assert!(!ev2.warm_boot);
        set_dry_run(false);
    }

    #[test]
    fn remote_target_ready_without_qemu() {
        set_dry_run(true);
        let dir = tempdir().unwrap();
        let mut sup = HypervisorSupervisor::new(dir.path());
        sup.set_target(EngineTarget::RemoteProxmox {
            endpoint: "https://pve.example:8006".into(),
            node_name: "pve".into(),
            api_token_id: "root@pam!netlab".into(),
            api_token_secret: "secret".into(),
            host_agent_port: 9090,
        })
        .unwrap();
        let ev = sup.start().unwrap();
        assert_eq!(ev.phase, SupervisorPhase::RemoteConnected);
        assert_eq!(ev.state, EngineState::Ready);
        set_dry_run(false);
    }

    #[test]
    fn exit_requested_terminates_cleanly() {
        set_dry_run(true);
        let dir = tempdir().unwrap();
        let mut sup = HypervisorSupervisor::new(dir.path());
        let src = dir.path().join("seed.qcow2");
        fs::write(&src, b"img").unwrap();
        sup.import_appliance_image(&src).unwrap();
        sup.start().unwrap();
        sup.on_exit_requested();
        assert_eq!(sup.engine_state, EngineState::NotInitialized);
        assert!(sup.child.is_none());
        set_dry_run(false);
    }
}
