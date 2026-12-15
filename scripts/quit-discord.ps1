# Quits Discord completely, including the tray process.
# Force-kills on purpose: closing the window only hides Discord to the tray.
# -DryRun lists what would be killed.
param([switch]$DryRun)

$procs = @(Get-Process -Name Discord -ErrorAction SilentlyContinue)
if (-not $procs) { 'Discord is not running.'; exit 0 }
if ($DryRun) { "Would kill $($procs.Count) Discord processes."; exit 0 }

$procs | Stop-Process -Force -ErrorAction SilentlyContinue
Start-Sleep -Seconds 2

$left = @(Get-Process -Name Discord -ErrorAction SilentlyContinue)
if ($left) { "Failed: $($left.Count) Discord processes still running."; exit 1 }
'Discord quit.'
