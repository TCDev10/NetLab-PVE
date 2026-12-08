#!/usr/bin/env bash
# build-musl-agent.sh — reproducible static musl build for NetLab agents.
#
# Preference order:
#   1. cargo + zigbuild  (cargo-zigbuild)
#   2. cross             (https://github.com/cross-rs/cross)
#   3. rustup target + musl-tools / RUSTFLAGS=+crt-static
#   4. host --release fallback (CI without musl toolchain; WARN)
#
# Usage:
#   build-musl-agent.sh <crate> <bin_name> <arch> <dest_path>
#   ARCH=aarch64 build-musl-agent.sh netlab-host-agent netlab-host-agent aarch64 /out/bin
set -euo pipefail

CRATE="${1:?crate}"
BIN_NAME="${2:?bin_name}"
ARCH="${3:?arch}"
DEST="${4:?dest path (file)}"

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"

case "${ARCH}" in
  x86_64) TARGET_TRIPLE="x86_64-unknown-linux-musl" ;;
  aarch64) TARGET_TRIPLE="aarch64-unknown-linux-musl" ;;
  *)
    echo "[build-musl-agent] ERROR: arch non supportata: ${ARCH}" >&2
    exit 1
    ;;
esac

log() { printf '[build-musl-agent] %s\n' "$*"; }
die() { printf '[build-musl-agent] ERROR: %s\n' "$*" >&2; exit 1; }

command -v cargo >/dev/null 2>&1 || die "cargo non disponibile"
mkdir -p "$(dirname "${DEST}")"

cd "${REPO_ROOT}"

BUILT=""
if command -v cargo-zigbuild >/dev/null 2>&1 || cargo zigbuild --help >/dev/null 2>&1; then
  log "Usando cargo zigbuild → ${TARGET_TRIPLE}"
  if command -v rustup >/dev/null 2>&1; then
    rustup target add "${TARGET_TRIPLE}" >/dev/null 2>&1 || true
  fi
  cargo zigbuild -p "${CRATE}" --release --target "${TARGET_TRIPLE}"
  BUILT="target/${TARGET_TRIPLE}/release/${BIN_NAME}"
elif command -v cross >/dev/null 2>&1; then
  log "Usando cross → ${TARGET_TRIPLE}"
  cross build -p "${CRATE}" --release --target "${TARGET_TRIPLE}"
  BUILT="target/${TARGET_TRIPLE}/release/${BIN_NAME}"
else
  if command -v rustup >/dev/null 2>&1; then
    rustup target add "${TARGET_TRIPLE}" >/dev/null 2>&1 || true
  fi
  if rustup target list --installed 2>/dev/null | grep -qx "${TARGET_TRIPLE}"; then
    log "Usando cargo + target musl (${TARGET_TRIPLE})"
    # musl-tools / musl-gcc recommended on Debian/Ubuntu for this path.
    RUSTFLAGS="${RUSTFLAGS:--C target-feature=+crt-static}" \
      cargo build -p "${CRATE}" --release --target "${TARGET_TRIPLE}"
    BUILT="target/${TARGET_TRIPLE}/release/${BIN_NAME}"
  else
    log "WARN: target musl assente — fallback cargo build --release (host)"
    cargo build -p "${CRATE}" --release
    BUILT="$(ls -1 "target/release/${BIN_NAME}" "target/"*"/release/${BIN_NAME}" 2>/dev/null | head -n1 || true)"
  fi
fi

[[ -n "${BUILT}" && -f "${BUILT}" ]] || die "binario ${BIN_NAME} non trovato dopo la build"
cp -f "${BUILT}" "${DEST}"
chmod 0755 "${DEST}"

if command -v file >/dev/null 2>&1; then
  info="$(file "${DEST}" || true)"
  log "→ ${DEST} (${info})"
  if echo "${info}" | grep -qi 'dynamically linked'; then
    log "WARN: binario dinamico — per Proxmox/Alpine/OpenWrt usare musl (zigbuild|cross|musl-tools)"
  fi
else
  log "→ ${DEST}"
fi
