param([switch]$Remove, [switch]$ExperimentalSoftwareMode)
$ErrorActionPreference = 'Stop'
$taskName = 'FreeRGB-StreamDeck'
if ($Remove) {
    $existing = Get-ScheduledTask -TaskName $taskName -ErrorAction SilentlyContinue
    if ($existing) {
        Stop-ScheduledTask -TaskName $taskName
        Unregister-ScheduledTask -TaskName $taskName -Confirm:$false
    }
    return
}
$root = Split-Path (Split-Path $PSScriptRoot -Parent) -Parent
$destination = Join-Path $root 'target\streamdeck-prototype'
foreach ($file in @('StreamDeck.exe', 'FreeRGB-StreamDeck-Keys.exe', 'iCUE.exe', 'iCUESDK.x64_2019.dll')) {
    if (!(Test-Path -LiteralPath (Join-Path $destination $file))) { throw "Arquivo ausente: $file. Execute build.ps1 primeiro." }
}
$identity = [System.Security.Principal.WindowsIdentity]::GetCurrent().Name
$powershell = Join-Path $env:SystemRoot 'System32\WindowsPowerShell\v1.0\powershell.exe'
$watch = Join-Path $PSScriptRoot 'watch.ps1'
$arguments = '-NoProfile -NonInteractive -WindowStyle Hidden -ExecutionPolicy Bypass -File "{0}"' -f $watch
if ($ExperimentalSoftwareMode) { $arguments += ' -ExperimentalSoftwareMode' }
$action = New-ScheduledTaskAction -Execute $powershell -Argument $arguments -WorkingDirectory $root
$trigger = New-ScheduledTaskTrigger -AtLogOn -User $identity
$principal = New-ScheduledTaskPrincipal -UserId $identity -LogonType Interactive -RunLevel Limited
$settings = New-ScheduledTaskSettingsSet -MultipleInstances IgnoreNew -ExecutionTimeLimit ([TimeSpan]::Zero) -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries -RestartCount 3 -RestartInterval (New-TimeSpan -Minutes 1)
$existing = Get-ScheduledTask -TaskName $taskName -ErrorAction SilentlyContinue
if ($existing) { Stop-ScheduledTask -TaskName $taskName }
Register-ScheduledTask -TaskName $taskName -Action $action -Trigger $trigger -Principal $principal -Settings $settings -Description 'Inicia e supervisiona a ponte de teclas do FreeRGB para Stream Deck.' -Force | Out-Null
Start-ScheduledTask -TaskName $taskName
Write-Output "Inicialização automática configurada para $identity. Pasta detectada: $root"
