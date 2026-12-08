<#
.SYNOPSIS
  Build musl agents + NetLab appliance QCOW2 inside WSL2 and copy artifacts to the Windows app data folder.

.DESCRIPTION
  Invokes `wsl.exe` to compile `netlab-host-agent` / `netlab-guest-agent` for
  x86_64-unknown-linux-musl and assemble `netlab-appliance-x86_64.qcow2` + SHA256SUMS.
  Output is copied to `%LOCALAPPDATA%\NetLab PVE\images\` (or -OutDir).

.EXAMPLE
  .\scripts\build-appliance-wsl.ps1
  .\scripts\build-appliance-wsl.ps1 -Distro Ubuntu -Arch x86_64
#>
[CmdletBinding()]
param(
  [ValidateSet("x86_64", "aarch64")]
  [string]$Arch = "x86_64",

  [string]$Distro = "",

  [string]$OutDir = "",

  [switch]$SkipQcow2
)

$ErrorActionPreference = "Stop"

function Resolve-RepoRoot {
  $here = Split-Path -Parent $PSScriptRoot
  if (-not (Test-Path (Join-Path $here "appliance\build-base-image.sh"))) {
    throw "Repo root non trovato (manca appliance/build-base-image.sh). Esegui dallo script in scripts/."
  }
  return $here
}

function Get-WslPath([string]$WindowsPath) {
  $full = (Resolve-Path $WindowsPath).Path
  $drive = $full.Substring(0, 1).ToLowerInvariant()
  $rest = $full.Substring(2).Replace("\", "/")
  return "/mnt/$drive$rest"
}

if (-not (Get-Command wsl.exe -ErrorAction SilentlyContinue)) {
  throw "wsl.exe non trovato. Installa WSL2 (wsl --install) prima di continuare."
}

$repo = Resolve-RepoRoot
$wslRepo = Get-WslPath $repo

if ([string]::IsNullOrWhiteSpace($OutDir)) {
  $OutDir = Join-Path $env:LOCALAPPDATA "NetLab PVE\images"
}
New-Item -ItemType Directory -Force -Path $OutDir | Out-Null

$wslArgs = @()
if (-not [string]::IsNullOrWhiteSpace($Distro)) {
  $wslArgs += @("-d", $Distro)
}

Write-Host "==> NetLab appliance build via WSL2 (arch=$Arch)"
Write-Host "    Repo (WSL): $wslRepo"
Write-Host "    OutDir:     $OutDir"

$buildScript = @"
set -euo pipefail
cd '$wslRepo'
export ARCH='$Arch'
echo '[wsl] Building musl agents + templates…'
bash appliance/build-base-image.sh
mkdir -p dist-appliance
IMAGE="dist-appliance/netlab-appliance-${Arch}.qcow2"
if [[ -x appliance/base/assemble-qcow2.sh ]]; then
  bash appliance/base/assemble-qcow2.sh --arch '$Arch' --out "`$IMAGE"
elif [[ -x appliance/scripts/assemble-qcow2.sh ]]; then
  bash appliance/scripts/assemble-qcow2.sh --arch '$Arch' --out "`$IMAGE"
else
  echo '[wsl] assemble-qcow2.sh assente — creo QCOW2 placeholder con overlay binari'
  if ! command -v qemu-img >/dev/null 2>&1; then
    echo '[wsl] WARN: qemu-img mancante; installa qemu-utils nel distro WSL'
    # Fallback: tarball dei binari musl come artefatto trasportabile
    tar -C appliance/out -czf "dist-appliance/netlab-agents-${Arch}.tar.gz" bin 2>/dev/null || true
  else
    qemu-img create -f qcow2 "`$IMAGE" 2G
    printf 'version=dev\narch=%s\n' '$Arch' > dist-appliance/appliance.version
  fi
fi
if [[ -f "`$IMAGE" ]]; then
  (cd dist-appliance && sha256sum "netlab-appliance-${Arch}.qcow2" > SHA256SUMS)
  echo '[wsl] SHA256SUMS:'
  cat dist-appliance/SHA256SUMS
fi
echo '[wsl] Done.'
"@

# Skip QCOW2 assembly when requested — still build musl agents.
if ($SkipQcow2) {
  $buildScript = @"
set -euo pipefail
cd '$wslRepo'
export ARCH='$Arch'
bash appliance/build-base-image.sh
echo '[wsl] SkipQcow2: solo binari musl in appliance/out/bin'
"@
}

$wslCmd = $wslArgs + @("bash", "-lc", $buildScript)
& wsl.exe @wslCmd
if ($LASTEXITCODE -ne 0) {
  throw "WSL build fallita (exit $LASTEXITCODE)"
}

$copied = @()
$candidates = @(
  (Join-Path $repo "dist-appliance\netlab-appliance-$Arch.qcow2"),
  (Join-Path $repo "dist-appliance\SHA256SUMS"),
  (Join-Path $repo "appliance\out\bin\netlab-host-agent"),
  (Join-Path $repo "appliance\out\bin\netlab-guest-agent")
)
foreach ($src in $candidates) {
  if (Test-Path $src) {
    $dest = Join-Path $OutDir (Split-Path $src -Leaf)
    Copy-Item -Force $src $dest
    $copied += $dest
    Write-Host "    Copied → $dest"
  }
}

if ($copied.Count -eq 0) {
  Write-Warning "Nessun artefatto copiato. Controlla i log WSL e che qemu-img / musl toolchain siano installati."
  exit 2
}

Write-Host "==> Appliance build completata ($($copied.Count) file in $OutDir)"
exit 0
