# Stage 0, trial 3: does an MSIX update from the C# program to a Rust program keep the settings?
#
# Uses a package of its own (HotCPU.RustTrial), so the installed HotCPU and its settings are not
# touched, and removes it at the end. Needs Windows' Developer Mode, because the package is
# registered from a folder instead of being signed.
$ErrorActionPreference = "Stop"

$developer = Get-ItemProperty "HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\AppModelUnlock" -ErrorAction SilentlyContinue
if ($developer.AllowDevelopmentWithoutDevLicense -ne 1) { throw "Developer Mode is off, so the trial package cannot be registered." }
$name = "HotCPU.RustTrial"
if (Get-AppxPackage $name) { throw "$name is already installed. Remove it first." }

$root = Split-Path $PSScriptRoot
$work = Join-Path ([IO.Path]::GetTempPath()) "hotcpu-rust-trial-$PID"

function New-Layout([string]$Version, [string]$Executable, [string]$Source) {
    $folder = Join-Path $work $Version
    New-Item -ItemType Directory -Force "$folder\Images" | Out-Null
    Copy-Item $Source $folder -Recurse -Force # The C# output has an Images folder too.
    Copy-Item "$root\HotCPU.Package\Images\StoreLogo.scale-100.png" "$folder\Images\Logo.png"
    @"
<?xml version="1.0" encoding="utf-8"?>
<Package xmlns="http://schemas.microsoft.com/appx/manifest/foundation/windows10"
         xmlns:uap="http://schemas.microsoft.com/appx/manifest/uap/windows10"
         xmlns:rescap="http://schemas.microsoft.com/appx/manifest/foundation/windows10/restrictedcapabilities"
         IgnorableNamespaces="uap rescap">
  <Identity Name="$name" Publisher="CN=HotCPU Trial" Version="$Version" ProcessorArchitecture="x64" />
  <Properties>
    <DisplayName>HotCPU Rust trial</DisplayName>
    <PublisherDisplayName>HotCPU</PublisherDisplayName>
    <Logo>Images\Logo.png</Logo>
  </Properties>
  <Dependencies>
    <TargetDeviceFamily Name="Windows.Desktop" MinVersion="10.0.19041.0" MaxVersionTested="10.0.26100.0" />
  </Dependencies>
  <Resources><Resource Language="en-us" /></Resources>
  <Applications>
    <Application Id="App" Executable="$Executable" EntryPoint="Windows.FullTrustApplication">
      <uap:VisualElements DisplayName="HotCPU Rust trial" Description="Trial" BackgroundColor="transparent"
        Square150x150Logo="Images\Logo.png" Square44x44Logo="Images\Logo.png" />
    </Application>
  </Applications>
  <Capabilities><rescap:Capability Name="runFullTrust" /></Capabilities>
</Package>
"@ | Set-Content "$folder\AppxManifest.xml" -Encoding utf8
    return "$folder\AppxManifest.xml"
}

function Start-AndWaitFor([string]$Family, [string]$File) {
    Start-Process "shell:AppsFolder\$Family!App"
    for ($i = 0; $i -lt 60 -and -not (Test-Path $File); $i++) { Start-Sleep -Milliseconds 500 }
    if (-not (Test-Path $File)) { throw "The program did not write $File" }
    Start-Sleep -Seconds 1 # Let it finish writing.
}

try {
    dotnet publish "$PSScriptRoot\compare" -c Release -o "$work\csharp" --nologo -v quiet
    if ($LASTEXITCODE -ne 0) { throw "The C# build failed." }
    cargo build --release --locked --manifest-path "$PSScriptRoot\Cargo.toml"
    if ($LASTEXITCODE -ne 0) { throw "The Rust build failed." }

    Add-AppxPackage -Register (New-Layout "1.15.0.0" "HotCPU.RustCompare.exe" "$work\csharp\*")
    $family = (Get-AppxPackage $name).PackageFamilyName
    $data = "$env:LOCALAPPDATA\Packages\$family\LocalCache"
    Start-AndWaitFor $family "$data\Roaming\HotCPU.RustTrial\settings.json"
    $before = Get-Content "$data\Roaming\HotCPU.RustTrial\settings.json" -Raw -Encoding utf8

    Add-AppxPackage -Register (New-Layout "1.16.0.0" "hotcpu-trial.exe" "$PSScriptRoot\target\release\hotcpu-trial.exe")
    Start-AndWaitFor $family "$data\Local\HotCPU.RustTrial\result.json"
    $result = Get-Content "$data\Local\HotCPU.RustTrial\result.json" -Raw -Encoding utf8 | ConvertFrom-Json

    Write-Host "Read by:  $($result.package)"
    if ($result.error) { throw "The Rust program could not read the settings: $($result.error)" }
    $old = $before | ConvertFrom-Json
    $different = $old.PSObject.Properties.Name | Where-Object {
        (ConvertTo-Json $old.$_ -Depth 9 -Compress) -ne (ConvertTo-Json $result.settings.$_ -Depth 9 -Compress)
    }
    if ($different) { throw "Changed settings: $($different -join ', ')" }
    if ($result.settings.Language -ne "tr-TR") { throw "The trial settings are not the ones that were saved." }
    Write-Host "All $(@($old.PSObject.Properties).Count) settings were still there after the update." -ForegroundColor Green
}
finally {
    Get-AppxPackage $name | Remove-AppxPackage
    Remove-Item $work -Recurse -Force -ErrorAction SilentlyContinue
}
