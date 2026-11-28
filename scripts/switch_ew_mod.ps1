<#
.SYNOPSIS
    Backup, restore, and switch Noita Entangled Worlds (quant.ew) between
    OG upstream (IntQuant/noita_entangled_worlds) and fork (localh0st-/noita_entangled_worlds).

.DESCRIPTION
    Run with no arguments (or via switch_ew_mod.bat) to open the Windows GUI.
    Or run from PowerShell CLI:
      .\switch_ew_mod.ps1 -Mode og        # Roll back mod to latest OG (IntQuant)
      .\switch_ew_mod.ps1 -Mode fork      # Switch mod to latest fork (localh0st-)
      .\switch_ew_mod.ps1 -Mode backup    # Back up current mods\quant.ew
      .\switch_ew_mod.ps1 -Mode restore   # Restore most recent backup (or -BackupFile <zip>)
      .\switch_ew_mod.ps1 -Mode status    # Print detected Noita path and installed mod info
#>
[CmdletBinding()]
param(
    [ValidateSet("gui", "og", "fork", "backup", "restore", "status")]
    [string]$Mode = "gui",
    [string]$NoitaDir = "",
    [string]$Tag = "latest",
    [string]$BackupFile = "",
    [switch]$NoAutoBackup
)

Set-StrictMode -Version Latest
$ErrorActionPreference = "Stop"

[Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12
Add-Type -AssemblyName System.IO.Compression
Add-Type -AssemblyName System.IO.Compression.FileSystem

$OG_REPO   = "IntQuant/noita_entangled_worlds"
$FORK_REPO = "localh0st-/noita_entangled_worlds"

$AppDataRoot = Join-Path $env:APPDATA "quant\entangledworlds"
$BackupRoot  = Join-Path $AppDataRoot "mod_backups"
$SavedPathFile = Join-Path $AppDataRoot "switcher_noita_dir.txt"

function Ensure-Dirs {
    if (-not (Test-Path -LiteralPath $BackupRoot)) {
        New-Item -ItemType Directory -Path $BackupRoot -Force | Out-Null
    }
}

function Test-NoitaDir([string]$Dir) {
    if ([string]::IsNullOrWhiteSpace($Dir)) { return $false }
    return (Test-Path -LiteralPath (Join-Path $Dir "noita.exe"))
}

function Find-NoitaDir([string]$ExplicitDir) {
    if (Test-NoitaDir $ExplicitDir) {
        return (Resolve-Path -LiteralPath $ExplicitDir).Path
    }

    # 1. Previously saved path from this switcher
    if (Test-Path -LiteralPath $SavedPathFile) {
        $saved = (Get-Content -LiteralPath $SavedPathFile -Raw).Trim()
        if (Test-NoitaDir $saved) { return $saved }
    }

    # 2. Read noita_exe from noita_proxy's proxy.ron
    $ronCandidates = @(
        (Join-Path $AppDataRoot "config\proxy.ron"),
        (Join-Path $AppDataRoot "proxy.ron"),
        (Join-Path $env:LOCALAPPDATA "quant\entangledworlds\config\proxy.ron"),
        (Join-Path $PSScriptRoot "proxy.ron")
    )
    foreach ($ronPath in $ronCandidates) {
        if (Test-Path -LiteralPath $ronPath) {
            $ron = Get-Content -LiteralPath $ronPath -Raw
            if ($ron -match 'noita_exe:\s*Some\("((?:[^"\\]|\\.)+)"\)') {
                $exePath = $Matches[1] -replace '\\\\', '\'
                $parent = Split-Path -Path $exePath -Parent
                if (Test-NoitaDir $parent) { return $parent }
            }
        }
    }

    # 3. Steam registry + libraryfolders.vdf
    $steamRoots = New-Object System.Collections.Generic.List[string]
    foreach ($reg in @(
        @{ Path = "HKCU:\Software\Valve\Steam"; Name = "SteamPath" },
        @{ Path = "HKLM:\SOFTWARE\WOW6432Node\Valve\Steam"; Name = "InstallPath" },
        @{ Path = "HKLM:\SOFTWARE\Valve\Steam"; Name = "InstallPath" }
    )) {
        try {
            if (Test-Path -LiteralPath $reg.Path) {
                $val = (Get-ItemProperty -LiteralPath $reg.Path -ErrorAction SilentlyContinue).$($reg.Name)
                if (-not [string]::IsNullOrWhiteSpace($val)) {
                    $steamRoots.Add(($val -replace '/', '\'))
                }
            }
        } catch {}
    }
    $steamRoots.Add("C:\Program Files (x86)\Steam")
    $steamRoots.Add("C:\Program Files\Steam")

    foreach ($steam in $steamRoots) {
        $direct = Join-Path $steam "steamapps\common\Noita"
        if (Test-NoitaDir $direct) { return $direct }

        $vdf = Join-Path $steam "steamapps\libraryfolders.vdf"
        if (Test-Path -LiteralPath $vdf) {
            $vdfText = Get-Content -LiteralPath $vdf -Raw
            $libMatches = [regex]::Matches($vdfText, '"path"\s+"([^"]+)"')
            foreach ($m in $libMatches) {
                $libPath = $m.Groups[1].Value -replace '\\\\', '\'
                $candidate = Join-Path $libPath "steamapps\common\Noita"
                if (Test-NoitaDir $candidate) { return $candidate }
            }
        }
    }

    return ""
}

function Save-NoitaDir([string]$Dir) {
    if (Test-NoitaDir $Dir) {
        Ensure-Dirs
        Set-Content -LiteralPath $SavedPathFile -Value $Dir -NoNewline -Encoding UTF8
    }
}

function Get-ModDir([string]$Dir) {
    return (Join-Path $Dir "mods\quant.ew")
}

function Get-InstalledModInfo([string]$Dir) {
    $result = [PSCustomObject]@{
        Installed = $false
        Version   = "none"
        Source    = "Not installed"
        TagSlug   = "unknown"
        ModDir    = ""
    }
    if (-not (Test-NoitaDir $Dir)) { return $result }

    $modDir = Get-ModDir $Dir
    $result.ModDir = $modDir
    if (-not (Test-Path -LiteralPath (Join-Path $modDir "init.lua"))) {
        return $result
    }
    $result.Installed = $true

    $verFile = Join-Path $modDir "files\version.lua"
    if (Test-Path -LiteralPath $verFile) {
        $verText = Get-Content -LiteralPath $verFile -Raw
        if ($verText -match 'return\s+"([^"]+)"') {
            $result.Version = "v" + $Matches[1]
        }
    }

    $markerFile = Join-Path $modDir ".ew_source"
    if (Test-Path -LiteralPath $markerFile) {
        $marker = (Get-Content -LiteralPath $markerFile -Raw).Trim()
        $result.Source = $marker
        if ($marker -like "*OG*" -or $marker -like "*IntQuant*") {
            $result.TagSlug = "og"
        } elseif ($marker -like "*Fork*" -or $marker -like "*localh0st*") {
            $result.TagSlug = "fork"
        } else {
            $result.TagSlug = "custom"
        }
        return $result
    }

    # Heuristic if installed by noita_proxy directly (no .ew_source marker)
    $wsFile = Join-Path $modDir "files\system\world_sync\world_sync.lua"
    if (Test-Path -LiteralPath $wsFile) {
        $wsText = Get-Content -LiteralPath $wsFile -Raw
        if ($wsText -match 'world_ack') {
            $result.Source  = "My Fork (localh0st-)"
            $result.TagSlug = "fork"
        } else {
            $result.Source  = "OG Upstream (IntQuant)"
            $result.TagSlug = "og"
        }
    } else {
        $result.Source  = "Unknown / Custom"
        $result.TagSlug = "custom"
    }
    return $result
}

function Assert-NoitaNotRunning {
    $procs = @(Get-Process -Name "noita" -ErrorAction SilentlyContinue)
    if ($procs.Count -gt 0) {
        throw "Noita (noita.exe) is currently running. Please close Noita first so ewext.dll is not locked."
    }
}

function Get-Backups {
    Ensure-Dirs
    return @(Get-ChildItem -LiteralPath $BackupRoot -Filter "*.zip" -File | Sort-Object LastWriteTime -Descending)
}

function Backup-CurrentMod([string]$Dir, [string]$Label = "") {
    if (-not (Test-NoitaDir $Dir)) {
        throw "Valid Noita directory not set (noita.exe not found)."
    }
    $info = Get-InstalledModInfo $Dir
    if (-not $info.Installed) {
        throw "mods\quant.ew is not currently installed; nothing to back up."
    }
    Ensure-Dirs
    $stamp = Get-Date -Format "yyyy-MM-dd_HH-mm-ss"
    $verPart = ($info.Version -replace '[^a-zA-Z0-9._-]', '')
    $slugPart = if ([string]::IsNullOrWhiteSpace($Label)) { $info.TagSlug } else { ($Label -replace '[^a-zA-Z0-9._-]', '') }
    $fileName = "quant.ew_${verPart}_${slugPart}_${stamp}.zip"
    $destZip = Join-Path $BackupRoot $fileName
    if (Test-Path -LiteralPath $destZip) {
        Remove-Item -LiteralPath $destZip -Force
    }
    [System.IO.Compression.ZipFile]::CreateFromDirectory($info.ModDir, $destZip)
    return $destZip
}

function Install-ModZip([string]$Dir, [string]$ZipPath, [string]$SourceLabel) {
    if (-not (Test-NoitaDir $Dir)) {
        throw "Valid Noita directory not set (noita.exe not found)."
    }
    if (-not (Test-Path -LiteralPath $ZipPath)) {
        throw "Archive not found: $ZipPath"
    }
    Assert-NoitaNotRunning

    $modsRoot = Join-Path $Dir "mods"
    if (-not (Test-Path -LiteralPath $modsRoot)) {
        New-Item -ItemType Directory -Path $modsRoot -Force | Out-Null
    }
    $targetModDir = Join-Path $modsRoot "quant.ew"
    $stagingRoot  = Join-Path $modsRoot ".quant.ew.staging_$PID"
    $oldBackupDir = Join-Path $modsRoot ".quant.ew.old_$PID"

    if (Test-Path -LiteralPath $stagingRoot) {
        Remove-Item -LiteralPath $stagingRoot -Recurse -Force
    }
    if (Test-Path -LiteralPath $oldBackupDir) {
        Remove-Item -LiteralPath $oldBackupDir -Recurse -Force
    }

    try {
        [System.IO.Compression.ZipFile]::ExtractToDirectory($ZipPath, $stagingRoot)

        $installSource = $stagingRoot
        if (-not (Test-Path -LiteralPath (Join-Path $installSource "init.lua"))) {
            $subDirs = @(Get-ChildItem -LiteralPath $stagingRoot -Directory)
            if ($subDirs.Count -eq 1 -and (Test-Path -LiteralPath (Join-Path $subDirs[0].FullName "init.lua"))) {
                $installSource = $subDirs[0].FullName
            } else {
                throw "Archive does not appear to be a valid quant.ew mod (init.lua missing)."
            }
        }

        if (-not [string]::IsNullOrWhiteSpace($SourceLabel)) {
            Set-Content -LiteralPath (Join-Path $installSource ".ew_source") -Value $SourceLabel -NoNewline -Encoding UTF8
        }

        $hadExisting = Test-Path -LiteralPath $targetModDir
        if ($hadExisting) {
            Move-Item -LiteralPath $targetModDir -Destination $oldBackupDir
        }
        try {
            Move-Item -LiteralPath $installSource -Destination $targetModDir
        } catch {
            if ($hadExisting -and (Test-Path -LiteralPath $oldBackupDir) -and -not (Test-Path -LiteralPath $targetModDir)) {
                Move-Item -LiteralPath $oldBackupDir -Destination $targetModDir
            }
            throw
        }

        if (Test-Path -LiteralPath $oldBackupDir) {
            Remove-Item -LiteralPath $oldBackupDir -Recurse -Force
        }
    } finally {
        if (Test-Path -LiteralPath $stagingRoot) {
            Remove-Item -LiteralPath $stagingRoot -Recurse -Force -ErrorAction SilentlyContinue
        }
    }
}

function Switch-FromGitHub([string]$Dir, [string]$Repo, [string]$FriendlyName, [string]$ReleaseTag = "latest", [bool]$DoAutoBackup = $true) {
    if (-not (Test-NoitaDir $Dir)) {
        throw "Valid Noita directory not set (noita.exe not found)."
    }
    Assert-NoitaNotRunning

    $apiUrl = if ($ReleaseTag -eq "latest") {
        "https://api.github.com/repos/$Repo/releases/latest"
    } else {
        "https://api.github.com/repos/$Repo/releases/tags/$ReleaseTag"
    }

    $headers = @{
        "User-Agent"           = "ew-mod-switcher"
        "Accept"               = "application/vnd.github+json"
        "X-GitHub-Api-Version" = "2022-11-28"
    }

    $prevProgress = $ProgressPreference
    $tmpZip = Join-Path ([System.IO.Path]::GetTempPath()) "ew_mod_download_$PID.zip"
    try {
        $ProgressPreference = "SilentlyContinue"
        $release = Invoke-RestMethod -Uri $apiUrl -Headers $headers -Method Get
        $resolvedTag = [string]$release.tag_name
        $assets = @($release.assets | Where-Object { $_.name -eq "quant.ew.zip" })
        if ($assets.Count -eq 0) {
            throw "Release $resolvedTag in $Repo does not have a quant.ew.zip asset."
        }
        $downloadUrl = [string]$assets[0].browser_download_url
        if (Test-Path -LiteralPath $tmpZip) {
            Remove-Item -LiteralPath $tmpZip -Force
        }
        Invoke-WebRequest -Uri $downloadUrl -Headers @{ "User-Agent" = "ew-mod-switcher" } -OutFile $tmpZip

        $backupCreated = ""
        $cur = Get-InstalledModInfo $Dir
        if ($DoAutoBackup -and $cur.Installed) {
            $backupCreated = Backup-CurrentMod -Dir $Dir
        }

        Install-ModZip -Dir $Dir -ZipPath $tmpZip -SourceLabel "$FriendlyName ($resolvedTag)"
        return [PSCustomObject]@{
            Tag    = $resolvedTag
            Backup = $backupCreated
        }
    } finally {
        $ProgressPreference = $prevProgress
        if (Test-Path -LiteralPath $tmpZip) {
            Remove-Item -LiteralPath $tmpZip -Force -ErrorAction SilentlyContinue
        }
    }
}

# ---------------- CLI Mode ----------------
if ($Mode -ne "gui") {
    $resolvedDir = Find-NoitaDir $NoitaDir
    if (-not (Test-NoitaDir $resolvedDir)) {
        throw "Could not auto-detect Noita install folder. Pass -NoitaDir 'C:\...\Noita'."
    }
    Save-NoitaDir $resolvedDir

    switch ($Mode) {
        "status" {
            $info = Get-InstalledModInfo $resolvedDir
            Write-Host "Noita folder : $resolvedDir"
            Write-Host "Mod folder   : $($info.ModDir)"
            Write-Host "Installed    : $($info.Installed)"
            Write-Host "Version      : $($info.Version)"
            Write-Host "Source       : $($info.Source)"
            Write-Host "Backups dir  : $BackupRoot"
        }
        "backup" {
            $zip = Backup-CurrentMod -Dir $resolvedDir
            Write-Host "Backed up current mod to: $zip"
        }
        "restore" {
            $targetZip = $BackupFile
            if ([string]::IsNullOrWhiteSpace($targetZip)) {
                $all = @(Get-Backups)
                if ($all.Count -eq 0) {
                    throw "No backups found in $BackupRoot"
                }
                $targetZip = $all[0].FullName
            }
            $leaf = Split-Path -Path $targetZip -Leaf
            Install-ModZip -Dir $resolvedDir -ZipPath $targetZip -SourceLabel ""
            Write-Host "Restored mod from backup: $leaf"
        }
        "og" {
            $res = Switch-FromGitHub -Dir $resolvedDir -Repo $OG_REPO -FriendlyName "OG Upstream - IntQuant" -ReleaseTag $Tag -DoAutoBackup (-not $NoAutoBackup)
            if ($res.Backup) { Write-Host "Auto-backup saved: $($res.Backup)" }
            Write-Host "Installed OG Upstream ($($res.Tag)) into $resolvedDir\mods\quant.ew"
            Write-Host "Remember to launch your OG noita_proxy.exe when playing OG!"
        }
        "fork" {
            $res = Switch-FromGitHub -Dir $resolvedDir -Repo $FORK_REPO -FriendlyName "My Fork - localh0st-" -ReleaseTag $Tag -DoAutoBackup (-not $NoAutoBackup)
            if ($res.Backup) { Write-Host "Auto-backup saved: $($res.Backup)" }
            Write-Host "Installed My Fork ($($res.Tag)) into $resolvedDir\mods\quant.ew"
            Write-Host "Remember to launch your Fork noita_proxy.exe when playing your fork!"
        }
    }
    exit 0
}

# ---------------- Windows Forms GUI Mode ----------------
Add-Type -AssemblyName System.Windows.Forms
Add-Type -AssemblyName System.Drawing
[System.Windows.Forms.Application]::EnableVisualStyles()

$script:NoitaPath = Find-NoitaDir $NoitaDir
Ensure-Dirs

$form = New-Object System.Windows.Forms.Form
$form.Text = "Noita Entangled Worlds - Mod Switcher & Backup"
$form.ClientSize = New-Object System.Drawing.Size(590, 455)
$form.FormBorderStyle = [System.Windows.Forms.FormBorderStyle]::FixedDialog
$form.MaximizeBox = $false
$form.StartPosition = [System.Windows.Forms.FormStartPosition]::CenterScreen
$form.Font = New-Object System.Drawing.Font("Segoe UI", 9)

# 1. Noita Directory Group
$grpPath = New-Object System.Windows.Forms.GroupBox
$grpPath.Text = "Noita Installation"
$grpPath.Location = New-Object System.Drawing.Point(12, 10)
$grpPath.Size = New-Object System.Drawing.Size(566, 64)
$form.Controls.Add($grpPath)

$txtPath = New-Object System.Windows.Forms.TextBox
$txtPath.Location = New-Object System.Drawing.Point(12, 25)
$txtPath.Size = New-Object System.Drawing.Size(366, 24)
$txtPath.ReadOnly = $true
$txtPath.Text = $script:NoitaPath
$grpPath.Controls.Add($txtPath)

$btnBrowse = New-Object System.Windows.Forms.Button
$btnBrowse.Text = "Browse..."
$btnBrowse.Location = New-Object System.Drawing.Point(386, 23)
$btnBrowse.Size = New-Object System.Drawing.Size(82, 27)
$grpPath.Controls.Add($btnBrowse)

$btnOpenMod = New-Object System.Windows.Forms.Button
$btnOpenMod.Text = "Mod Folder"
$btnOpenMod.Location = New-Object System.Drawing.Point(474, 23)
$btnOpenMod.Size = New-Object System.Drawing.Size(80, 27)
$grpPath.Controls.Add($btnOpenMod)

# 2. Installed Mod Status Group
$grpCur = New-Object System.Windows.Forms.GroupBox
$grpCur.Text = "Currently Installed Mod (mods\quant.ew)"
$grpCur.Location = New-Object System.Drawing.Point(12, 82)
$grpCur.Size = New-Object System.Drawing.Size(566, 62)
$form.Controls.Add($grpCur)

$lblCurrent = New-Object System.Windows.Forms.Label
$lblCurrent.Location = New-Object System.Drawing.Point(14, 24)
$lblCurrent.Size = New-Object System.Drawing.Size(538, 26)
$lblCurrent.Font = New-Object System.Drawing.Font("Segoe UI Semibold", 10)
$grpCur.Controls.Add($lblCurrent)

# 3. Switch / Roll Back Group
$grpSwitch = New-Object System.Windows.Forms.GroupBox
$grpSwitch.Text = "Switch Active Mod (Downloads quant.ew.zip from GitHub)"
$grpSwitch.Location = New-Object System.Drawing.Point(12, 152)
$grpSwitch.Size = New-Object System.Drawing.Size(566, 102)
$form.Controls.Add($grpSwitch)

$chkAutoBackup = New-Object System.Windows.Forms.CheckBox
$chkAutoBackup.Text = "Automatically back up current mod before switching"
$chkAutoBackup.Checked = (-not $NoAutoBackup)
$chkAutoBackup.Location = New-Object System.Drawing.Point(14, 22)
$chkAutoBackup.Size = New-Object System.Drawing.Size(420, 22)
$grpSwitch.Controls.Add($chkAutoBackup)

$btnOG = New-Object System.Windows.Forms.Button
$btnOG.Text = "Roll Back to OG (IntQuant Latest)"
$btnOG.Location = New-Object System.Drawing.Point(14, 50)
$btnOG.Size = New-Object System.Drawing.Size(262, 36)
$grpSwitch.Controls.Add($btnOG)

$btnFork = New-Object System.Windows.Forms.Button
$btnFork.Text = "Switch to My Fork (localh0st- Latest)"
$btnFork.Location = New-Object System.Drawing.Point(290, 50)
$btnFork.Size = New-Object System.Drawing.Size(262, 36)
$grpSwitch.Controls.Add($btnFork)

# 4. Backups Group
$grpBackups = New-Object System.Windows.Forms.GroupBox
$grpBackups.Text = "Local Backups"
$grpBackups.Location = New-Object System.Drawing.Point(12, 262)
$grpBackups.Size = New-Object System.Drawing.Size(566, 152)
$form.Controls.Add($grpBackups)

$lstBackups = New-Object System.Windows.Forms.ListBox
$lstBackups.Location = New-Object System.Drawing.Point(14, 24)
$lstBackups.Size = New-Object System.Drawing.Size(376, 114)
$grpBackups.Controls.Add($lstBackups)

$btnBackupNow = New-Object System.Windows.Forms.Button
$btnBackupNow.Text = "Backup Current"
$btnBackupNow.Location = New-Object System.Drawing.Point(400, 24)
$btnBackupNow.Size = New-Object System.Drawing.Size(152, 28)
$grpBackups.Controls.Add($btnBackupNow)

$btnRestore = New-Object System.Windows.Forms.Button
$btnRestore.Text = "Restore Selected"
$btnRestore.Location = New-Object System.Drawing.Point(400, 58)
$btnRestore.Size = New-Object System.Drawing.Size(152, 28)
$grpBackups.Controls.Add($btnRestore)

$btnDeleteBackup = New-Object System.Windows.Forms.Button
$btnDeleteBackup.Text = "Delete Selected"
$btnDeleteBackup.Location = New-Object System.Drawing.Point(400, 92)
$btnDeleteBackup.Size = New-Object System.Drawing.Size(152, 24)
$grpBackups.Controls.Add($btnDeleteBackup)

$btnOpenBackups = New-Object System.Windows.Forms.Button
$btnOpenBackups.Text = "Open Backups Folder"
$btnOpenBackups.Location = New-Object System.Drawing.Point(400, 120)
$btnOpenBackups.Size = New-Object System.Drawing.Size(152, 24)
$grpBackups.Controls.Add($btnOpenBackups)

# 5. Status Label
$lblStatus = New-Object System.Windows.Forms.Label
$lblStatus.Location = New-Object System.Drawing.Point(14, 422)
$lblStatus.Size = New-Object System.Drawing.Size(562, 24)
$lblStatus.Text = "Ready. Remember to launch the matching noita_proxy.exe folder for OG vs Fork."
$form.Controls.Add($lblStatus)

function Set-Status([string]$Msg, [bool]$IsError = $false) {
    $lblStatus.ForeColor = if ($IsError) { [System.Drawing.Color]::Firebrick } else { [System.Drawing.SystemColors]::ControlText }
    $lblStatus.Text = $Msg
    [System.Windows.Forms.Application]::DoEvents()
}

function Refresh-UI {
    $txtPath.Text = $script:NoitaPath
    if (-not (Test-NoitaDir $script:NoitaPath)) {
        $lblCurrent.Text = "Noita folder not found - click Browse... and select noita.exe"
        $lblCurrent.ForeColor = [System.Drawing.Color]::Firebrick
    } else {
        $info = Get-InstalledModInfo $script:NoitaPath
        if ($info.Installed) {
            $lblCurrent.Text = "$($info.Version)   |   $($info.Source)"
            $lblCurrent.ForeColor = [System.Drawing.Color]::DarkGreen
        } else {
            $lblCurrent.Text = "Not installed (mods\quant.ew missing)"
            $lblCurrent.ForeColor = [System.Drawing.Color]::DarkGoldenrod
        }
    }

    $lstBackups.Items.Clear()
    foreach ($b in @(Get-Backups)) {
        [void]$lstBackups.Items.Add($b.Name)
    }
    if ($lstBackups.Items.Count -gt 0) {
        $lstBackups.SelectedIndex = 0
    }
}

function Run-Busy([scriptblock]$Work) {
    $form.UseWaitCursor = $true
    foreach ($ctrl in @($btnOG, $btnFork, $btnBackupNow, $btnRestore, $btnDeleteBackup, $btnBrowse)) {
        $ctrl.Enabled = $false
    }
    [System.Windows.Forms.Application]::DoEvents()
    try {
        & $Work
    } catch {
        $errMsg = $_.Exception.Message
        Set-Status "Error: $errMsg" $true
        [System.Windows.Forms.MessageBox]::Show(
            $errMsg,
            "Mod Switcher Error",
            [System.Windows.Forms.MessageBoxButtons]::OK,
            [System.Windows.Forms.MessageBoxIcon]::Error
        ) | Out-Null
    } finally {
        foreach ($ctrl in @($btnOG, $btnFork, $btnBackupNow, $btnRestore, $btnDeleteBackup, $btnBrowse)) {
            $ctrl.Enabled = $true
        }
        $form.UseWaitCursor = $false
        Refresh-UI
    }
}

$btnBrowse.Add_Click({
    $dlg = New-Object System.Windows.Forms.OpenFileDialog
    $dlg.Title = "Select noita.exe"
    $dlg.Filter = "noita.exe|noita.exe|Executables (*.exe)|*.exe"
    if (Test-NoitaDir $script:NoitaPath) {
        $dlg.InitialDirectory = $script:NoitaPath
    }
    if ($dlg.ShowDialog() -eq [System.Windows.Forms.DialogResult]::OK) {
        $chosenDir = Split-Path -Path $dlg.FileName -Parent
        if (Test-NoitaDir $chosenDir) {
            $script:NoitaPath = $chosenDir
            Save-NoitaDir $chosenDir
            Set-Status "Selected Noita folder: $chosenDir"
            Refresh-UI
        } else {
            Set-Status "Selected folder does not contain noita.exe." $true
        }
    }
})

$btnOpenMod.Add_Click({
    if (Test-NoitaDir $script:NoitaPath) {
        $modsDir = Join-Path $script:NoitaPath "mods"
        $modDir  = Get-ModDir $script:NoitaPath
        $toOpen  = if (Test-Path -LiteralPath $modDir) { $modDir } else { $modsDir }
        if (Test-Path -LiteralPath $toOpen) {
            Start-Process explorer.exe -ArgumentList "`"$toOpen`""
        }
    }
})

$btnOpenBackups.Add_Click({
    Ensure-Dirs
    Start-Process explorer.exe -ArgumentList "`"$BackupRoot`""
})

$btnBackupNow.Add_Click({
    Run-Busy {
        Set-Status "Backing up current mods\quant.ew..."
        $zip = Backup-CurrentMod -Dir $script:NoitaPath
        $leaf = Split-Path -Path $zip -Leaf
        Set-Status "Saved backup: $leaf"
    }
})

$btnRestore.Add_Click({
    if ($null -eq $lstBackups.SelectedItem) {
        Set-Status "Select a backup from the list first." $true
        return
    }
    $selectedName = [string]$lstBackups.SelectedItem
    $zipPath = Join-Path $BackupRoot $selectedName
    Run-Busy {
        Set-Status "Restoring $selectedName..."
        Install-ModZip -Dir $script:NoitaPath -ZipPath $zipPath -SourceLabel ""
        Set-Status "Restored backup: $selectedName"
    }
})

$btnDeleteBackup.Add_Click({
    if ($null -eq $lstBackups.SelectedItem) {
        Set-Status "Select a backup from the list first." $true
        return
    }
    $selectedName = [string]$lstBackups.SelectedItem
    $zipPath = Join-Path $BackupRoot $selectedName
    $confirm = [System.Windows.Forms.MessageBox]::Show(
        "Delete backup '$selectedName'?",
        "Confirm Delete",
        [System.Windows.Forms.MessageBoxButtons]::YesNo,
        [System.Windows.Forms.MessageBoxIcon]::Question
    )
    if ($confirm -eq [System.Windows.Forms.DialogResult]::Yes) {
        if (Test-Path -LiteralPath $zipPath) {
            Remove-Item -LiteralPath $zipPath -Force
        }
        Set-Status "Deleted backup: $selectedName"
        Refresh-UI
    }
})

$btnOG.Add_Click({
    Run-Busy {
        Set-Status "Downloading latest OG mod from $OG_REPO..."
        $res = Switch-FromGitHub -Dir $script:NoitaPath -Repo $OG_REPO -FriendlyName "OG Upstream - IntQuant" -ReleaseTag "latest" -DoAutoBackup $chkAutoBackup.Checked
        Set-Status "Installed OG $($res.Tag). Launch your OG noita_proxy.exe!"
    }
})

$btnFork.Add_Click({
    Run-Busy {
        Set-Status "Downloading latest Fork mod from $FORK_REPO..."
        $res = Switch-FromGitHub -Dir $script:NoitaPath -Repo $FORK_REPO -FriendlyName "My Fork - localh0st-" -ReleaseTag "latest" -DoAutoBackup $chkAutoBackup.Checked
        Set-Status "Installed Fork $($res.Tag). Launch your Fork noita_proxy.exe!"
    }
})

Refresh-UI
[void]$form.ShowDialog()
