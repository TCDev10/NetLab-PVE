#!/usr/bin/env bash
# NetLab PVE v1.1 — production verification gate.
# Exit 0 only when fmt, clippy, tests, frontend, appliance scripts and Tauri compile succeed.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"

red() { printf '\033[31m%s\033[0m\n' "$*"; }
green() { printf '\033[32m%s\033[0m\n' "$*"; }
section() { printf '\n==> %s\n' "$*"; }

fail() {
  red "FAIL: $*"
  exit 1
}

section "0/7 Audit — no TODO / FIXME / stub macros"
if command -v rg >/dev/null 2>&1; then
  HITS="$(rg -n --glob '!**/target/**' --glob '!**/node_modules/**' --glob '!**/dist/**' \
    -e 'TODO|FIXME|unimplemented!|todo!\(' src src-tauri appliance shared 2>/dev/null || true)"
else
  HITS="$(grep -rnE 'TODO|FIXME|unimplemented!|todo!\(' src src-tauri appliance shared 2>/dev/null \
    | grep -v '/target/' | grep -v node_modules | grep -v '/dist/' || true)"
fi
if [[ -n "${HITS}" ]]; then
  printf '%s\n' "$HITS"
  fail "audit residue found (TODO/FIXME/unimplemented/todo!)"
fi
green "Audit clean"

section "0b/7 No large appliance images in src-tauri/resources"
if find src-tauri/resources -type f \( -name '*.qcow2' -o -name '*.tar.zst' -o -name '*.img' \) 2>/dev/null | grep -q .; then
  fail "large disk images must not ship inside src-tauri/resources"
fi
green "resources/ free of qcow2/tar.zst"

section "0c/7 Builtin labs present (6 YAML)"
LAB_DIR="src-tauri/resources/builtin-labs"
EXPECTED_LABS=(
  "01-vlan-intervlan.netlab.yaml"
  "02-wifi7-wlc-roaming.netlab.yaml"
  "03-ospf-rstp-lacp.netlab.yaml"
  "04-firewall-ipsec-suricata.netlab.yaml"
  "05-vxlan-bgp-evpn.netlab.yaml"
  "06-voip-5g-iot.netlab.yaml"
)
[[ -d "$LAB_DIR" ]] || fail "missing $LAB_DIR"
for f in "${EXPECTED_LABS[@]}"; do
  [[ -f "$LAB_DIR/$f" ]] || fail "missing builtin lab: $f"
done
COUNT="$(find "$LAB_DIR" -maxdepth 1 -type f -name '*.netlab.yaml' | wc -l | tr -d ' ')"
[[ "$COUNT" -eq 6 ]] || fail "expected 6 builtin .netlab.yaml, found $COUNT"
green "6 builtin labs on disk"

section "1/7 Rust fmt + clippy (-D warnings)"
cargo fmt --all -- --check || fail "cargo fmt --check"
cargo clippy --workspace --all-targets -- -D warnings || fail "clippy"
green "fmt + clippy OK"

section "2/7 cargo test — include builtin YAML parser validation"
cargo test --workspace builtin_labs -- --nocapture || fail "builtin_labs tests"
cargo test --workspace lab_snapshots -- --nocapture || fail "lab_snapshots tests"
cargo test --workspace || fail "cargo test"
green "tests OK (incl. 6 builtin labs + snapshots)"

section "3/7 Frontend lint (tsc --noEmit) + build"
if [[ ! -d node_modules ]]; then
  npm ci || npm install
fi
npm run lint || fail "tsc --noEmit"
npm run build || fail "npm run build"
green "frontend OK"

section "4/7 Appliance shell syntax"
FOUND=0
while IFS= read -r -d '' script; do
  FOUND=1
  bash -n "$script" || fail "bash -n $script"
done < <(find appliance -type f \( -name '*.sh' -o -name '*.bash' \) -print0 2>/dev/null || true)
if [[ "$FOUND" -eq 0 ]]; then
  green "no appliance *.sh present — skip (OK)"
else
  green "appliance shell scripts syntax OK"
fi

section "5/7 Tauri compile (no installer bundle)"
# Keep CI/desktop gate light: compile the app binary without producing .msi/.deb.
# Full installer targets are configured in src-tauri/tauri.conf.json (deb/appimage/msi/nsis/dmg).
if command -v cargo-tauri >/dev/null 2>&1 || npx --yes tauri --version >/dev/null 2>&1; then
  npx tauri build --no-bundle || fail "tauri build --no-bundle"
else
  # Fallback: library + binary compile via cargo
  cargo build -p netlab-pve --release || fail "cargo build -p netlab-pve --release"
fi
green "Tauri/desktop binary compile OK"

section "Binary size report"
BIN=""
for candidate in \
  "target/release/netlab-pve.exe" \
  "target/release/netlab-pve" \
  "src-tauri/target/release/netlab-pve.exe" \
  "src-tauri/target/release/netlab-pve"
do
  if [[ -f "$candidate" ]]; then
    BIN="$candidate"
    break
  fi
done
if [[ -n "$BIN" ]]; then
  SIZE_BYTES="$(wc -c < "$BIN" | tr -d ' ')"
  SIZE_MB="$(awk "BEGIN { printf \"%.2f\", ${SIZE_BYTES}/1024/1024 }")"
  green "Desktop binary: $BIN (${SIZE_MB} MB)"
  # Soft gate: warn if unexpectedly huge (>80 MB stripped release without QCOW2)
  awk "BEGIN { exit !(${SIZE_BYTES} > 80*1024*1024) }" && red "WARNING: binary > 80 MB" || true
else
  green "Binary path not resolved in this environment (compile succeeded)"
fi

green ""
green "============================================"
green " verify-e2e.sh PASSED — NetLab PVE v1.1 OK "
green "============================================"
exit 0
