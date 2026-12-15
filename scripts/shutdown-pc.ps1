# Shuts the PC down (or restarts it with -Restart) after a delay (default 30 s). Unsaved work
# is lost: Windows force-closes apps when a shutdown has a delay.
# -Cancel aborts a pending shutdown or restart.
param(
    [ValidateRange(10, 3600)][int]$DelaySeconds = 30,
    [switch]$Restart,
    [switch]$Cancel
)

if ($Cancel) {
    shutdown.exe /a
    if ($LASTEXITCODE -ne 0) { 'Nothing cancelled (no shutdown pending?).'; exit 1 }
    'Shutdown cancelled.'
    exit 0
}

$mode = if ($Restart) { '/r' } else { '/s' }
$what = if ($Restart) { 'Restarting' } else { 'Shutting down' }
shutdown.exe $mode /t $DelaySeconds
if ($LASTEXITCODE -ne 0) { "Failed: shutdown.exe returned $LASTEXITCODE."; exit 1 }
"$what in $DelaySeconds s. To abort: shutdown-pc.ps1 -Cancel"
