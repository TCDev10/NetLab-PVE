#!/usr/bin/env bash
# build-base-image.sh — compile musl host-agent + guest-agent and refresh LXC templates.
#
# Usage:
#   ./appliance/build-base-image.sh [--arch x86_64|aarch64] [--skip-templates]
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "${SCRIPT_DIR}/.." && pwd)"
ARCH="x86_64"
SKIP_TEMPLATES=0
MUSL_HELPER="${SCRIPT_DIR}/scripts/build-musl-agent.sh"

log() { printf '[build-base-image] %s\n' "$*"; }
die() { printf '[build-base-image] ERROR: %s\n' "$*" >&2; exit 1; }

usage() {
  cat <<'EOF'
Usage: build-base-image.sh [options]

Options:
  --arch <x86_64|aarch64>   Target architecture (default: x86_64)
  --skip-templates          Only build agent binaries, skip LXC template scripts
  -h, --help                Show this help

Musl toolchain (reproducible, preferred order):
  cargo-zigbuild | cross | rustup target + musl-tools
EOF
}

while [[ $# -gt 0 ]]; do
  case "$1" in
    --arch) ARCH="${2:?}"; shift 2 ;;
    --skip-templates) SKIP_TEMPLATES=1; shift ;;
    -h|--help) usage; exit 0 ;;
    *) die "argomento sconosciuto: $1" ;;
  esac
done

case "${ARCH}" in
  x86_64|aarch64) ;;
  *) die "architettura non supportata: ${ARCH}" ;;
esac

OUT_BIN="${REPO_ROOT}/appliance/out/bin/${ARCH}"
mkdir -p "${OUT_BIN}"
[[ -x "${MUSL_HELPER}" ]] || chmod +x "${MUSL_HELPER}" || true

main() {
  command -v cargo >/dev/null 2>&1 || die "cargo non disponibile"

  bash "${MUSL_HELPER}" "netlab-guest-agent" "netlab-guest-agent" "${ARCH}" \
    "${OUT_BIN}/netlab-guest-agent"
  bash "${MUSL_HELPER}" "netlab-host-agent" "netlab-host-agent" "${ARCH}" \
    "${OUT_BIN}/netlab-host-agent"

  # Install host-agent into appliance overlay for systemd unit packaging.
  HOST_OVERLAY="${REPO_ROOT}/appliance/out/host-overlay/${ARCH}"
  mkdir -p "${HOST_OVERLAY}/usr/sbin" "${HOST_OVERLAY}/etc/systemd/system"
  cp -f "${OUT_BIN}/netlab-host-agent" "${HOST_OVERLAY}/usr/sbin/netlab-host-agent"
  cat > "${HOST_OVERLAY}/etc/systemd/system/netlab-host-agent.service" <<'EOF'
[Unit]
Description=NetLab Host Agent (OVS / hwsim / Multiuser)
After=network-online.target openvswitch-switch.service
Wants=network-online.target

[Service]
Type=simple
Environment=NETLAB_HOST_TOKEN_FILE=/etc/netlab/host-agent.token
ExecStart=/usr/sbin/netlab-host-agent
Restart=on-failure
RestartSec=2

[Install]
WantedBy=multi-user.target
EOF

  if [[ "${SKIP_TEMPLATES}" -eq 1 ]]; then
    log "Skip template rebuild (--skip-templates)"
    log "Binari in ${OUT_BIN}"
    return 0
  fi

  log "Aggiorno template Alpine end-device (guest-agent musl)"
  bash "${SCRIPT_DIR}/templates/build-alpine-end-device.sh" --arch "${ARCH}"

  if [[ -f "${SCRIPT_DIR}/templates/build-frr-router-switch.sh" ]]; then
    log "Aggiorno template FRR router/switch"
    bash "${SCRIPT_DIR}/templates/build-frr-router-switch.sh" --arch "${ARCH}" || \
      log "WARN: build-frr-router-switch.sh non completato"
  fi

  if [[ -f "${SCRIPT_DIR}/templates/build-openwrt-wifi7-ap.sh" ]]; then
    log "Aggiorno template OpenWrt Wi-Fi 7 AP"
    bash "${SCRIPT_DIR}/templates/build-openwrt-wifi7-ap.sh" --arch "${ARCH}" || \
      log "WARN: build-openwrt-wifi7-ap.sh non completato"
  fi

  log "Completato. Binari musl in ${OUT_BIN}; host overlay in ${HOST_OVERLAY}"
}

main "$@"
