#!/usr/bin/env bash
# build-frr-router-switch.sh — Alpine LXC template for NetLab L2/L3 router & switch
# nodes with full FRRouting suite + VLAN-aware bridging + nftables NAT.
#
# Daemons: zebra, bgpd, ospfd, ospf6d, isisd, ripd, bfdd, ldpd
# Sysctl: net.ipv4.ip_forward=1, net.ipv6.conf.all.forwarding=1
#
# Usage:
#   ./appliance/templates/build-frr-router-switch.sh [--arch x86_64|aarch64] [--out DIR]
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "${SCRIPT_DIR}/../.." && pwd)"
ARCH="x86_64"
OUT_DIR="${REPO_ROOT}/appliance/templates/out/frr-router-switch"
ALPINE_VERSION="${ALPINE_VERSION:-3.21}"

log() { printf '[frr-router-switch] %s\n' "$*"; }
die() { printf '[frr-router-switch] ERROR: %s\n' "$*" >&2; exit 1; }

usage() {
  cat <<'EOF'
Usage: build-frr-router-switch.sh [options]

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
META="${OUT_DIR}/metadata.json"

mkdir -p "${ROOTFS}" \
  "${ROOTFS}/usr/sbin" \
  "${ROOTFS}/etc/init.d" \
  "${ROOTFS}/etc/netlab" \
  "${ROOTFS}/etc/frr" \
  "${ROOTFS}/etc/sysctl.d" \
  "${ROOTFS}/run/netlab" \
  "${ROOTFS}/etc/apk" \
  "${ROOTFS}/etc/runlevels/default"

PACKAGES=(
  alpine-base
  openrc
  busybox
  iproute2
  bridge
  vlan
  iputils
  bind-tools
  curl
  nftables
  iptables
  frr
  frr-pythontools
  frr-rpki
  lldpd
  ethtool
  strongswan
  strongswan-swanctl
  suricata
  net-snmp
  net-snmp-tools
  softflowd
  tftp-hpa
)

# ---------------------------------------------------------------------------
build_guest_agent_musl() {
  log "Compilazione netlab-guest-agent (musl) per ${ARCH}"
  local helper="${REPO_ROOT}/appliance/scripts/build-musl-agent.sh"
  [[ -f "${helper}" ]] || die "helper musl assente: ${helper}"
  chmod +x "${helper}" 2>/dev/null || true
  bash "${helper}" "netlab-guest-agent" "netlab-guest-agent" "${ARCH}" \
    "${ROOTFS}/usr/sbin/netlab-guest-agent"
}

bootstrap_apk() {
  log "Bootstrap Alpine ${ALPINE_VERSION} + FRR (${ARCH})"
  local mirror="${ALPINE_MIRROR:-https://dl-cdn.alpinelinux.org/alpine}"
  local branch="v${ALPINE_VERSION}"
  if command -v apk >/dev/null 2>&1; then
    cat > "${ROOTFS}/etc/apk/repositories" <<EOF
${mirror}/${branch}/main
${mirror}/${branch}/community
EOF
    apk add --root "${ROOTFS}" --initdb --allow-untrusted --no-cache \
      --arch "${ARCH}" "${PACKAGES[@]}" \
      || log "apk add parziale — continuo con overlay"
  else
    log "apk non disponibile — overlay minimo + manifest pacchetti"
  fi
}

write_sysctl_forwarding() {
  cat > "${ROOTFS}/etc/sysctl.d/99-netlab-forwarding.conf" <<'EOF'
# NetLab router/switch — IP forwarding always on
net.ipv4.ip_forward=1
net.ipv6.conf.all.forwarding=1
net.ipv4.conf.all.rp_filter=0
net.ipv4.conf.default.rp_filter=0
EOF
}

write_frr_daemons() {
  cat > "${ROOTFS}/etc/frr/daemons" <<'EOF'
# FRR daemon enablement for NetLab frr-router-switch
zebra=yes
bgpd=yes
ospfd=yes
ospf6d=yes
ripd=yes
ripngd=no
isisd=yes
bfdd=yes
ldpd=yes
pimd=no
pbrd=no
staticd=yes
fabricd=no
vrrpd=no
pathd=no

vtysh_enable=yes
zebra_options="  -A 127.0.0.1 -s 90000000"
bgpd_options="   -A 127.0.0.1"
ospfd_options="  -A 127.0.0.1"
ospf6d_options=" -A ::1"
ripd_options="   -A 127.0.0.1"
isisd_options="  -A 127.0.0.1"
bfdd_options="   -A 127.0.0.1"
ldpd_options="   -A 127.0.0.1"
staticd_options="-A 127.0.0.1"
EOF

  cat > "${ROOTFS}/etc/frr/frr.conf" <<'EOF'
! NetLab initial FRR running-config
frr version 10
frr defaults traditional
hostname netlab-frr
log syslog informational
service integrated-vtysh-config
!
line vty
!
EOF
  chmod 640 "${ROOTFS}/etc/frr/frr.conf" || true

  cat > "${ROOTFS}/etc/frr/vtysh.conf" <<'EOF'
service integrated-vtysh-config
EOF
}

write_openrc() {
  cat > "${ROOTFS}/etc/init.d/netlab-guest-agent" <<'EOF'
#!/sbin/openrc-run
name="netlab-guest-agent"
description="NetLab guest agent (FRR/VLAN/NAT)"
command="/usr/sbin/netlab-guest-agent"
command_background="yes"
pidfile="/run/netlab-guest-agent.pid"

depend() {
  need localmount
  after frr
  use net
}

start_pre() {
  checkpath --directory --mode 0755 /run/netlab
  export NETLAB_NODE_ROLE="${NETLAB_NODE_ROLE:-frr-router-switch}"
  export NETLAB_RUNTIME_DIR="${NETLAB_RUNTIME_DIR:-/run/netlab}"
  export NETLAB_GUEST_SOCK="${NETLAB_GUEST_SOCK:-/run/netlab/guest.sock}"
  sysctl -p /etc/sysctl.d/99-netlab-forwarding.conf >/dev/null 2>&1 || true
}
EOF
  chmod 0755 "${ROOTFS}/etc/init.d/netlab-guest-agent"
  ln -sfn /etc/init.d/netlab-guest-agent \
    "${ROOTFS}/etc/runlevels/default/netlab-guest-agent"

  # Prefer distro FRR OpenRC unit if present after apk; otherwise stub.
  if [[ ! -f "${ROOTFS}/etc/init.d/frr" ]]; then
    cat > "${ROOTFS}/etc/init.d/frr" <<'EOF'
#!/sbin/openrc-run
name="frr"
description="FRRouting suite"
command="/usr/lib/frr/frrinit.sh"
command_args="start"
command_background="no"

depend() {
  need net
  after firewall
}

start() {
  ebegin "Starting FRR"
  /usr/lib/frr/frrinit.sh start
  eend $?
}

stop() {
  ebegin "Stopping FRR"
  /usr/lib/frr/frrinit.sh stop
  eend $?
}
EOF
    chmod 0755 "${ROOTFS}/etc/init.d/frr"
  fi
  ln -sfn /etc/init.d/frr "${ROOTFS}/etc/runlevels/default/frr"

  # LLDP/CDP neighbor discovery (lldpd with CDP enabled).
  if [[ ! -f "${ROOTFS}/etc/init.d/lldpd" ]]; then
    cat > "${ROOTFS}/etc/init.d/lldpd" <<'EOF'
#!/sbin/openrc-run
name="lldpd"
description="LLDP/CDP neighbor discovery daemon"
command="/usr/sbin/lldpd"
command_args="-c"
command_background="yes"
pidfile="/run/lldpd.pid"
EOF
    chmod 0755 "${ROOTFS}/etc/init.d/lldpd"
  else
    # Ensure CDP flag when distro unit exists.
    mkdir -p "${ROOTFS}/etc/conf.d"
    echo 'command_args="-c"' > "${ROOTFS}/etc/conf.d/lldpd"
  fi
  ln -sfn /etc/init.d/lldpd "${ROOTFS}/etc/runlevels/default/lldpd"
}

write_manifest() {
  cat > "${ROOTFS}/etc/netlab/node-role" <<EOF
frr-router-switch
EOF

  cat > "${ROOTFS}/etc/netlab/packages.manifest" <<EOF
role=frr-router-switch
arch=${ARCH}
alpine_version=${ALPINE_VERSION}
packages=${PACKAGES[*]}
frr_daemons=zebra,bgpd,ospfd,ospf6d,isisd,ripd,bfdd,ldpd,staticd
features=vlan,trunk,svi,stp,rstp,etherchannel,port_security,lldp,cdp,perimeter_fw,ipsec_ikev2,suricata,nat,rip,ospf,ospf6,bgp,bfd,vxlan,evpn,ldp
guest_agent=/usr/sbin/netlab-guest-agent
guest_sock=/run/netlab/guest.sock
ip_forward=1
EOF

  cat > "${META}" <<EOF
{
  "template": "frr-router-switch",
  "arch": "${ARCH}",
  "alpineVersion": "${ALPINE_VERSION}",
  "frrDaemons": ["zebra","bgpd","ospfd","ospf6d","isisd","ripd","bfdd","ldpd","staticd"],
  "features": ["vlan","trunk","svi","stp","rstp","etherchannel","port_security","lldp","cdp","perimeter_fw","ipsec_ikev2","suricata","nat_pat","ripv2","ospf","ospf6","bgp","bfd","vxlan_evpn","ldp"],
  "guestAgent": "/usr/sbin/netlab-guest-agent",
  "guestSocket": "/run/netlab/guest.sock",
  "sysctl": {
    "net.ipv4.ip_forward": 1,
    "net.ipv6.conf.all.forwarding": 1
  },
  "rootfs": "${ROOTFS}"
}
EOF
}

main() {
  log "Build template frr-router-switch (${ARCH}) → ${OUT_DIR}"
  build_guest_agent_musl
  bootstrap_apk
  write_sysctl_forwarding
  write_frr_daemons
  write_openrc
  write_manifest
  log "Completato. Metadata: ${META}"
}

main "$@"
