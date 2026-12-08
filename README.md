# NetLab PVE v1.1

Applicazione desktop nativa (**Windows · macOS · Linux**) che replica l’esperienza di Cisco Packet Tracer orchestrando in background una appliance **Proxmox VE** headless con LXC, Open vSwitch, radio Wi‑Fi 6E/7 (`mac80211_hwsim`), Activity Wizard / grading automatico, YAML dichiarativo (IaC) e tunnel **Multiuser Peer** (WireGuard + VXLAN).

## Requisiti di sistema

| Componente | Requisito |
|---|---|
| Rust | stable (edition 2021) + Cargo |
| Node.js | 20+ / npm |
| OS | Windows 10/11 (WebView2 + MSVC Build Tools), Linux (webkit2gtk / librsvg / patchelf), macOS 11+ (Xcode CLT) |
| Virtualizzazione | WHPX / KVM / HVF consigliati; fallback TCG |
| Disco | ~2 GB liberi per l’immagine appliance QCOW2 (scaricata/importata a runtime, **non** nel bundle) |

## Layout monorepo

| Percorso | Contenuto |
|---|---|
| `src-tauri/` | Core Rust + Tauri v2 (orchestratore, grading, simulation, supervisor) |
| `src/` | UI React + TypeScript (canvas, device panels, Activity, Multiuser) |
| `appliance/` | Build immagine Proxmox, host-agent, guest-agent, template LXC |
| `shared/` | Contratti / schemi condivisi |
| `scripts/verify-e2e.sh` | Gate di rilascio (fmt, clippy, test, lint, build, tauri) |

## Build appliance Proxmox

```bash
cd appliance
# Script principali (eseguire su host Linux con KVM / Proxmox tooling)
bash build-base-image.sh
bash templates/build-frr-router-switch.sh
bash templates/build-alpine-end-device.sh
bash templates/build-openwrt-wifi7-ap.sh
```

Gli artefatti `.qcow2` / `.tar.zst` restano **fuori** da `src-tauri/resources/`. Al primo avvio dell’app:

1. **Download** dell’immagine con verifica SHA‑256, oppure
2. **Importa immagine locale** (`import_appliance_image`).

## Compilazione app desktop

```bash
npm install
# Verifica completa (consigliata prima di un release)
bash scripts/verify-e2e.sh

# Sviluppo
npm run tauri dev

# Installer nativi (deb / AppImage / MSI / NSIS / DMG)
npm run tauri build
```

Target bundle configurati in `src-tauri/tauri.conf.json`. Le capability Tauri v2 (`capabilities/default.json`) espongono solo dialog + opener + core (principio del minimo privilegio).

## Guida rapida d’uso

1. **Avvia Motore Proxmox** dalla toolbar (embedded o remote).
2. Trascina dispositivi dal catalogo sul canvas logico; collega cavi / Wi‑Fi.
3. Configura nodi da **Config**, **Desktop**, **Services** o **Terminale CLI**.
4. **Simulation Mode** — PDU, Event List, Inspect Tool.
5. **Physical Workspace** — rack 19″, floorplan Wi‑Fi, moduli chassis.
6. **IoT / FTTH / EVPN** — pannelli dedicati e wizard VXLAN/EVPN.
7. **Activity Wizard** — crea `.nlpka`, blocca schede GUI, valuta 0–100 %.
8. **Esporta / Importa YAML IaC** — laboratorio dichiarativo versionabile su Git.
9. **Multiuser Peer** — stringa invito WireGuard per collegare due istanze desktop.

## Formati file

| Estensione | Uso |
|---|---|
| `.netlab.json` / `.netlab.yaml` | Topologia progetto (serde nativo) |
| `.netlab.yaml` (IaC) | Schema dichiarativo Containerlab-style (`export/import YAML IaC`) |
| `.nlpka.json` / `.nlpka.yaml` | Pacchetto attività valutata |

## Verifica qualità / rilascio

```bash
bash scripts/verify-e2e.sh
```

Lo script esegue:

1. Audit assenza `TODO` / `FIXME` / `todo!` / `unimplemented!`
2. Controllo che `src-tauri/resources/` non contenga `.qcow2` / `.tar.zst`
3. `cargo fmt --check` + `cargo clippy --workspace -- -D warnings`
4. `cargo test --workspace`
5. `npm run lint` (`tsc --noEmit`) + `npm run build`
6. `bash -n` su tutti gli script `appliance/**/*.sh`
7. `npx tauri build --no-bundle` (compile desktop senza installer pesante)

## Licenza

MIT — autori TCDev.
