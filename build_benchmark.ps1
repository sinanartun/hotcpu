# Builds the Rust benchmark that HotCPU ships with. HotCPU.csproj packs whatever is in
# benchmark\target\release, so without this a package could go out with an old benchmark or none.
$ErrorActionPreference = "Stop"

if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) {
    throw "cargo not found. Install Rust (https://rustup.rs) to build the benchmark."
}

Write-Host "Building benchmark..." -ForegroundColor Cyan
# In its folder: cargo looks for .cargo\config.toml from there.
Push-Location "$PSScriptRoot\benchmark"
try {
    cargo build --release --locked
    if ($LASTEXITCODE -ne 0) {
        throw "The benchmark build failed with exit code $LASTEXITCODE."
    }
}
finally { Pop-Location }
if (-not (Test-Path "$PSScriptRoot\benchmark\target\release\hotcpu-benchmark.exe")) {
    throw "benchmark\target\release\hotcpu-benchmark.exe is missing after the build (is CARGO_TARGET_DIR set?)."
}
