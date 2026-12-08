# Appliance Proxmox VE

Script di build VM headless Proxmox VE, template LXC e agenti interni.

| Percorso | Contenuto |
|---|---|
| `guest-agent/` | `netlab-guest-agent` (UDS, `netlink_ip`, `firewall_nft`, `wifi_80211`) |
| `templates/build-alpine-end-device.sh` | LXC Alpine PC/laptop/server (&lt; 35 MB RAM) |
| `templates/build-openwrt-wifi7-ap.sh` | Rootfs OpenWrt AP/Home Router (~15 MB RAM) |
| `agents/` | Host Agent (Prompt 2+) |
| `scripts/` | Build appliance QEMU/Proxmox |

```bash
cargo test -p netlab-guest-agent
cargo build --release -p netlab-guest-agent
bash -n appliance/templates/build-alpine-end-device.sh
./appliance/templates/build-alpine-end-device.sh --arch x86_64
```
