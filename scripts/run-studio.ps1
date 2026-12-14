$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
. "$PSScriptRoot\env.ps1"

Write-Host 'Building and launching KansoCast (100% Pure Rust GPUI)...'
cargo run --manifest-path (Join-Path $root 'Cargo.toml') -p kansocast
