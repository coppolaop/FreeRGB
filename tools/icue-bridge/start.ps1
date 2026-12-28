param([switch]$Hardware, [switch]$Simulation)
$ErrorActionPreference='Stop'
$root=Split-Path (Split-Path $PSScriptRoot -Parent) -Parent
$destination=Join-Path $root 'target\streamdeck-prototype'
$streamdeck=Join-Path $destination 'StreamDeck.exe'
if(!(Test-Path -LiteralPath $streamdeck)){throw 'Execute build.ps1 primeiro.'}
$running=Get-Process StreamDeck -ErrorAction SilentlyContinue
if($running | Where-Object {$_.Path -ne $streamdeck}){throw 'Encerre o Stream Deck original pelo menu da bandeja antes de iniciar a ponte.'}
$capture=Get-Process 'FreeRGB-StreamDeck-Keys' -ErrorAction SilentlyContinue | Where-Object {$_.Path -eq (Join-Path $destination 'FreeRGB-StreamDeck-Keys.exe')}
if(!$capture -and (Get-Process iCUE -ErrorAction SilentlyContinue)){throw 'Encerre o iCUE ou a demonstração anterior antes de iniciar.'}
if($capture -and !$Hardware -and !$Simulation){
    if(!$running){Start-Process -FilePath $streamdeck -WorkingDirectory $destination -WindowStyle Hidden}
    Write-Output 'Ponte física já está ativa.'
    return
}
if($Hardware){
    $exe=Join-Path $root 'target\release\FreeRGB-streamdeck.exe'
    if(!(Test-Path -LiteralPath $exe)){throw 'Compile a variante: cargo rustc --release --locked -- -C extra-filename=-streamdeck'}
    # Do not interrupt the running cooling engine or its recovery supervisor.
    if(Get-Process FreeRGB -ErrorAction SilentlyContinue){throw 'Encerre o FreeRGB pelo menu Sair e restaurar ventoinhas antes do modo físico.'}
    Copy-Item -LiteralPath (Join-Path $destination 'iCUE.exe') -Destination (Join-Path (Split-Path $exe -Parent) 'iCUE.exe') -Force
    Start-Process -FilePath $exe -ArgumentList '--stream-deck' -WorkingDirectory $root -WindowStyle Hidden
}elseif($Simulation){
    Start-Process -FilePath (Join-Path $destination 'FreeRGB-StreamDeck-Test.exe') -WorkingDirectory $destination -WindowStyle Hidden
}else{
    $captureExe=Join-Path $destination 'FreeRGB-StreamDeck-Keys.exe'
    if(!(Test-Path -LiteralPath $captureExe)){throw 'Execute build.ps1 para compilar a captura física.'}
    if(!(Get-Process FreeRGB -ErrorAction SilentlyContinue)){throw 'Abra o FreeRGB e habilite o controle do K95 antes de iniciar a ponte.'}
    Start-Process -FilePath $captureExe -WorkingDirectory $destination -WindowStyle Hidden
}
if(!$running){Start-Process -FilePath $streamdeck -WorkingDirectory $destination -WindowStyle Hidden}
