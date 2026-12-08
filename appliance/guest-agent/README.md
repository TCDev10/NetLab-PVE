# netlab-guest-agent

Micro-agente statico (`musl`) eseguito dentro i container LXC Alpine / OpenWrt.

## Trasporto

- **Produzione:** HTTP/JSON su Unix Domain Socket `/run/netlab/guest.sock`
- **Debug host:** `NETLAB_GUEST_TCP_BIND=127.0.0.1:7080`

## Endpoint

| Metodo | Path | Descrizione |
|---|---|---|
| GET | `/health` | Healthcheck |
| GET | `/state` | Stato **live** (`ip -j`, DNS, nft, FRR) + telemetria `radios[]` da `iw link` |
| GET | `/tables` | ARP, MAC, routing, NAT, OSPF neighbors, BGP summary |
| POST | `/actions` | GuestAction (IP/FRR/VLAN/Wi-Fi) → `GuestActionResult` |
| POST | `/wireless/ap` | ConfigureAccessPoint (hostapd EHT/MLO) |
| GET | `/wireless/scan/{iface}` | Scan SSID JSON |
| POST | `/wireless/connect` | wpa_supplicant SAE/MLO |
| POST | `/wireless/disconnect/{iface}` | Disconnect STA |

## Azioni IP / firewall

`SetInterfaceState`, `ConfigureIpv4Static`, `ConfigureIpv4Dhcp`, `ConfigureIpv6Static`, `ConfigureIpv6Slaac`, `AddStaticRoute`, `DeleteStaticRoute`, `SetDnsServers`, `ApplyHostFirewallRules`, `RunDiagnosticCommand` (`ping` / `traceroute` / `nslookup`).

Ogni risultato include `equivalentCliCommands` con gli argv eseguiti (niente `sh -c` non sanificato).

## Build musl

```bash
rustup target add x86_64-unknown-linux-musl
cargo build --release -p netlab-guest-agent --target x86_64-unknown-linux-musl
cargo test -p netlab-guest-agent
```
