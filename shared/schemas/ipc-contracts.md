# Contratti IPC e protocolli JSON — NetLab PVE

## Tauri IPC (Prompt 1)

| Comando | Argomenti | Ritorno | Note |
|---|---|---|---|
| `get_engine_status` | — | `EngineStatus` | Stato onesto: `not_initialized` finché QEMU non è avviato |
| `create_empty_topology` | `name?: string \| null` | `Topology` | Crea progetto in memoria |
| `save_topology_file` | `path: string`, `topology?: Topology \| null` | `Topology` | Scrittura atomica JSON/YAML |
| `load_topology_file` | `path: string` | `Topology` | Errore strutturato se file corrotto |

Errori serializzati come `{ "code": string, "message": string }`.

## Host Agent (Prompt 2+)

Endpoint previsto (Unix socket / named pipe JSON-RPC):

- `host.ping`
- `host.hypervisor.status`
- `host.vm.start` / `host.vm.stop` *(non implementato in Prompt 1)*

## Guest Agent (Prompt 3+)

Messaggi previsti verso micro-agenti LXC:

- `guest.interface.list`
- `guest.service.apply`
- `guest.wireless.configure`

### Guest Agent HTTP API (Unix Domain Socket `/run/netlab/guest.sock`)

| Metodo | Path | Descrizione |
|---|---|---|
| GET | `/state` | Stato **live** da `ip -j addr/route`, `/etc/resolv.conf`, `nft list ruleset` |
| POST | `/actions` | `GuestAction` → `GuestActionResult` + `equivalentCliCommands` |
| POST | `/wireless/ap` | `ConfigureAccessPoint` → hostapd.conf + UCI |
| GET | `/wireless/scan/{iface}` | `iw scan` → JSON SSID/BSSID/freq/RSSI |
| POST | `/wireless/connect` | `wpa_supplicant` SAE/MLO |
| POST | `/wireless/disconnect/{iface}` | Disassociazione STA |

Azioni IP/firewall: `set_interface_state`, `configure_ipv4_static`, `configure_ipv4_dhcp`, `configure_ipv6_static`, `configure_ipv6_slaac`, `add_static_route`, `delete_static_route`, `set_dns_servers`, `apply_host_firewall_rules`, `run_diagnostic_command`.

Su banda 6 GHz sono ammessi solo `wpa3_sae`, `wpa3_enterprise`, `owe`.  
Se l'interfaccia radio manca: `RadioPending` (HTTP 503), senza crash del demone.

Schema topologia: `topology.schema.json`.  
Schema stato motore: `engine-status.schema.json`.
