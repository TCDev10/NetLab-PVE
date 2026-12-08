# NetLab PVE

Applicazione desktop nativa (Windows, macOS, Linux) che replica Cisco Packet Tracer orchestrando in background una VM Proxmox VE headless con LXC, Open vSwitch e radio Wi-Fi 6E/7 (`mac80211_hwsim`).

## Prompt 1 — Stato attuale

- Monorepo Tauri v2 + React + TypeScript
- Modello dati canonico (`Topology`, nodi, link, Wi-Fi 7 MLO, grading, …)
- Persistenza atomica `.netlab.json` / `.netlab.yaml`
- Finestra desktop con barra di stato hypervisor (`EngineState::NotInitialized`)

## Sviluppo

```bash
npm install
cd src-tauri && cargo test && cargo check
cd ..
npm run build
npm run tauri dev
```

## Layout

| Percorso | Contenuto |
|---|---|
| `src-tauri/` | Core Rust + Tauri v2 |
| `src/` | UI React + TypeScript |
| `shared/schemas/` | Contratti JSON condivisi |
| `appliance/` | Build VM Proxmox e agenti (Prompt 2+) |

## Dipendenze di sistema (Tauri)

- Rust stable + Cargo
- Node.js 20+ / npm
- **Windows:** WebView2, Visual Studio Build Tools (MSVC + Windows SDK)
- **Linux:** `webkit2gtk`, `libayatana-appindicator`, `librsvg`, `patchelf`
- **macOS:** Xcode Command Line Tools
