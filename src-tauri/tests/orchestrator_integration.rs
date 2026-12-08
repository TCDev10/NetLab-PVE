//! Integration tests: concurrency ≤5, radio rollback, Wi-Fi 7 node + OVS link.

use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};

use netlab_pve_lib::models::{
    Interface, LinkDegradation, MediaType, Node, NodeType, Position, WirelessBand, WirelessParams,
    WirelessSecurity, WirelessStandard,
};
use netlab_pve_lib::orchestrator::host_agent_client::MockHostAgent;
use netlab_pve_lib::orchestrator::lab_orchestrator::{LabOrchestrator, MAX_PARALLEL_PROVISION};
use netlab_pve_lib::orchestrator::proxmox_client::MockProxmox;
use netlab_pve_lib::orchestrator::runtime::{
    ConnectNodesRequest, NodeRuntimeStatus, NodeStatusEvent,
};

fn make_host(i: usize) -> Node {
    Node {
        id: format!("host-{i}"),
        name: format!("Host {i}"),
        node_type: NodeType::Host,
        position: Position {
            x: i as f64 * 10.0,
            y: 0.0,
        },
        interfaces: vec![Interface::ethernet(format!("eth-{i}"), "eth0")],
        services: vec![],
        wireless: None,
        physical: None,
        attributes: None,
        iot: None,
        ftth: None,
        multiuser: None,
        wlc: None,
        ip_phone: None,
        cell_tower: None,
        central_office: None,
    }
}

fn make_wifi7_ap() -> Node {
    Node {
        id: "ap-wifi7".into(),
        name: "AP-WiFi7".into(),
        node_type: NodeType::AccessPoint,
        position: Position { x: 100.0, y: 50.0 },
        interfaces: vec![
            Interface::ethernet("eth0", "eth0"),
            Interface {
                id: "wlan0".into(),
                name: "wlan0".into(),
                mac: None,
                ipv4: None,
                ipv6: None,
                media: MediaType::Wireless,
                enabled: true,
                mtu: 1500,
            },
        ],
        services: vec![],
        wireless: Some(WirelessParams {
            ssid: "NetLab-7".into(),
            band: WirelessBand::Band6,
            channel: 37,
            width_mhz: 160,
            standard: WirelessStandard::Wifi7,
            mlo_enabled: true,
            mlo_links: vec![],
            tx_power_dbm: 20.0,
            security: WirelessSecurity::Wpa3Sae,
        }),
        physical: None,
        attributes: None,
        iot: None,
        ftth: None,
        multiuser: None,
        wlc: None,
        ip_phone: None,
        cell_tower: None,
        central_office: None,
    }
}

#[tokio::test]
async fn concurrency_never_exceeds_five() {
    let proxmox = Arc::new(MockProxmox::new());
    proxmox.clone_delay_ms.store(30, Ordering::SeqCst);
    let host = Arc::new(MockHostAgent::new());
    let orch = LabOrchestrator::new(proxmox.clone(), host);

    let nodes: Vec<Node> = (0..25).map(make_host).collect();
    let events = orch.provision_all(nodes).await.expect("provision");
    assert_eq!(events.len(), 25);
    assert!(events.iter().all(|e| e.status == NodeRuntimeStatus::Ready));

    let max = proxmox.max_concurrent.load(Ordering::SeqCst);
    assert!(
        max <= MAX_PARALLEL_PROVISION,
        "max concurrent clone/start was {max}, expected ≤ {}",
        MAX_PARALLEL_PROVISION
    );
    assert!(max >= 1);
}

#[tokio::test]
async fn rollback_when_hwsim_radio_fails() {
    let proxmox = Arc::new(MockProxmox::new());
    let host = Arc::new(MockHostAgent::new());
    *host.fail_radio_for.lock().unwrap() = Some("ap-wifi7".into());
    let orch = LabOrchestrator::new(proxmox.clone(), host.clone());

    let err = orch.add_node(make_wifi7_ap()).await.expect_err("must fail");
    assert!(err.to_string().contains("radio") || err.to_string().contains("hwsim"));

    let deleted = proxmox.deleted.lock().unwrap().clone();
    assert!(
        !deleted.is_empty(),
        "container must be deleted on radio failure"
    );
    assert!(
        proxmox.cloned.lock().unwrap().is_empty(),
        "rollback should remove cloned VMID from active set"
    );
    assert!(host.radios.lock().unwrap().is_empty());
}

#[tokio::test]
async fn wifi7_ap_plus_ovs_cable_full_cycle() {
    let proxmox = Arc::new(MockProxmox::new());
    let host = Arc::new(MockHostAgent::new());
    let events: Arc<Mutex<Vec<NodeStatusEvent>>> = Arc::new(Mutex::new(Vec::new()));
    let events_cb = events.clone();
    let orch =
        LabOrchestrator::new(proxmox.clone(), host.clone()).with_emitter(Arc::new(move |ev| {
            events_cb.lock().unwrap().push(ev);
        }));

    let ap = make_wifi7_ap();
    let laptop = Node {
        id: "laptop-1".into(),
        name: "Laptop".into(),
        node_type: NodeType::Host,
        position: Position { x: 120.0, y: 50.0 },
        interfaces: vec![
            Interface::ethernet("e0", "eth0"),
            Interface::wireless("w0", "wlan0"),
        ],
        services: vec![],
        wireless: Some(WirelessParams {
            ssid: "NetLab-7".into(),
            band: WirelessBand::Band6,
            channel: 37,
            width_mhz: 160,
            standard: WirelessStandard::Wifi7,
            mlo_enabled: false,
            mlo_links: vec![],
            tx_power_dbm: 15.0,
            security: WirelessSecurity::Wpa3Sae,
        }),
        physical: None,
        attributes: None,
        iot: None,
        ftth: None,
        multiuser: None,
        wlc: None,
        ip_phone: None,
        cell_tower: None,
        central_office: None,
    };

    let ap_ev = orch.add_node(ap).await.unwrap();
    assert_eq!(ap_ev.status, NodeRuntimeStatus::Ready);
    assert!(ap_ev.vmid.is_some());

    let lap_ev = orch.add_node(laptop).await.unwrap();
    assert_eq!(lap_ev.status, NodeRuntimeStatus::Ready);

    let radios = host.radios.lock().unwrap().clone();
    assert!(radios.contains(&"ap-wifi7".to_string()));
    assert!(radios.contains(&"laptop-1".to_string()));

    let link = orch
        .connect_nodes(ConnectNodesRequest {
            link_id: "cable-1".into(),
            source_node_id: "ap-wifi7".into(),
            source_iface: "eth0".into(),
            target_node_id: "laptop-1".into(),
            target_iface: "eth0".into(),
            degradation: Some(LinkDegradation {
                latency_ms: 5.0,
                jitter_ms: 1.0,
                packet_loss_percent: 0.0,
                bandwidth_mbps: Some(1000.0),
                corruption_percent: 0.0,
            }),
        })
        .await
        .unwrap();
    assert_eq!(link.id, "cable-1");
    assert!(host.links.lock().unwrap().contains(&"cable-1".to_string()));

    orch.update_link_degradation(
        "cable-1",
        LinkDegradation {
            latency_ms: 20.0,
            jitter_ms: 2.0,
            packet_loss_percent: 1.0,
            bandwidth_mbps: Some(100.0),
            corruption_percent: 0.0,
        },
    )
    .await
    .unwrap();

    let state = orch.fetch_guest_state("ap-wifi7").await.unwrap();
    assert!(state.get("vmid").is_some() || state.get("source").is_some());

    let ff = orch.fast_forward_time().await.unwrap();
    assert_eq!(ff.len(), 2);

    let emitted = events.lock().unwrap().clone();
    assert!(emitted
        .iter()
        .any(|e| e.status == NodeRuntimeStatus::Creating));
    assert!(emitted.iter().any(|e| e.status == NodeRuntimeStatus::Ready));
}
