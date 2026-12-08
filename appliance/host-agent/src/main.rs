use std::env;
use std::net::SocketAddr;
use std::path::PathBuf;

use netlab_host_agent::api::{app_state, router};
use netlab_host_agent::auth::{AuthState, DEFAULT_TOKEN_PATH};
use netlab_host_agent::lxc_reboot_watcher::spawn_reboot_watcher;
use netlab_host_agent::state::new_shared_state;
use tracing_subscriber::EnvFilter;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::from_default_env().add_directive("info".parse()?))
        .init();

    let token_path =
        env::var("NETLAB_SESSION_TOKEN_PATH").unwrap_or_else(|_| DEFAULT_TOKEN_PATH.into());
    let auth = AuthState::new(PathBuf::from(&token_path));

    let resources = new_shared_state();
    let _watcher = spawn_reboot_watcher(resources.clone());
    tracing::info!("lxc_reboot_watcher attivo (poll 500 ms)");

    let state = app_state(resources, auth);
    let app = router(state);

    if let Ok(bind) = env::var("NETLAB_HOST_BIND") {
        let addr: SocketAddr = bind.parse()?;
        tracing::info!("netlab-host-agent TCP su {addr} (token={token_path})");
        let listener = tokio::net::TcpListener::bind(addr).await?;
        axum::serve(listener, app).await?;
        return Ok(());
    }

    #[cfg(unix)]
    {
        let uds_path =
            env::var("NETLAB_HOST_SOCK").unwrap_or_else(|_| "/run/netlab/host.sock".into());
        let path = PathBuf::from(&uds_path);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        if path.exists() {
            std::fs::remove_file(&path)?;
        }
        tracing::info!(
            "netlab-host-agent UDS su unix://{} (token={token_path})",
            path.display()
        );
        let uds = tokio::net::UnixListener::bind(&path)?;
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o660));
        }
        axum::serve(uds, app).await?;
        return Ok(());
    }

    #[cfg(not(unix))]
    {
        let fallback = "127.0.0.1:7090";
        tracing::warn!("UDS non disponibile — fallback TCP {fallback}");
        let addr: SocketAddr = fallback.parse()?;
        let listener = tokio::net::TcpListener::bind(addr).await?;
        axum::serve(listener, app).await?;
        Ok(())
    }
}
