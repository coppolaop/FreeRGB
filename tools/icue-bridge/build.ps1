param([string]$StreamDeckDirectory)
$ErrorActionPreference='Stop'
if (!$StreamDeckDirectory) {
    $candidates = @(
        (Get-Process StreamDeck -ErrorAction SilentlyContinue | ForEach-Object { if ($_.Path) { Split-Path $_.Path -Parent } })
        (Join-Path $env:ProgramFiles 'Elgato\StreamDeck')
        (Get-ItemProperty 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\*', 'HKLM:\SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall\*' -ErrorAction SilentlyContinue | Where-Object { $_.DisplayName -match 'Stream Deck' } | ForEach-Object { $_.InstallLocation })
    )
    $StreamDeckDirectory = $candidates | Where-Object {
        $_ -and (Test-Path -LiteralPath (Join-Path $_ 'StreamDeck.exe')) -and
        !(Test-Path -LiteralPath (Join-Path $_ 'iCUESDK.original.dll'))
    } | Select-Object -First 1
    if (!$StreamDeckDirectory) { throw 'Instalação original não localizada. Informe -StreamDeckDirectory com a pasta do Stream Deck original.' }
}
$root=Split-Path (Split-Path $PSScriptRoot -Parent) -Parent
$rustc=Join-Path $root '.deps\rustup\toolchains\stable-x86_64-pc-windows-msvc\bin\rustc.exe'
if(!(Test-Path -LiteralPath $rustc)){$rustc=(Get-Command rustc -ErrorAction Stop).Source}
$destination=Join-Path $root 'target\streamdeck-prototype'
New-Item -ItemType Directory -Force -Path $destination | Out-Null
if(Get-Process StreamDeck -ErrorAction SilentlyContinue | Where-Object {$_.Path -eq (Join-Path $destination 'StreamDeck.exe')}){throw 'Feche o protótipo antes de recompilar.'}
if(Get-Process 'FreeRGB-StreamDeck-Test' -ErrorAction SilentlyContinue){throw 'Encerre a demonstração com restore.ps1 antes de recompilar.'}
if(Get-Process 'FreeRGB-StreamDeck-Keys' -ErrorAction SilentlyContinue){throw 'Encerre a ponte física com restore.ps1 antes de recompilar.'}
& robocopy $StreamDeckDirectory $destination /E /NFL /NDL /NJH /NJS /NP /R:0 /W:0
if($LASTEXITCODE -ge 8){throw "Falha ao copiar Stream Deck: $LASTEXITCODE"}
Copy-Item -LiteralPath (Join-Path $StreamDeckDirectory 'iCUESDK.x64_2019.dll') -Destination (Join-Path $destination 'iCUESDK.original.dll') -Force
& $rustc --crate-type cdylib --edition 2021 (Join-Path $PSScriptRoot 'bridge.rs') -o (Join-Path $destination 'iCUESDK.x64_2019.dll')
if($LASTEXITCODE){throw 'Falha ao compilar adaptador'}
& $rustc --edition 2021 (Join-Path $PSScriptRoot 'host.rs') -o (Join-Path $destination 'iCUE.exe')
if($LASTEXITCODE){throw 'Falha ao compilar host'}
& $rustc --edition 2021 (Join-Path $PSScriptRoot 'probe.rs') -o (Join-Path $destination 'FreeRGB-StreamDeck-Test.exe')
if($LASTEXITCODE){throw 'Falha ao compilar teste'}
Write-Output "Protótipo preparado em $destination"
$env:CARGO_HOME=Join-Path $root '.deps\cargo'
$env:RUSTUP_HOME=Join-Path $root '.deps\rustup'
$cargo=Join-Path $root '.deps\cargo\bin\cargo.exe'
if(!(Test-Path -LiteralPath $cargo)){$cargo=(Get-Command cargo -ErrorAction Stop).Source}
Push-Location $root
try {
    & $cargo build --manifest-path (Join-Path $PSScriptRoot 'capture\Cargo.toml') --release --locked --offline --target-dir (Join-Path $root 'target\streamdeck-capture-build')
    if($LASTEXITCODE){throw 'Falha ao compilar captura física'}
    Copy-Item -LiteralPath (Join-Path $root 'target\streamdeck-capture-build\release\freergb-streamdeck-keys.exe') -Destination (Join-Path $destination 'FreeRGB-StreamDeck-Keys.exe') -Force
    & $cargo rustc --release --locked -- -C extra-filename=-streamdeck
    if($LASTEXITCODE){throw 'Falha ao compilar variante FreeRGB'}
    $artifact=Get-ChildItem -LiteralPath (Join-Path $root 'target\release') -Recurse -Filter 'FreeRGB-streamdeck.exe' | Where-Object {$_.DirectoryName -ne (Join-Path $root 'target\release')} | Sort-Object LastWriteTime -Descending | Select-Object -First 1
    if(!$artifact){throw 'Artefato FreeRGB-streamdeck.exe não encontrado'}
    Copy-Item -LiteralPath $artifact.FullName -Destination (Join-Path $root 'target\release\FreeRGB-streamdeck.exe') -Force
    Copy-Item -LiteralPath (Join-Path $destination 'iCUE.exe') -Destination (Join-Path $root 'target\release\iCUE.exe') -Force
} finally {Pop-Location}
