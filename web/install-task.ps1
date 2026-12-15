#Requires -Version 5.1
<#
Register (or replace) the "PC Remote" scheduled task: runs the server at logon, with no window,
logging to web\logs\server.log. Re-run after changing the Rust code (it rebuilds) to restart it.
First-time setup (config, Tailscale, which phones may control the PC) is ..\install.ps1, which calls this.

  install-task.ps1            build if this is a source checkout, register and (re)start
  install-task.ps1 -Remove    stop and unregister

From source, the task runs a copy (web\pc-remote.exe), not server\target\release\pc-remote.exe, so
`cargo build` works while the server runs (Windows locks a running exe). A release zip ships
web\pc-remote.exe already built, and has no server\ folder.

Note: Stop-ScheduledTask ends conhost but NOT the server child, so this script also kills the server
process itself. Apps started from the page are detached and keep running.
#>
param([switch]$Remove)

$ErrorActionPreference = 'Stop'
$TaskName = 'PC Remote'
$Exe = Join-Path $PSScriptRoot 'pc-remote.exe'
$Crate = Join-Path $PSScriptRoot 'server'
$Built = Join-Path $Crate 'target\release\pc-remote.exe'

$FromSource = Test-Path (Join-Path $Crate 'Cargo.toml')
# Build before stopping anything, so a compile error leaves the running server alone.
if (-not $Remove -and $FromSource) {
    $cargo = Join-Path $env:USERPROFILE '.cargo\bin\cargo.exe'
    if (-not (Test-Path $cargo)) { $cargo = (Get-Command cargo -ErrorAction SilentlyContinue).Source }
    if (-not $cargo) { throw "This is a source checkout and Rust (cargo) isn't installed: install it from https://rustup.rs, or use a release zip." }
    & $cargo build --release --quiet --manifest-path (Join-Path $Crate 'Cargo.toml')
    if ($LASTEXITCODE -ne 0) { throw "cargo build failed ($LASTEXITCODE); the running server was left alone." }
}
if (-not $Remove -and -not $FromSource -and -not (Test-Path $Exe)) { throw "$Exe is missing." }

foreach ($name in @($TaskName, 'PC Launcher')) {   # 'PC Launcher' = the old name
    if (Get-ScheduledTask -TaskName $name -ErrorAction SilentlyContinue) {
        Stop-ScheduledTask -TaskName $name
        if ($Remove -or $name -ne $TaskName) {
            Unregister-ScheduledTask -TaskName $name -Confirm:$false
            Write-Host "Removed '$name'."
        }
    }
}

# The orphaned server: only the installed copy running with --log (a manual test run is left alone).
Get-CimInstance Win32_Process -Filter "Name = 'pc-remote.exe'" |
    Where-Object { $_.ExecutablePath -eq $Exe -and $_.CommandLine -match '--log' } |
    ForEach-Object {
        Stop-Process -Id $_.ProcessId -Force -ErrorAction SilentlyContinue
        Write-Host "Stopped old server ($($_.Name), pid $($_.ProcessId))."
    }
if ($Remove) { return }

New-Item -ItemType Directory -Force (Join-Path $PSScriptRoot 'logs') | Out-Null
# conhost --headless: no console window at all, and the server's helpers (taskkill, powershell)
# share that hidden console. --log: the server writes logs\server.log itself.
if ($FromSource) {
    # The old process may take a moment to release the file after being killed.
    for ($i = 0; ; $i++) {
        try { Copy-Item $Built $Exe -Force; break }
        catch { if ($i -ge 10) { throw }; Start-Sleep -Milliseconds 300 }
    }
}
$argument = "--headless `"$Exe`" --log"
$action = New-ScheduledTaskAction -Execute 'conhost.exe' -WorkingDirectory $PSScriptRoot -Argument $argument
$trigger = New-ScheduledTaskTrigger -AtLogOn -User ([Security.Principal.WindowsIdentity]::GetCurrent().Name)
$settings = New-ScheduledTaskSettingsSet -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries `
    -MultipleInstances IgnoreNew -ExecutionTimeLimit ([TimeSpan]::Zero) `
    -RestartCount 3 -RestartInterval (New-TimeSpan -Minutes 1)
$principal = New-ScheduledTaskPrincipal -UserId ([Security.Principal.WindowsIdentity]::GetCurrent().Name) `
    -LogonType Interactive -RunLevel Limited

Register-ScheduledTask -TaskName $TaskName -Action $action -Trigger $trigger `
    -Settings $settings -Principal $principal -Force | Out-Null
Start-ScheduledTask -TaskName $TaskName
$port = 7070
try { $p = (Get-Content (Join-Path $PSScriptRoot 'config.json') -Raw | ConvertFrom-Json).port; if ($p) { $port = $p } } catch {}
Write-Host "'$TaskName' registered and started: http://127.0.0.1:$port"
