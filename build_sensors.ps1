# Builds the process that reads the graphics cards (rust\sensors), which HotCPU.csproj puts next to the app.
$ErrorActionPreference = "Stop"

Write-Host "Building the sensor process..." -ForegroundColor Cyan
Push-Location "$PSScriptRoot\rust"
try {
    cargo build --release --locked -p hotcpu-sensors
    if ($LASTEXITCODE -ne 0) { throw "cargo build failed with exit code $LASTEXITCODE" }
}
finally { Pop-Location }

if (-not (Test-Path "$PSScriptRoot\rust\target\release\hotcpu-sensors.exe")) {
    throw "rust\target\release\hotcpu-sensors.exe is missing after the build (is CARGO_TARGET_DIR set?)."
}
