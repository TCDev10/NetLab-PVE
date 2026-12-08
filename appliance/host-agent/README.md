# netlab-host-agent

Agente root sull'appliance Proxmox: cablaggio dinamico LXC via Open vSwitch (`vmbr_netlab`) e degrado link con `tc netem`.

## Trasporto e auth

- UDS: `/run/netlab/host.sock` (default)
- TCP management: `NETLAB_HOST_BIND=127.0.0.1:7090`
- Header obbligatorio: `X-Netlab-Token` (file `/run/netlab/session.token`)

## Endpoint

| Metodo | Path | Auth | Descrizione |
|---|---|---|---|
| GET | `/health` | no | Healthcheck |
| POST | `/links/wired` | sì | Crea/aggiorna link (idempotente su `linkId`) |
| PATCH | `/links/wired/{linkId}/degradation` | sì | Aggiorna netem a caldo |
| DELETE | `/links/wired/{linkId}` | sì | Rimuove tc + porte OVS + libera VLAN |
| POST | `/cleanup` | sì | Pulisce tutte le risorse NetLab sul bridge |

## Risoluzione veth

Ordine: mappa `/run/netlab/veth-map/{vmid}/{iface}` → `ifalias=netlab:{vmid}:{iface}` → OVS `external_ids` → peer netns (`nsenter` + `iflink`).

## Build

```bash
cargo test -p netlab-host-agent
cargo build --release -p netlab-host-agent
# musl appliance:
cargo build --release -p netlab-host-agent --target x86_64-unknown-linux-musl
```
