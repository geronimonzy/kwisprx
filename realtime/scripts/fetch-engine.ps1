# Puts the ready-built speech engine (transcribe.cpp, MIT) into DIR, laid out for TRANSCRIBE_DIR,
# so that cargo links to it instead of compiling its C++:
#
#   powershell -ExecutionPolicy Bypass -File scripts\fetch-engine.ps1 DIR
#
# Its version is that of transcribe-cpp in speech-core\Cargo.toml. Needs Visual Studio or its
# build tools with C++.
param([Parameter(Mandatory)][string]$Dir)
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
$version = '0.6.0'
$name = "transcribe-native-$version-windows-x86_64-cpu-vulkan"
$sum = 'd30604227513b5b6545544940806379b5d4e2349efd47265d4db6611cdab453f'

$Dir = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($Dir)
if ((Test-Path "$Dir\sum") -and (Get-Content "$Dir\sum") -eq $sum) { return }

$where = "${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer\vswhere.exe"
$studio = if (Test-Path $where) { & $where -latest -products * -property installationPath }
$tools = Get-Item "$studio\VC\Tools\MSVC\*\bin\Hostx64\x64" -ErrorAction SilentlyContinue |
    Select-Object -Last 1
if (-not $tools) { throw 'Visual Studio or its build tools with C++ are needed' }

$new = "$Dir.$PID"
New-Item -ItemType Directory "$new\bin", "$new\lib" | Out-Null
try {
    Invoke-WebRequest -UseBasicParsing -OutFile "$new\engine.tgz" `
        "https://github.com/handy-computer/transcribe.cpp/releases/download/v$version/$name.tar.gz"
    if ((Get-FileHash "$new\engine.tgz" -Algorithm SHA256).Hash -ne $sum) {
        throw 'the engine has another checksum'
    }
    & "$env:SystemRoot\System32\tar.exe" -xzf "$new\engine.tgz" -C "$new\bin" --strip-components=1
    if ($LASTEXITCODE) { throw 'the engine could not be unpacked' }
    Remove-Item "$new\engine.tgz"
    Move-Item "$new\bin\licenses" "$new\licenses"
    # The linker wants a list of what the library offers.
    $names = & "$tools\dumpbin.exe" /nologo /exports "$new\bin\transcribe.dll" |
        ForEach-Object { if ($_ -match '^\s+\d+\s+[0-9A-F]+\s+[0-9A-F]{8}\s+(\S+)') { $Matches[1] } }
    if (-not $names) { throw 'the engine offers nothing' }
    [IO.File]::WriteAllLines("$new\lib\transcribe.def", @('LIBRARY transcribe', 'EXPORTS') + $names)
    & "$tools\lib.exe" /nologo /machine:x64 "/def:$new\lib\transcribe.def" "/out:$new\lib\transcribe.lib" | Out-Null
    if ($LASTEXITCODE) { throw 'the import library could not be made' }
    [IO.File]::WriteAllText("$new\lib\transcribe-link.json",
        '{"shared": true, "module_dir": "bin", "lib_dir": "lib", "libraries": ["transcribe"]}')
    [IO.File]::WriteAllText("$new\sum", $sum)
    if (Test-Path $Dir) { Remove-Item -Recurse -Force $Dir }
    Move-Item $new $Dir
} finally { if (Test-Path $new) { Remove-Item -Recurse -Force $new } }
