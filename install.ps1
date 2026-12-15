#Requires -Version 5.1
<#
PC Remote setup for this PC. Safe to re-run (e.g. to change which devices may control the PC).

  powershell -ExecutionPolicy Bypass -File install.ps1
  install.ps1 -Allow "pixel-8,work-laptop"   pick the controlling devices without asking (tailnet host names)
  install.ps1 -Reconfigure                   ask again which devices may control the PC

What it does:
  1. Checks that Tailscale is installed and logged in, and that the tailnet has HTTPS certificates on.
  2. Creates web\config.json from web\config.example.json (first run) and fills in this PC's tailnet name.
  3. Asks which of your tailnet devices may press buttons (allowControl). Every other device can only look.
  4. Registers and starts the "PC Remote" scheduled task (web\install-task.ps1), then opens the page.
Uninstall: web\install-task.ps1 -Remove
#>
param([string]$Allow, [switch]$Reconfigure)

$ErrorActionPreference = 'Stop'
$Web = Join-Path $PSScriptRoot 'web'
$Config = Join-Path $Web 'config.json'

function Say($text, $color = 'Gray') { Write-Host $text -ForegroundColor $color }

# ---- 1. Tailscale ----
$ts = (Get-Command tailscale -ErrorAction SilentlyContinue).Source
if (-not $ts) {
    $guess = Join-Path $env:ProgramFiles 'Tailscale\tailscale.exe'
    if (Test-Path $guess) { $ts = $guess }
}
if (-not $ts) {
    Say "Tailscale isn't installed. Install it from https://tailscale.com/download, log in, then run this again." Yellow
    exit 1
}
$status = & $ts status --json | Out-String | ConvertFrom-Json
if ($status.BackendState -ne 'Running') {
    Say "Tailscale isn't connected (state: $($status.BackendState)). Log in to Tailscale, then run this again." Yellow
    exit 1
}
$host_ = ($status.Self.DNSName).TrimEnd('.')
if (-not $host_) { Say "Tailscale has no MagicDNS name for this PC. Turn on MagicDNS in the Tailscale admin console (DNS page)." Yellow; exit 1 }
if (-not $status.CertDomains) {
    Say "HTTPS certificates are off for your tailnet, so the phone can't reach https://$host_/." Yellow
    Say "Turn on 'HTTPS Certificates' at https://login.tailscale.com/admin/dns, then run this again." Yellow
    exit 1
}
Say "Tailscale: this PC is $host_" Green

# ---- 2. config.json ----
$fresh = -not (Test-Path $Config)
if ($fresh) { Copy-Item (Join-Path $Web 'config.example.json') $Config; Say "Created web\config.json from the template." }
$text = Get-Content $Config -Raw -Encoding UTF8
$cfg = $text | ConvertFrom-Json
# Edit the text in place (ConvertTo-Json in Windows PowerShell would reformat the whole file).
if ($cfg.tailnetHost -ne $host_) {
    $text = [regex]::Replace($text, '"tailnetHost"\s*:\s*"[^"]*"', "`"tailnetHost`": `"$host_`"")
    Say "Set tailnetHost to $host_."
}

# ---- 3. allowControl ----
$peers = @()
if ($status.Peer) {
    $peers = $status.Peer.PSObject.Properties.Value | ForEach-Object {
        [pscustomobject]@{ Name = $_.HostName; Dns = ($_.DNSName).TrimEnd('.'); Os = $_.OS; Ip = @($_.TailscaleIPs | Where-Object { $_ -match '^\d+\.' })[0]; Online = $_.Online }
    } | Where-Object Ip | Sort-Object @{ e = { $_.Os -notin 'android', 'iOS' } }, Name
}
$current = @($cfg.allowControl)
$chosen = $null
if ($Allow) {
    $want = $Allow.Split(',') | ForEach-Object { $_.Trim() } | Where-Object { $_ }
    $chosen = @($peers | Where-Object { $_.Name -in $want -or $_.Dns.Split('.')[0] -in $want })
    $missing = $want | Where-Object { $w = $_; -not ($chosen | Where-Object { $_.Name -eq $w -or $_.Dns.Split('.')[0] -eq $w }) }
    if ($missing) { Say "Not on your tailnet: $($missing -join ', ')" Yellow; exit 1 }
} elseif ($Reconfigure -or $current.Count -eq 0) {
    if (-not $peers) {
        Say "No other devices on your tailnet yet. Install Tailscale on your phone, then run: install.ps1 -Reconfigure" Yellow
    } else {
        Say ""
        Say "Which devices may control this PC (shut down, quit programs, run your buttons)?" White
        Say "All your tailnet devices can see it; only these can press buttons. This PC itself always can."
        for ($i = 0; $i -lt $peers.Count; $i++) {
            $p = $peers[$i]
            $mark = if ($p.Ip -in $current) { ' (allowed now)' } else { '' }
            $on = if ($p.Online) { '' } else { ', offline' }
            Say ("  {0,2}. {1}  [{2}{3}]  {4}{5}" -f ($i + 1), $p.Name, $p.Os, $on, $p.Ip, $mark)
        }
        $answer = Read-Host "Numbers, comma-separated (e.g. 1,3), or Enter for none"
        $chosen = @($answer.Split(',') | ForEach-Object { $_.Trim() } | Where-Object { $_ -match '^\d+$' } |
            ForEach-Object { $n = [int]$_; if ($n -ge 1 -and $n -le $peers.Count) { $peers[$n - 1] } })
    }
}
if ($null -ne $chosen) {
    $ips = @($chosen | ForEach-Object { $_.Ip } | Select-Object -Unique)
    $list = if ($ips) { "[`n    " + (($ips | ForEach-Object { "`"$_`"" }) -join ",`n    ") + "`n  ]" } else { '[]' }
    $text = [regex]::Replace($text, '"allowControl"\s*:\s*\[[^\]]*\]', "`"allowControl`": $list")
    if ($ips) { Say ("Allowed to control: " + (($chosen | ForEach-Object { $_.Name }) -join ', ')) Green }
    else { Say "No device may control the PC yet (view only). Change it later with: install.ps1 -Reconfigure" Yellow }
}
$null = $text | ConvertFrom-Json   # never write a broken file
[IO.File]::WriteAllText($Config, $text, (New-Object Text.UTF8Encoding $false))

# ---- 4. scheduled task ----
& (Join-Path $Web 'install-task.ps1')
$port = (Get-Content $Config -Raw | ConvertFrom-Json).port
if (-not $port) { $port = 7070 }
$up = $false
for ($i = 0; $i -lt 30 -and -not $up; $i++) {
    try { Invoke-RestMethod "http://127.0.0.1:$port/api/state" -TimeoutSec 2 | Out-Null; $up = $true } catch { Start-Sleep -Milliseconds 500 }
}
if (-not $up) { Say "The server didn't answer. See web\logs\server.log." Yellow; exit 1 }

Say ""
Say "PC Remote is running." Green
Say "  On this PC:     http://127.0.0.1:$port"
Say "  On your phone:  https://$host_/   (Tailscale on)"
Say "  Android app:    install the APK from the release, open it, and scan the QR from the page's QR button"
Say "                  with the phone's camera (or type $host_)."
Say "Buttons and apps live in web\config.json; the page picks up changes within seconds."
Start-Process "http://127.0.0.1:$port"
