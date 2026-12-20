# Windows lab

Two PowerShell scripts for the x64 Windows 11 PC the trials run on (spec #1287, "Trials and lab"). Home and Pro both work. The Mac side keeps the lab key pair in `~/.config/plotkeeper-lab/` (never `~/.ssh`).

## What Daniel runs

Copy this folder to the PC (USB, or the repository's ZIP), open **PowerShell as administrator** in it, and run:

```powershell
Set-ExecutionPolicy -Scope Process Bypass -Force; .\windows-setup.ps1 -PublicKey '<the line of the `.pub` file the orchestrator gives, from ~/.config/plotkeeper-lab/>'
```

It prints the password of the new user `pklab` once. Restart if it says so (WSL was enabled), log in as `pklab` at the desktop once, and leave it logged in. The orchestrator takes over from there.

When the trials are over, in the same kind of window:

```powershell
Set-ExecutionPolicy -Scope Process Bypass -Force; .\windows-cleanup.ps1
```

Both take `-WhatIf` to print the plan and change nothing. Setup is idempotent: a second run says `Nothing to change`.

## What setup changes

First, `C:\ProgramData\plotkeeper-lab\before.json`: the OpenSSH Server capability and service, the sshd firewall rule, the WSL features and distros, AC sleep, the local users and sshd's `DefaultShell`. It is written once and never overwritten. Then:

- OpenSSH Server installed, automatic, running; inbound TCP 22 on the **Private** network profile only (a network that is not Private gets a warning, its category is left alone); `DefaultShell` is Windows PowerShell.
- `pklab`, a standard user (Users group, not an administrator), with a random password and the lab key in `C:\Users\pklab\.ssh\authorized_keys`.
- `wsl --install --no-distribution` when WSL or VirtualMachinePlatform is off.
- Sleep on AC set to never.

Cleanup undoes only the differences from `before.json`: it never removes a user, capability, firewall rule or distro that was there before. Removing `pklab` deletes its profile, and with it any distro the trials installed in that profile. It writes `after.json`, prints any difference, and removes `C:\ProgramData\plotkeeper-lab` last, and only when nothing differs (a WSL feature that waits for a restart does show as a difference: restart, run cleanup again). When WSL was off before, cleanup also runs `wsl --uninstall` and disables the two WSL features, and asks for a restart; when WSL was already there it touches none of it.

## What the orchestrator does over SSH

`ssh -i ~/.config/plotkeeper-lab/<key> pklab@<pc>` lands in PowerShell as a standard user: commands, `scp` and `sftp` for files. Over SSH `wsl.exe` fails (microsoft/WSL#9231) and there is no desktop, so anything that needs either runs as a scheduled task in `pklab`'s logged-in session, `/it`, and its output is read back from a file:

```powershell
schtasks /create /tn pklab-run /sc once /st 00:00 /it /ru pklab /f /tr "cmd /c wsl --install -d Ubuntu --no-launch > C:\Users\pklab\run.log 2>&1"
schtasks /run /tn pklab-run
# poll until the task is not Running, then read the log
schtasks /query /tn pklab-run /fo list | Select-String Status
Get-Content C:\Users\pklab\run.log
schtasks /delete /tn pklab-run /f
```

`/it` needs `pklab` logged in at the desktop; no password is passed. A standard user may create a task that runs as itself.
