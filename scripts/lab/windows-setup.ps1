<#
.SYNOPSIS
  Sets up the plotkeeper Windows lab on this PC: OpenSSH Server, a standard user `pklab`, WSL, no sleep on AC.
  Run once, in an elevated PowerShell. Idempotent. `-WhatIf` prints the plan and changes nothing.
  The state before the first change goes to C:\ProgramData\plotkeeper-lab\before.json; windows-cleanup.ps1 reads it.
.EXAMPLE
  .\windows-setup.ps1 -PublicKey 'ssh-ed25519 AAAA... plotkeeper-lab'
#>
#Requires -RunAsAdministrator
[CmdletBinding(SupportsShouldProcess)]
param([Parameter(Mandatory)][string]$PublicKey)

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

if ($PublicKey -notmatch '^ssh-ed25519 [A-Za-z0-9+/=]+( [^\r\n]*)?$') { throw 'PublicKey must be one ssh-ed25519 public key line.' }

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

$state = Get-LabState
if (-not (Test-Path $Before)) {
    if ($state.localUsers -contains 'pklab') { throw 'A user named pklab already exists and is not ours; refusing to touch it.' }
    if ($PSCmdlet.ShouldProcess($Before, 'write the machine state before any change')) {
        New-Item -ItemType Directory -Force $LabDir | Out-Null
        $state | ConvertTo-Json -Depth 5 | Set-Content -Encoding UTF8 $Before
    }
}

# OpenSSH Server, started and automatic.
if ($state.opensshCapability -ne 'Installed') { Step "install $Cap" { Add-WindowsCapability -Online -Name $Cap | Out-Null } }
if (-not $state.sshdService -or $state.sshdService.startMode -ne 'Auto') { Step 'set sshd to start automatically' { Set-Service sshd -StartupType Automatic } }
if (-not $state.sshdService -or $state.sshdService.state -ne 'Running') { Step 'start sshd' { Start-Service sshd } }

# Inbound TCP 22 on the Private network profile only.
$rule = Get-NetFirewallRule -Name 'OpenSSH-Server-In-TCP' -ErrorAction SilentlyContinue
if ($rule) {
    if ([string]$rule.Profile -ne 'Private' -or [string]$rule.Enabled -ne 'True') {
        Step 'limit the sshd firewall rule to the Private profile' { Set-NetFirewallRule -Name 'OpenSSH-Server-In-TCP' -Profile Private -Enabled True }
    }
} elseif (-not (Get-NetFirewallRule -Name $LabRule -ErrorAction SilentlyContinue)) {
    Step "create firewall rule $LabRule (TCP 22, Private)" {
        New-NetFirewallRule -Name $LabRule -DisplayName 'plotkeeper lab sshd' -Direction Inbound -Protocol TCP -LocalPort 22 -Action Allow -Profile Private | Out-Null
    }
}
$bad = Get-NetConnectionProfile | Where-Object NetworkCategory -ne 'Private'
if ($bad) { Write-Warning "Network '$($bad.Name -join ', ')' is not Private, so SSH is closed there. Set it to Private in Settings." }

# sshd runs PowerShell for every login.
$ps = "$env:SystemRoot\System32\WindowsPowerShell\v1.0\powershell.exe"
if ($state.defaultShell -ne $ps) {
    Step 'set sshd DefaultShell to PowerShell' {
        New-Item -Path 'HKLM:\SOFTWARE\OpenSSH' -Force | Out-Null
        New-ItemProperty 'HKLM:\SOFTWARE\OpenSSH' -Name DefaultShell -Value $ps -PropertyType String -Force | Out-Null
    }
}

# pklab: a standard user (Users group only), so its key lives in its own .ssh\authorized_keys.
if ($state.localUsers -notcontains 'pklab') {
    Step 'create the standard user pklab' {
        $bytes = New-Object byte[] 24
        [Security.Cryptography.RandomNumberGenerator]::Create().GetBytes($bytes)
        $alphabet = [char[]]'ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz23456789'
        $pw = (($bytes | ForEach-Object { $alphabet[$_ % $alphabet.Length] }) -join '') + '!'
        $secure = ConvertTo-SecureString $pw -AsPlainText -Force
        New-LocalUser -Name pklab -Password $secure -PasswordNeverExpires -AccountNeverExpires -Description 'plotkeeper lab' | Out-Null
        Add-LocalGroupMember -SID 'S-1-5-32-545' -Member pklab
        # One throwaway logon creates C:\Users\pklab; without it Windows would not own the folder we write into.
        Start-Process cmd.exe -ArgumentList '/c exit' -Credential (New-Object Management.Automation.PSCredential('.\pklab', $secure)) -LoadUserProfile -WorkingDirectory $env:SystemRoot -Wait
        Write-Host "pklab password (shown once, for the desktop login): $pw" -ForegroundColor Yellow
    }
}
$keys = 'C:\Users\pklab\.ssh\authorized_keys'
if (-not (Test-Path $keys) -or -not (Select-String -Path $keys -SimpleMatch -Quiet $PublicKey)) {
    Step "put the lab key in $keys" {
        New-Item -ItemType Directory -Force (Split-Path $keys) | Out-Null
        Set-Content -Path $keys -Value $PublicKey -Encoding ASCII
        icacls (Split-Path $keys) /inheritance:r /grant 'pklab:(OI)(CI)F' /grant 'SYSTEM:(OI)(CI)F' | Out-Null
    }
}

# WSL without a distro; the orchestrator installs one in pklab's session.
$restart = $false
if ($state.wslFeatures.Values | Where-Object { $_ -ne 'Enabled' }) {
    Step 'enable WSL (wsl --install --no-distribution)' { & wsl.exe --install --no-distribution; $script:restart = $true }
}

# Never sleep on AC.
if ($state.acSleepSeconds -ne 0) {
    Step 'set sleep on AC to never' { powercfg /setacvalueindex SCHEME_CURRENT SUB_SLEEP STANDBYIDLE 0; powercfg /setactive SCHEME_CURRENT }
}

if ($changed -eq 0) { Write-Host 'Nothing to change: the lab is already set up.' }
elseif ($WhatIfPreference) { Write-Host "Dry run: $changed change(s) planned, none made." }
else { Write-Host "Done: $changed change(s)." }
if ($restart) { Write-Host 'WSL was enabled: restart this PC once, then tell the orchestrator.' -ForegroundColor Yellow }
