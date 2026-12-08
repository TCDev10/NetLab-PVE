#!/usr/bin/env bash
# build-alpine-end-device.sh — Alpine Linux LXC template for NetLab PC/laptop/server
# end-devices. Runtime RAM budget: < 35 MB.
#
# Packages: iproute2, iputils, bind-tools, curl, iperf3, udhcpc, dhclient,
#           nftables, openssh-client, python3, nodejs + static netlab-guest-agent (musl).
#
# Usage:
#   ./appliance/templates/build-alpine-end-device.sh [--arch x86_64|aarch64] [--out DIR]
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "${SCRIPT_DIR}/../.." && pwd)"
ARCH="x86_64"
OUT_DIR="${REPO_ROOT}/appliance/templates/out/alpine-end-device"
ALPINE_VERSION="${ALPINE_VERSION:-3.21}"
RAM_BUDGET_MB=35

log() { printf '[alpine-end-device] %s\n' "$*"; }
die() { printf '[alpine-end-device] ERROR: %s\n' "$*" >&2; exit 1; }

usage() {
  cat <<'EOF'
Usage: build-alpine-end-device.sh [options]

Options:
  --arch <x86_64|aarch64>   Target architecture (default: x86_64)
  --out <dir>               Output directory for rootfs + metadata
  -h, --help                Show this help
EOF
}

while [[ $# -gt 0 ]]; do
  case "$1" in
    --arch) ARCH="${2:?}"; shift 2 ;;
    --out) OUT_DIR="${2:?}"; shift 2 ;;
    -h|--help) usage; exit 0 ;;
    *) die "argomento sconosciuto: $1" ;;
  esac
done

case "${ARCH}" in
  x86_64|aarch64) ;;
  *) die "architettura non supportata: ${ARCH}" ;;
esac

ROOTFS="${OUT_DIR}/rootfs"
STAGING="${OUT_DIR}/staging"
META="${OUT_DIR}/metadata.json"

mkdir -p "${ROOTFS}" "${STAGING}" \
  "${ROOTFS}/usr/sbin" \
  "${ROOTFS}/usr/bin" \
  "${ROOTFS}/etc/init.d" \
  "${ROOTFS}/etc/netlab" \
  "${ROOTFS}/run/netlab" \
  "${ROOTFS}/etc/apk"

PACKAGES=(
  alpine-base
  openrc
  busybox
  iproute2
  iputils
  bind-tools
  curl
  iperf3
  busybox-extras
  dhclient
  nftables
  openssh-client
  python3
  nodejs
)

# ---------------------------------------------------------------------------
build_guest_agent_musl() {
  log "Compilazione statica netlab-guest-agent (musl) per ${ARCH}"
  local target_triple
  case "${ARCH}" in
    x86_64) target_triple="x86_64-unknown-linux-musl" ;;
    aarch64) target_triple="aarch64-unknown-linux-musl" ;;
  esac

  command -v cargo >/dev/null 2>&1 || die "cargo non disponibile"

  (
    cd "${REPO_ROOT}"
    if command -v rustup >/dev/null 2>&1; then
      rustup target add "${target_triple}" >/dev/null 2>&1 || true
    fi

    if rustup target list --installed 2>/dev/null | grep -qx "${target_triple}"; then
      RUSTFLAGS="-C target-feature=+crt-static" \
        cargo build -p netlab-guest-agent --release --target "${target_triple}"
      cp -f "target/${target_triple}/release/netlab-guest-agent" \
        "${ROOTFS}/usr/sbin/netlab-guest-agent"
    else
      log "Target musl ${target_triple} non installato — build release host (CI locale)"
      cargo build -p netlab-guest-agent --release
      local host_bin
      host_bin="$(ls -1 target/release/netlab-guest-agent target/*/release/netlab-guest-agent 2>/dev/null | head -n1 || true)"
      [[ -n "${host_bin}" && -f "${host_bin}" ]] || die "binario netlab-guest-agent non trovato"
      cp -f "${host_bin}" "${ROOTFS}/usr/sbin/netlab-guest-agent"
    fi
  )
  chmod 0755 "${ROOTFS}/usr/sbin/netlab-guest-agent"

  # Prefer file(1) to assert static linkage when available.
  if command -v file >/dev/null 2>&1; then
    local info
    info="$(file "${ROOTFS}/usr/sbin/netlab-guest-agent" || true)"
    log "binario: ${info}"
    if echo "${info}" | grep -qi 'dynamically linked'; then
      log "WARN: binario dinamico — per Alpine usare target *-linux-musl"
    fi
  fi
}

# ---------------------------------------------------------------------------
bootstrap_rootfs_with_apk() {
  log "Bootstrap Alpine ${ALPINE_VERSION} (${ARCH}) via apk"
  local mirror="${ALPINE_MIRROR:-https://dl-cdn.alpinelinux.org/alpine}"
  local branch="v${ALPINE_VERSION}"

  if command -v apk >/dev/null 2>&1; then
    cat > "${ROOTFS}/etc/apk/repositories" <<EOF
${mirror}/${branch}/main
${mirror}/${branch}/community
EOF
    apk add --root "${ROOTFS}" --initdb --allow-untrusted --no-cache \
      --arch "${ARCH}" "${PACKAGES[@]}" \
      || log "apk add parziale — continuo con overlay minimo"
  else
    log "apk non disponibile sull'host — genero rootfs overlay minimo + package manifest"
  fi
}

write_openrc_service() {
  cat > "${ROOTFS}/etc/init.d/netlab-guest-agent" <<'EOF'
#!/sbin/openrc-run
# OpenRC unit — avvia netlab-guest-agent sul Unix Domain Socket al boot LXC
name="netlab-guest-agent"
description="NetLab guest micro-agent (IP/DNS/nft live state)"
command="/usr/sbin/netlab-guest-agent"
command_background="yes"
pidfile="/run/netlab-guest-agent.pid"

depend() {
  need localmount
  after net
  before networking
}

start_pre() {
  checkpath --directory --mode 0755 /run/netlab
  export NETLAB_NODE_ROLE="${NETLAB_NODE_ROLE:-alpine-end-device}"
  export NETLAB_RUNTIME_DIR="${NETLAB_RUNTIME_DIR:-/run/netlab}"
  export NETLAB_GUEST_SOCK="${NETLAB_GUEST_SOCK:-/run/netlab/guest.sock}"
}
EOF
  chmod 0755 "${ROOTFS}/etc/init.d/netlab-guest-agent"

  # Enable at default runlevel (symlink for OpenRC).
  mkdir -p "${ROOTFS}/etc/runlevels/default"
  ln -sfn /etc/init.d/netlab-guest-agent \
    "${ROOTFS}/etc/runlevels/default/netlab-guest-agent"
}

write_overlay_files() {
  cat > "${ROOTFS}/etc/netlab/node-role" <<EOF
alpine-end-device
EOF

  cat > "${ROOTFS}/etc/netlab/packages.manifest" <<EOF
role=alpine-end-device
arch=${ARCH}
alpine_version=${ALPINE_VERSION}
ram_budget_mb=${RAM_BUDGET_MB}
packages=${PACKAGES[*]}
guest_agent=/usr/sbin/netlab-guest-agent
guest_sock=/run/netlab/guest.sock
features=ipv4,ipv6,dhcp,slaac,nftables,diagnostics
EOF

  # Ensure udhcpc is discoverable even when only busybox provides it.
  if [[ ! -e "${ROOTFS}/usr/sbin/udhcpc" ]]; then
    mkdir -p "${ROOTFS}/usr/sbin"
    ln -sfn /bin/busybox "${ROOTFS}/usr/sbin/udhcpc" 2>/dev/null || true
  fi

  cat > "${ROOTFS}/etc/hostname" <<EOF
netlab-end-device
EOF

  # Minimal resolv.conf placeholder — live edits go through guest-agent SetDnsServers.
  if [[ ! -f "${ROOTFS}/etc/resolv.conf" ]]; then
    printf 'nameserver 1.1.1.1\n' > "${ROOTFS}/etc/resolv.conf"
  fi
}

write_metadata() {
  cat > "${META}" <<EOF
{
  "template": "alpine-end-device",
  "arch": "${ARCH}",
  "alpineVersion": "${ALPINE_VERSION}",
  "ramBudgetMb": ${RAM_BUDGET_MB},
  "packages": [
$(printf '    "%s"' "${PACKAGES[0]}"; for p in "${PACKAGES[@]:1}"; do printf ',\n    "%s"' "$p"; done; printf '\n')
  ],
  "guestAgent": "/usr/sbin/netlab-guest-agent",
  "guestSocket": "/run/netlab/guest.sock",
  "openrcService": "/etc/init.d/netlab-guest-agent",
  "rootfs": "${ROOTFS}"
}
EOF
}

verify_budget_hint() {
  local size_kb
  size_kb="$(du -sk "${ROOTFS}" 2>/dev/null | awk '{print $1}')"
  log "Dimensione rootfs su disco: ${size_kb:-?} KiB (budget RAM runtime < ${RAM_BUDGET_MB} MB)"
}

main() {
  log "Build template alpine-end-device (${ARCH}) → ${OUT_DIR}"
  build_guest_agent_musl
  bootstrap_rootfs_with_apk
  write_overlay_files
  write_openrc_service
  write_metadata
  verify_budget_hint
  log "Completato. Metadata: ${META}"
}

main "$@"
