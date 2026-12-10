# Builds the Windows installer (NSIS) for Jarvis.
#
#   powershell -ExecutionPolicy Bypass -File scripts\package-windows.ps1
#
# Steps: frontend deps -> jarvis-app (release) -> compile bundled .ahk scripts
# -> stage exe/dll/resources -> jarvis-gui (release) -> patch zip -> installer.
# Results:
#   target\patch\Jarvis-patch.zip                       small update: both exes + commands
#   target\release\bundle\nsis\Jarvis_<version>_x64-setup.exe   full installer
#
# -Phase patch      everything up to the patch zip (CI uploads it right away)
# -Phase installer  only the NSIS installer, after a "patch" run in the same checkout
# -Phase all        both (default)

param(
    [ValidateSet("all", "patch", "installer")]
    [string]$Phase = "all"
)

$ErrorActionPreference = "Stop"
$Root = Resolve-Path (Join-Path $PSScriptRoot "..")
$Staging = Join-Path $Root "target\package"
$AhkVersion = "1.1.37.02"

Set-Location $Root
$Tauri = Join-Path $Root "frontend\node_modules\.bin\tauri.cmd"
$BundleConfPath = Join-Path $Staging "tauri.bundle.json"

if ($Phase -ne "installer") {

Write-Host "==> Frontend dependencies"
Push-Location frontend
npm ci --no-audit --no-fund
if ($LASTEXITCODE -ne 0) { throw "npm ci failed" }
Pop-Location

Write-Host "==> Building jarvis-app (release)"
cargo build --release -p jarvis-app --locked
if ($LASTEXITCODE -ne 0) { throw "cargo build failed" }

Write-Host "==> Staging files in $Staging"
if (Test-Path $Staging) { Remove-Item $Staging -Recurse -Force }
New-Item -ItemType Directory -Force -Path $Staging | Out-Null

# binaries: jarvis-app + every DLL it needs (Vosk, PvRecorder, MinGW runtime, ONNX Runtime)
Copy-Item "target\release\jarvis-app.exe" $Staging
Get-ChildItem "lib\windows\amd64\*.dll" | Copy-Item -Destination $Staging
Get-ChildItem "target\release\*.dll" -ErrorAction SilentlyContinue | Copy-Item -Destination $Staging -Force

# resources (commands are copied so compiled AHK scripts don't end up in the repo)
$StagedResources = Join-Path $Staging "resources"
New-Item -ItemType Directory -Force -Path $StagedResources | Out-Null
foreach ($dir in @("commands", "sound", "rustpotter", "vosk", "keywords", "browser-extension")) {
    Copy-Item (Join-Path "resources" $dir) -Destination $StagedResources -Recurse
}

Write-Host "==> Compiling AutoHotkey scripts"
$AhkDir = Join-Path $Root "target\ahk-$AhkVersion"
if (-not (Test-Path (Join-Path $AhkDir "Compiler\Ahk2Exe.exe"))) {
    $zip = Join-Path $env:TEMP "ahk-$AhkVersion.zip"
    # GitHub mirror: autohotkey.com is behind a Cloudflare challenge that blocks CI downloads
    Invoke-WebRequest "https://github.com/AutoHotkey/AutoHotkey/releases/download/v$AhkVersion/AutoHotkey_$AhkVersion.zip" -OutFile $zip
    Expand-Archive $zip -DestinationPath $AhkDir -Force
}
$Ahk2Exe = Join-Path $AhkDir "Compiler\Ahk2Exe.exe"
$AhkBin = Join-Path $AhkDir "Compiler\Unicode 64-bit.bin"

Get-ChildItem (Join-Path $StagedResources "commands") -Recurse -Filter *.ahk |
    Where-Object { -not $_.Name.StartsWith("_") } |
    ForEach-Object {
        $out = [IO.Path]::ChangeExtension($_.FullName, ".exe")
        $p = Start-Process -FilePath $Ahk2Exe -Wait -PassThru -NoNewWindow `
            -ArgumentList "/in", "`"$($_.FullName)`"", "/out", "`"$out`"", "/bin", "`"$AhkBin`""
        if (-not (Test-Path $out)) { throw "Ahk2Exe failed for $($_.FullName) (exit $($p.ExitCode))" }
        Write-Host "    $($_.Name) -> $([IO.Path]::GetFileName($out))"
    }

# interpreter for .ahk scripts edited in the command builder (AutoHotkey is GPLv2, license shipped alongside)
$AhkRuntime = Join-Path $StagedResources "autohotkey"
New-Item -ItemType Directory -Force -Path $AhkRuntime | Out-Null
Copy-Item (Join-Path $AhkDir "AutoHotkeyU64.exe") (Join-Path $AhkRuntime "AutoHotkey.exe")
if (Test-Path (Join-Path $AhkDir "license.txt")) { Copy-Item (Join-Path $AhkDir "license.txt") $AhkRuntime }

Write-Host "==> Generating bundle config"
# paths are relative to crates\jarvis-gui (where tauri.conf.json lives)
$resources = [ordered]@{}
Get-ChildItem $Staging -File | ForEach-Object {
    $resources["../../target/package/$($_.Name)"] = $_.Name
}
$resources["../../target/package/resources/"] = "resources/"
$bundleConf = @{ bundle = @{ resources = $resources } } | ConvertTo-Json -Depth 5
# written without BOM: the Tauri CLI rejects JSON that starts with one
[IO.File]::WriteAllText($BundleConfPath, $bundleConf)
Get-Content $BundleConfPath

Write-Host "==> Building jarvis-gui (release, no installer yet)"
Push-Location crates\jarvis-gui
& $Tauri build --no-bundle --config "$BundleConfPath"
if ($LASTEXITCODE -ne 0) { throw "tauri build failed" }
Pop-Location

Write-Host "==> Patch zip"
# what changes between versions: both executables, command packs (with compiled AHK) and the
# browser extension. Models, sounds and DLLs only come with the full installer.
$PatchDir = Join-Path $Root "target\patch"
$PatchFiles = Join-Path $PatchDir "files"
if (Test-Path $PatchDir) { Remove-Item $PatchDir -Recurse -Force }
New-Item -ItemType Directory -Force -Path (Join-Path $PatchFiles "resources") | Out-Null
Copy-Item "target\release\jarvis-gui.exe" $PatchFiles
Copy-Item (Join-Path $Staging "jarvis-app.exe") $PatchFiles
foreach ($dir in @("commands", "browser-extension")) {
    Copy-Item (Join-Path $StagedResources $dir) -Destination (Join-Path $PatchFiles "resources") -Recurse
}
Copy-Item "scripts\patch\update.cmd" $PatchDir
Copy-Item "scripts\patch\README.txt" $PatchDir
Compress-Archive -Path (Join-Path $PatchDir "*") -DestinationPath (Join-Path $PatchDir "Jarvis-patch.zip")
Write-Host "==> Patch: $(Join-Path $PatchDir 'Jarvis-patch.zip')"

}

if ($Phase -ne "patch") {
    Write-Host "==> Building installer"
    # run from the folder with tauri.conf.json, using the CLI installed in frontend\node_modules
    Push-Location crates\jarvis-gui
    & $Tauri bundle --bundles nsis --config "$BundleConfPath"
    if ($LASTEXITCODE -ne 0) { throw "tauri bundle failed" }
    Pop-Location

    $installer = Get-ChildItem "target\release\bundle\nsis\*-setup.exe" | Select-Object -First 1
    Write-Host "==> Done: $($installer.FullName)"
}
