# Quits Steam cleanly with `steam.exe -shutdown` (lets cloud saves sync), then force-kills
# whatever is left after 30 s. A running game is closed along with Steam.
# -DryRun lists what would be quit.
param([switch]$DryRun)

$names = 'steam', 'steamwebhelper', 'steamservice'
$procs = @(Get-Process -Name $names -ErrorAction SilentlyContinue)
if (-not ($procs | Where-Object Name -eq 'steam')) { 'Steam is not running.'; exit 0 }
if ($DryRun) { "Would quit Steam ($($procs.Count) processes)."; exit 0 }

$exe = (Get-ItemProperty HKCU:\Software\Valve\Steam -ErrorAction SilentlyContinue).SteamExe
if (-not $exe) { $exe = (Get-Process steam | Select-Object -First 1).Path }
& $exe -shutdown

for ($i = 0; $i -lt 30; $i++) {
    Start-Sleep -Seconds 1
    if (-not (Get-Process -Name steam -ErrorAction SilentlyContinue)) { 'Steam quit.'; exit 0 }
}
Get-Process -Name $names -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
Start-Sleep -Seconds 2
if (Get-Process -Name steam -ErrorAction SilentlyContinue) { 'Failed: Steam is still running.'; exit 1 }
'Steam did not close in 30 s; force-quit it.'
