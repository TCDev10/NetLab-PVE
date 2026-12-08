use std::env;
use std::path::PathBuf;
#[cfg(unix)]
use std::path::Path;
use std::sync::Arc;

use netlab_guest_agent::api::router;
use netlab_guest_agent::state::AppState;
use tracing_subscriber::EnvFilter;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::from_default_env().add_directive("info".parse()?))
        .init();

    let node_id = env::var("NETLAB_NODE_ID").unwrap_or_else(|_| "guest".into());
    let role = env::var("NETLAB_NODE_ROLE").unwrap_or_else(|_| "alpine-end-device".into());
    let runtime_dir = env::var("NETLAB_RUNTIME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("/run/netlab"));
    let socket_path = env::var("NETLAB_GUEST_SOCK")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("/run/netlab/guest.sock"));

    std::fs::create_dir_all(&runtime_dir)?;

    let state = Arc::new(AppState::new(
        node_id,
        role,
        runtime_dir,
        socket_path.clone(),
    ));
    let app = router(state);

    // Explicit TCP debug bind (any OS).
    if let Ok(tcp_bind) = env::var("NETLAB_GUEST_TCP_BIND") {
        return serve_tcp(app, &tcp_bind).await;
    }

    #[cfg(unix)]
    {
        prepare_socket_path(&socket_path)?;
        tracing::info!(
            "netlab-guest-agent in ascolto su unix://{}",
            socket_path.display()
        );
        let uds = tokio::net::UnixListener::bind(&socket_path)?;
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&socket_path, std::fs::Permissions::from_mode(0o660));
        }
        axum::serve(uds, app).await?;
        return Ok(());
    }

    #[cfg(not(unix))]
    {
        // Host Windows/macOS CI: TCP localhost fallback. Alpine/OpenWrt musl
        // builds use the unix cfg path and bind /run/netlab/guest.sock.
        let fallback = "127.0.0.1:7080";
        tracing::warn!(
            "UDS non disponibile su questa piattaforma — fallback TCP {fallback}"
        );
        return serve_tcp(app, fallback).await;
    }
}

async fn serve_tcp(
    app: axum::Router,
    bind: &str,
) -> Result<(), Box<dyn std::error::Error>> {
    let addr: std::net::SocketAddr = bind.parse()?;
    tracing::info!("netlab-guest-agent in ascolto su tcp://{addr}");
    let listener = tokio::net::TcpListener::bind(addr).await?;
    axum::serve(listener, app).await?;
    Ok(())
}

#[cfg(unix)]
fn prepare_socket_path(path: &Path) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    if path.exists() {
        std::fs::remove_file(path)?;
    }
    Ok(())
}
