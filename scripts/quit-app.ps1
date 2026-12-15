# Quits any desktop app by process name (without .exe): asks its windows to close, then
# force-kills what is left after -GraceSeconds. Apps that hide to the tray on close
# (Discord, Steam) need -GraceSeconds 0 or their own script.
#   quit-app.ps1 -Name WhatsApp.Root [-GraceSeconds 10] [-DryRun]
#   quit-app.ps1 -Id 123,456 [-GraceSeconds 10] [-DryRun]
# -Id quits exactly those processes (the phone's Processes view uses it, so the same app in another
# user's session is left alone). It is a string of comma-separated ids because `powershell -File`
# passes every argument as a plain string.
param(
    [Parameter(Mandatory, ParameterSetName = 'Name')][string]$Name,
    [Parameter(Mandatory, ParameterSetName = 'Id')][string]$Id,
    [ValidateRange(0, 120)][int]$GraceSeconds = 10,
    [switch]$DryRun
)

if ($Id) {
    $ids = @($Id -split ',' | ForEach-Object { [int]$_.Trim() })
    function Get-Targets { @(Get-Process -Id $ids -ErrorAction SilentlyContinue) }
} else {
    function Get-Targets { @(Get-Process -Name $Name -ErrorAction SilentlyContinue) }
}

$procs = Get-Targets
if ($Id -and $procs) { $Name = $procs[0].ProcessName }
if (-not $procs) { "$(if ($Name) { $Name } else { 'The app' }) is not running."; exit 0 }
if ($DryRun) { "Would quit $($procs.Count) $Name processes."; exit 0 }

$procs | ForEach-Object { [void]$_.CloseMainWindow() }
for ($i = 0; $i -lt $GraceSeconds; $i++) {
    Start-Sleep -Seconds 1
    if (-not (Get-Targets)) { "$Name quit."; exit 0 }
}
Get-Targets | Stop-Process -Force -ErrorAction SilentlyContinue
Start-Sleep -Seconds 2
if (Get-Targets) { "Failed: $Name is still running."; exit 1 }
"$Name quit (force)."
