param([string]$OriginalStreamDeck='D:\Program Files\Elgato\StreamDeck\StreamDeck.exe')
$ErrorActionPreference='Stop'
$root=Split-Path (Split-Path $PSScriptRoot -Parent) -Parent
$destination=Join-Path $root 'target\streamdeck-prototype'
$testPath=Join-Path $destination 'StreamDeck.exe'
$capture=Get-Process 'FreeRGB-StreamDeck-Keys' -ErrorAction SilentlyContinue | Where-Object {$_.Path -eq (Join-Path $destination 'FreeRGB-StreamDeck-Keys.exe')}
if($capture){
    Set-Content -LiteralPath (Join-Path $destination 'freergb-keys.stop') -Value 'stop'
    $capture | ForEach-Object {Wait-Process -Id $_.Id -Timeout 8 -ErrorAction Stop}
}
Get-Process StreamDeck -ErrorAction SilentlyContinue | Where-Object {$_.Path -eq $testPath} | ForEach-Object {Stop-Process -Id $_.Id; Wait-Process -Id $_.Id -ErrorAction SilentlyContinue}
# Only terminate the isolated test host. The hardware FreeRGB has its own safe shutdown.
Get-Process 'FreeRGB-StreamDeck-Test' -ErrorAction SilentlyContinue | Where-Object {$_.Path -eq (Join-Path $destination 'FreeRGB-StreamDeck-Test.exe')} | Stop-Process
if(!(Get-Process StreamDeck -ErrorAction SilentlyContinue)){Start-Process -FilePath $OriginalStreamDeck -WindowStyle Hidden}
