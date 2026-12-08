#!/usr/bin/env bash
# Compatibility entrypoint (Prompt path appliance/base/…).
# Delegates to ../build-base-image.sh
set -euo pipefail
SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
exec bash "${SCRIPT_DIR}/../build-base-image.sh" "$@"
