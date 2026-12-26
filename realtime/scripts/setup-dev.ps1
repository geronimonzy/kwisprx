# Builds live dictation for Windows and installs it for this user: the app, the speech engine and
# the ONNX Runtime library, under %LOCALAPPDATA%\kwispr-live, plus a Start menu shortcut. With
# -Package it installs nothing and writes a zip that runs from any folder.
# No autostart: that is a switch in the settings window. Models are downloaded in the app.
#
#   powershell -ExecutionPolicy Bypass -File scripts\setup-dev.ps1 [-Package ZIP] [-Model DIR] [-OrtZip FILE]
#
# Needs rustup (`rustup toolchain install 1.100.1`) and Visual Studio or its build tools with C++ and
# CMake. With the Vulkan SDK (VULKAN_SDK is set) the engine can use graphics cards, else only the
# processor. The programs contain the path of cargo's folder: before -Package for others, set
# CARGO_HOME to one without your user name and use a new CARGO_TARGET_DIR. -Model takes a GigaAM-v4 folder made by export-gigaam.py. Quit the app first if it runs.
param([string]$Package, [string]$Model, [string]$OrtZip)
$ErrorActionPreference = 'Stop'

$root = Split-Path $PSScriptRoot
$dest = Join-Path $env:LOCALAPPDATA 'kwispr-live'
$rust = '1.100.1'  # GPUI needs at least 1.100
$ort = 'onnxruntime-win-x64-1.32.0'
$ortSum = 'aaa1d04fcf86bd31e84b90bc0cbde80e632bd0720dcc5d8ba05c4fe45c09d127'

function Check($file, $sum) {
    if ((Get-FileHash $file -Algorithm SHA256).Hash -ne $sum) { throw "$file has another checksum" }
}

function Build {
    cargo "+$rust" build --release --locked @args
    if ($LASTEXITCODE) { throw 'the build failed' }
}

if (-not $Package -and (Get-Process kwispr-live -ErrorAction SilentlyContinue |
        Where-Object Path -eq "$dest\bin\kwispr-live.exe")) {
    throw 'Kwispr Live is running: quit it from its tray icon first'
}

$parts = @()
if ($Model) {
    $catalog = Get-Content -Raw -Encoding UTF8 "$root\live-dictation\catalog.json" | ConvertFrom-Json
    $parts = ($catalog.models | Where-Object id -eq 'gigaam-v4').parts
    foreach ($part in $parts) { Check (Join-Path $Model $part.name) $part.sha256 }
}

$studio = $null
$where = "${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer\vswhere.exe"
if (Test-Path $where) { $studio = & $where -latest -products * -property installationPath }
$cmake = "$studio\Common7\IDE\CommonExtensions\Microsoft\CMake\CMake\bin"
if (-not (Get-Command cmake -ErrorAction SilentlyContinue) -and (Test-Path $cmake)) {
    $env:PATH = "$cmake;$env:PATH"
}
$engine = if ($env:VULKAN_SDK) { 'vulkan' } else { 'transcribe-cpp' }

Push-Location "$root\live-dictation"
try {
    Build
    # Separately, so that the app itself is built without the native libraries.
    Build -p speech-core --features $engine --bin kwispr-engine
} finally { Pop-Location }

$temporary = Join-Path $env:TEMP "kwispr-live-$PID"
$stage = "$temporary\kwispr-live"
New-Item -ItemType Directory "$stage\bin", "$stage\lib\engine" | Out-Null
try {
    if (-not $OrtZip) {
        $OrtZip = "$temporary\ort.zip"
        $ProgressPreference = 'SilentlyContinue'
        Invoke-WebRequest -UseBasicParsing -OutFile $OrtZip `
            "https://github.com/microsoft/onnxruntime/releases/download/v1.32.0/$ort.zip"
    }
    Check $OrtZip $ortSum
    Expand-Archive $OrtZip $temporary

    $target = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { "$root\target" }
    Copy-Item "$target\release\kwispr-live.exe", "$target\release\kwispr-engine.exe",
        "$temporary\$ort\lib\onnxruntime.dll" "$stage\bin"
    Copy-Item "$target\release\engine-lib\*.dll" "$stage\lib\engine"
    # The C++ runtime beside the programs, for computers that lack it.
    $runtime = Get-Item "$studio\VC\Redist\MSVC\*\x64\Microsoft.VC*.CRT" -ErrorAction SilentlyContinue |
        Select-Object -Last 1
    foreach ($name in 'msvcp140.dll', 'msvcp140_1.dll', 'vcruntime140.dll', 'vcruntime140_1.dll') {
        if ($runtime -and (Test-Path "$runtime\$name")) { Copy-Item "$runtime\$name" "$stage\bin" }
    }
    $licence = "$(Split-Path $root)\LICENSE"
    if (Test-Path $licence) { Copy-Item $licence "$stage\LICENSE.txt" }
    Copy-Item "$root\live-dictation\assets\fonts\OFL.txt" "$stage\OFL-golos-text.txt"
    Copy-Item "$root\text-cleanup\src\terms\common-words.NOTICE" "$stage\NOTICE-common-words.txt"
    Copy-Item "$temporary\$ort\LICENSE" "$stage\LICENSE-onnxruntime.txt"
    Copy-Item "$temporary\$ort\ThirdPartyNotices.txt" "$stage\NOTICE-onnxruntime.txt"
    $packages = (cargo "+$rust" metadata --locked --format-version 1 --features speech-core/transcribe-cpp `
            --filter-platform x86_64-pc-windows-msvc `
            --manifest-path "$root\Cargo.toml" | ConvertFrom-Json).packages
    $cpp = Split-Path ($packages | Where-Object name -eq 'transcribe-cpp-sys').manifest_path
    Copy-Item "$cpp\LICENSE" "$stage\LICENSE-transcribe-cpp.txt"
    Copy-Item "$cpp\THIRD-PARTY-LICENSES.md" "$stage\NOTICE-transcribe-cpp.md"
    # The licences of the Rust libraries: who made what, then each text once.
    $libraries = $packages | Where-Object source | Sort-Object name, version
    $notice = [Text.StringBuilder]::new("Kwispr Live contains these libraries.`n`n")
    $texts = [ordered]@{}
    foreach ($library in $libraries) {
        [void]$notice.Append("$($library.name) $($library.version): $($library.license); " +
            "$($library.authors -join ', ') $($library.repository)`n")
        Get-ChildItem -File (Split-Path $library.manifest_path) |
            Where-Object Name -match '^(LICEN[CS]E|COPYING|COPYRIGHT|NOTICE|UNLICENSE)' | ForEach-Object {
                $text = [IO.File]::ReadAllText($_.FullName).Replace("`r`n", "`n").Trim()
                if (-not $texts.Contains($text)) { $texts[$text] = @() }
                $texts[$text] += "$($library.name) $($library.version)"
            }
    }
    foreach ($text in $texts.Keys) {
        [void]$notice.Append("`n$('=' * 80)`n$($texts[$text] -join ', ')`n`n$text`n")
    }
    [IO.File]::WriteAllText("$stage\NOTICE-rust-libraries.txt", $notice.ToString())

    if ($Package) {
        # Not Compress-Archive: Windows PowerShell writes paths that other systems cannot read.
        $Package = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($Package)
        if (Test-Path $Package) { Remove-Item $Package }
        & "$env:SystemRoot\System32\tar.exe" -a -c -f $Package -C $temporary kwispr-live
        if ($LASTEXITCODE) { throw 'the zip could not be written' }
        Write-Host "wrote $Package"
        return
    }

    New-Item -ItemType Directory -Force $dest, "$dest\model" | Out-Null
    if (Test-Path "$dest\lib\engine") { Remove-Item -Recurse "$dest\lib\engine" }
    Copy-Item -Recurse -Force "$stage\*" $dest
    foreach ($part in $parts) { Copy-Item (Join-Path $Model $part.name) "$dest\model" }
} finally { Remove-Item -Recurse -Force $temporary }

$shell = New-Object -ComObject WScript.Shell
$shortcut = $shell.CreateShortcut((Join-Path $shell.SpecialFolders.Item('Programs') 'Kwispr Live.lnk'))
$shortcut.TargetPath = "$dest\bin\kwispr-live.exe"
$shortcut.Arguments = '--settings'
$shortcut.Save()

Write-Host "installed; start `"Kwispr Live`" from the Start menu or run $dest\bin\kwispr-live.exe"
