<#
.SYNOPSIS
  Reverses what windows-setup.ps1 changed, and only that: it compares the machine with
  C:\ProgramData\plotkeeper-lab\before.json. Run in an elevated PowerShell. `-WhatIf` prints the plan and changes nothing.
  A user, distro, capability or firewall rule that was there before the setup is never removed.
  Writes after.json, prints any difference from before.json, and removes C:\ProgramData\plotkeeper-lab last,
  and only when there is no difference.
#>
#Requires -RunAsAdministrator
[CmdletBinding(SupportsShouldProcess)]
param()

$ErrorActionPreference = 'Stop'
$LabDir = 'C:\ProgramData\plotkeeper-lab'
$Before = Join-Path $LabDir 'before.json'
$Cap = 'OpenSSH.Server~~~~0.0.1.0'
$LabRule = 'plotkeeper-lab-sshd'
$Features = 'Microsoft-Windows-Subsystem-Linux', 'VirtualMachinePlatform'
$changed = 0
# Loading these modules under -WhatIf would print a line per alias they define.
$wi = $WhatIfPreference; $WhatIfPreference = $false
Import-Module Dism, NetSecurity, CimCmdlets -ErrorAction SilentlyContinue
$WhatIfPreference = $wi
if (-not (Test-Path $Before)) { throw "$Before is missing: nothing to reverse." }
$b = Get-Content $Before -Raw | ConvertFrom-Json

# Same function as in windows-cleanup.ps1 (each script stands alone, so Daniel copies two files).
function Get-LabState {
    $svc = Get-CimInstance Win32_Service -Filter "Name='sshd'"
    $rule = Get-NetFirewallRule -Name 'OpenSSH-Server-In-TCP' -ErrorAction SilentlyContinue
    $feat = [ordered]@{}
    foreach ($f in $Features) { $feat[$f] = [string](Get-WindowsOptionalFeature -Online -FeatureName $f).State }
    $distros = @()
    if ($feat['Microsoft-Windows-Subsystem-Linux'] -eq 'Enabled' -and (Get-Command wsl.exe -ErrorAction SilentlyContinue)) {
        $out = (& wsl.exe -l -q 2>$null) -join "`n"
        if ($LASTEXITCODE -eq 0) { $distros = @(($out -replace "`0", '') -split "`n" | ForEach-Object { $_.Trim() } | Where-Object { $_ }) }
    }
    $ac = (powercfg /q SCHEME_CURRENT SUB_SLEEP STANDBYIDLE | Select-String 'Current AC Power Setting Index:\s*0x([0-9a-f]+)')
    [ordered]@{
        opensshCapability = [string](Get-WindowsCapability -Online -Name $Cap).State
        sshdService       = if ($svc) { [ordered]@{ startMode = $svc.StartMode; state = $svc.State } } else { $null }
        sshdFirewallRule  = if ($rule) { [ordered]@{ enabled = [string]$rule.Enabled; profile = [string]$rule.Profile } } else { $null }
        labFirewallRule   = [bool](Get-NetFirewallRule -Name $LabRule -ErrorAction SilentlyContinue)
        defaultShell      = (Get-ItemProperty 'HKLM:\SOFTWARE\OpenSSH' -Name DefaultShell -ErrorAction SilentlyContinue).DefaultShell
        wslFeatures       = $feat
        wslDistros        = $distros
        acSleepSeconds    = if ($ac) { [Convert]::ToInt32($ac.Matches[0].Groups[1].Value, 16) } else { $null }
        localUsers        = @((Get-LocalUser).Name | Sort-Object)
    }
}

function Step($what, [scriptblock]$do) {
    if ($PSCmdlet.ShouldProcess($what, 'lab')) { & $do }
    $script:changed++
}

$now = Get-LabState
$restart = $false

# pklab only if it was not there before; its profile goes with it, and so do the distros installed in it.
if (@($b.localUsers) -notcontains 'pklab' -and $now.localUsers -contains 'pklab') {
    Step 'remove user pklab and its profile' {
        $sid = (Get-LocalUser pklab).SID.Value
        Get-CimInstance Win32_UserProfile -Filter "SID='$sid'" | Remove-CimInstance
        Remove-LocalUser pklab
    }
}

# WSL features that were off before.
$off = @($Features | Where-Object { [string]$b.wslFeatures.$_ -ne 'Enabled' -and $now.wslFeatures[$_] -eq 'Enabled' })
if ($off) {
    Step "remove the WSL package (wsl --uninstall) and disable $($off -join ', ')" { if (Get-Command wsl.exe -ErrorAction SilentlyContinue) { & wsl.exe --uninstall }; foreach ($f in $off) { Disable-WindowsOptionalFeature -Online -FeatureName $f -NoRestart | Out-Null }; $script:restart = $true }
}

# AC sleep back to what it was.
if ($null -ne $b.acSleepSeconds -and $now.acSleepSeconds -ne $b.acSleepSeconds) {
    Step "restore AC sleep to $($b.acSleepSeconds) s" { powercfg /setacvalueindex SCHEME_CURRENT SUB_SLEEP STANDBYIDLE $b.acSleepSeconds; powercfg /setactive SCHEME_CURRENT }
}

# sshd's DefaultShell.
if ($now.defaultShell -ne $b.defaultShell) {
    Step 'restore sshd DefaultShell' {
        if ($b.defaultShell) { Set-ItemProperty 'HKLM:\SOFTWARE\OpenSSH' -Name DefaultShell -Value $b.defaultShell }
        else { Remove-ItemProperty 'HKLM:\SOFTWARE\OpenSSH' -Name DefaultShell -ErrorAction SilentlyContinue }
    }
}

# Firewall: our own rule goes; a rule that was there keeps its old profile.
if ($now.labFirewallRule -and -not $b.labFirewallRule) { Step "remove firewall rule $LabRule" { Remove-NetFirewallRule -Name $LabRule } }
if ($b.sshdFirewallRule -and $now.sshdFirewallRule -and ($now.sshdFirewallRule.profile -ne $b.sshdFirewallRule.profile -or $now.sshdFirewallRule.enabled -ne $b.sshdFirewallRule.enabled)) {
    Step 'restore the sshd firewall rule' {
        Set-NetFirewallRule -Name 'OpenSSH-Server-In-TCP' -Profile $b.sshdFirewallRule.profile -Enabled $b.sshdFirewallRule.enabled
    }
}

# sshd: back to its old start mode and state, and the capability goes only if it was not installed.
if ($b.opensshCapability -ne 'Installed' -and $now.opensshCapability -eq 'Installed') {
    Step 'stop sshd and remove the OpenSSH Server capability' {
        Stop-Service sshd -ErrorAction SilentlyContinue
        Remove-WindowsCapability -Online -Name $Cap | Out-Null
    }
} elseif ($b.sshdService -and $now.sshdService) {
    if ($now.sshdService.startMode -ne $b.sshdService.startMode) {
        Step "restore sshd start mode ($($b.sshdService.startMode))" {
            Set-Service sshd -StartupType $(if ($b.sshdService.startMode -eq 'Auto') { 'Automatic' } else { $b.sshdService.startMode })
        }
    }
    if ($now.sshdService.state -ne $b.sshdService.state -and $b.sshdService.state -eq 'Stopped') { Step 'stop sshd' { Stop-Service sshd } }
}

if ($changed -eq 0) { Write-Host 'Nothing to reverse: the machine already matches before.json.' }
if ($WhatIfPreference) { Write-Host "Dry run: $changed change(s) planned, none made. $LabDir stays."; return }

$after = Get-LabState
$after | ConvertTo-Json -Depth 5 | Set-Content -Encoding UTF8 (Join-Path $LabDir 'after.json')
$diff = foreach ($k in $after.Keys) {
    $x = ConvertTo-Json $b.$k -Depth 5 -Compress; $y = ConvertTo-Json $after[$k] -Depth 5 -Compress
    if ($x -ne $y) { "  $k : before $x, now $y" }
}
if ($restart) { Write-Host 'WSL features were disabled: restart this PC to finish.' -ForegroundColor Yellow }
if ($diff) { Write-Host "Still different from before.json (kept $LabDir; restart if asked, then run this again):"; $diff | Write-Host; exit 1 }
Write-Host 'The machine matches before.json. Removing the lab folder.'
Remove-Item $LabDir -Recurse -Force
