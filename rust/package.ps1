# Builds HotCPU and packs it for the Store.
#
#   .\package.ps1            target\package\HotCPU_<version>_x64.msixupload, for Partner Center
#   .\package.ps1 -Trial     registers it on this PC as an app of its own, "HotCPU (Rust trial)",
#                            with its own settings. Needs Windows' Developer Mode.
#                            Remove it with: Get-AppxPackage HotCPU.RustTrial | Remove-AppxPackage
#
# Nothing is signed: the Store does that.
param([switch]$Trial)

$ErrorActionPreference = "Stop"
$root = Split-Path $PSScriptRoot
$work = "$PSScriptRoot\target\package"
# Windows runs the trial app from its folder, so the package for the Store needs another one.
$layout = if ($Trial) { "$work\trial" } else { "$work\layout" }

function Invoke-Tool([string]$Program, [string[]]$Arguments) {
    & $Program @Arguments
    if ($LASTEXITCODE -ne 0) { throw "$Program failed with exit code $LASTEXITCODE." }
}

function Get-SdkTool([string]$Name) {
    $places = @("${env:ProgramFiles(x86)}\Windows Kits\10\bin\10.*\x64\$Name",
        "$env:USERPROFILE\.nuget\packages\microsoft.windows.sdk.buildtools\*\bin\10.*\x64\$Name")
    $tool = Get-Item $places -ErrorAction SilentlyContinue | Sort-Object { [version]$_.Directory.Parent.Name } | Select-Object -Last 1
    if (-not $tool) { throw "$Name not found. Install the Windows SDK." }
    return $tool.FullName
}

# In its folder, because cargo looks for .cargo\config.toml from there.
function Build([string]$Folder, [string[]]$Arguments) {
    Push-Location $Folder
    try { Invoke-Tool cargo (@("build", "--release", "--locked") + $Arguments) } finally { Pop-Location }
}

# What the licenses of the libraries inside the programs ask for.
function Get-Licenses {
    $target = "x86_64-pc-windows-msvc"
    $found = @{}
    foreach ($folder in $PSScriptRoot, "$root\benchmark") {
        Push-Location $folder
        try {
            $used = cargo tree --locked --workspace -e normal --target $target --prefix none -f "{p}" |
                ForEach-Object { ($_ -split " ")[0..1] -join " " } | Sort-Object -Unique
            $all = (cargo metadata --locked --format-version 1 --filter-platform $target | Out-String | ConvertFrom-Json).packages
        }
        finally { Pop-Location }
        foreach ($package in $all | Where-Object { $_.source -and $used -contains "$($_.name) v$($_.version)" }) {
            $found["$($package.name) $($package.version)"] = $package
        }
    }
    foreach ($key in $found.Keys | Sort-Object) {
        $package = $found[$key]
        $files = Get-ChildItem (Split-Path $package.manifest_path) -File | Where-Object Name -Match "^(licen[sc]e|copying|unlicense|notice)"
        # One of several licenses is enough.
        $mit = $files | Where-Object Name -Match "mit"
        if ($package.license -match "MIT" -and $package.license -notmatch "AND" -and $mit) { $files = $mit }
        # Some leave the text out of what they publish; it is in our folder then.
        if (-not $files) {
            $name = $package.name -replace "^(ecolor|eframe|egui|emath|epaint).*", "egui" -replace "^accesskit(?!_winit).*", "accesskit"
            $files = Get-Item "$PSScriptRoot\licenses\$name.txt" -ErrorAction SilentlyContinue
            if (-not $files) { throw "$key comes without the text of its license. Put it in licenses\$name.txt." }
        }
        # epaint brings fonts.
        $files = @($files) + @(Get-ChildItem "$(Split-Path $package.manifest_path)\fonts\*.txt" -ErrorAction SilentlyContinue)
        "", ("=" * 80), "$key ($($package.license)) $($package.repository)", ""
        $files | ForEach-Object { Get-Content $_.FullName -Raw -Encoding utf8 }
    }
}

$text = Get-Content "$PSScriptRoot\app\Cargo.toml" -Raw
if ($text -notmatch '(?m)^version = "(\d+\.\d+\.\d+)"') { throw "No version in app\Cargo.toml." }
$version = "$($Matches[1]).0"

Write-Host "Building HotCPU $version..." -ForegroundColor Cyan
# The Store shows where a crash happened when it gets the symbols.
$env:CARGO_PROFILE_RELEASE_DEBUG = "line-tables-only"
$env:CARGO_PROFILE_RELEASE_STRIP = "none"
try { Build $PSScriptRoot @("-p", "hotcpu", "-p", "hotcpu-sensors", "--target-dir", "$work\build") }
finally { Remove-Item Env:CARGO_PROFILE_RELEASE_DEBUG, Env:CARGO_PROFILE_RELEASE_STRIP }
Build "$root\benchmark" @("--target-dir", "$work\build-benchmark")

if (Test-Path $layout) {
    if ($Trial) { Get-AppxPackage HotCPU.RustTrial | Where-Object InstallLocation -EQ $layout | Remove-AppxPackage -PreserveApplicationData }
    Remove-Item $layout -Recurse -Force
}
New-Item -ItemType Directory -Force "$layout\Images", "$layout\HotCPU\sensors", "$layout\HotCPU\benchmark" | Out-Null
Copy-Item "$work\build\release\HotCPU.exe" "$layout\HotCPU"
Copy-Item "$work\build\release\hotcpu-sensors.exe" "$layout\HotCPU\sensors"
Copy-Item "$work\build-benchmark\release\hotcpu-benchmark.exe" "$layout\HotCPU\benchmark"
Copy-Item "$root\HotCPU.Package\Images\*.scale-*.png", "$root\HotCPU.Package\Images\*targetsize-*.png" "$layout\Images"
$licenses = @(
    "HotCPU: MIT License, https://github.com/sinanartun/hotcpu", ""
    Get-Content "$root\LICENSE" -Raw -Encoding utf8
    "", "hotcpu-sensors.exe: Mozilla Public License 2.0. Its source, ported from LibreHardwareMonitor,"
    "RAMSPDToolkit and DiskInfoToolkit: https://github.com/sinanartun/hotcpu/tree/03029422341c6e860fb7a0ffe5c3407be45fe7e0/rust/sensors", ""
    Get-Content "$PSScriptRoot\sensors\LICENSE" -Raw -Encoding utf8
    "", "The PawnIO modules in hotcpu-sensors.exe: LGPL 2.1, https://github.com/namazso/PawnIO.Modules", ""
    Get-Content "$PSScriptRoot\sensors\modules\COPYING" -Raw -Encoding utf8
    Get-Licenses
)
$licenses | Set-Content "$layout\HotCPU\licenses.txt" -Encoding utf8

$manifest = [xml](Get-Content "$root\HotCPU.Package\Package.appxmanifest" -Raw -Encoding utf8)
$manifest.Package.Identity.Version = $version
if ($Trial) {
    $application = $manifest.Package.Applications.Application
    # With the same version Windows would silently keep the trial app in its old folder.
    $installed = Get-AppxPackage HotCPU.RustTrial
    if ($installed -and [version]$installed.Version -ge [version]$version) {
        $old = [version]$installed.Version
        $version = "$($old.Major).$($old.Minor).$($old.Build).$($old.Revision + 1)"
        $manifest.Package.Identity.Version = $version
    }
    $manifest.Package.Identity.Name = "HotCPU.RustTrial"
    $manifest.Package.Identity.Publisher = "CN=HotCPU Trial"
    $manifest.Package.Properties.DisplayName = "HotCPU (Rust trial)"
    $application.VisualElements.DisplayName = "HotCPU (Rust trial)"
    $application.Extensions.Extension.StartupTask.DisplayName = "HotCPU (Rust trial)"
}
$manifest.Save("$layout\AppxManifest.xml")

# The names of the pictures for each size. Without the last part it would make a package per size.
$makepri = Get-SdkTool "makepri.exe"
Invoke-Tool $makepri @("createconfig", "/cf", "$work\priconfig.xml", "/dq", "en-US", "/pv", "10.0.0", "/o")
$config = [xml](Get-Content "$work\priconfig.xml" -Raw)
$config.resources.RemoveChild($config.resources.SelectSingleNode("packaging")) | Out-Null
$config.Save("$work\priconfig.xml")
Invoke-Tool $makepri @("new", "/pr", $layout, "/cf", "$work\priconfig.xml", "/mn", "$layout\AppxManifest.xml", "/of", "$layout\resources.pri", "/o")

if ($Trial) {
    Add-AppxPackage -Register "$layout\AppxManifest.xml"
    $folder = (Get-AppxPackage HotCPU.RustTrial).InstallLocation
    if ($folder -ne $layout) { throw "The trial app still runs from $folder." }
    Write-Host "HotCPU (Rust trial) $version is in the Start menu. Close the installed HotCPU before you start it." -ForegroundColor Green
    return
}

$makeappx = Get-SdkTool "makeappx.exe"
$name = "HotCPU_${version}_x64"
$parts = "$work\upload"
if (Test-Path $parts) { Remove-Item $parts -Recurse -Force }
New-Item -ItemType Directory "$parts\bundle" | Out-Null
Invoke-Tool $makeappx @("pack", "/d", $layout, "/p", "$parts\bundle\$name.msix", "/o")
Invoke-Tool $makeappx @("bundle", "/d", "$parts\bundle", "/p", "$parts\$name.msixbundle", "/bv", $version, "/o")
Remove-Item "$parts\bundle" -Recurse -Force
Compress-Archive "$work\build\release\*.pdb" "$parts\symbols.zip"
Move-Item "$parts\symbols.zip" "$parts\$name.appxsym"
Compress-Archive "$parts\*" "$work\upload.zip" -Force
Move-Item "$work\upload.zip" "$work\$name.msixupload" -Force
Write-Host ("{0:N1} MB: {1}" -f ((Get-Item "$work\$name.msixupload").Length / 1MB), "$work\$name.msixupload") -ForegroundColor Green
