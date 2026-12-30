# What opens a program without being one: this account's shortcuts, startup entries, App Paths and scheduled tasks, as JSON.
# Only reads. Run by pointers.rs before and after an uninstall. Those for all accounts need administrator rights to
# remove and are left out.
$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = [Text.Encoding]::UTF8

function New-Pointer([string]$kind, [string]$place, [string]$opens) {
    if ($opens) { [pscustomobject]@{ kind = $kind; place = $place; opens = [Environment]::ExpandEnvironmentVariables($opens) } }
}

function Get-Shortcuts {
    $shell = New-Object -ComObject WScript.Shell
    # The Start menu's folder holds the Startup folder too.
    $folders = @(@('Desktop', $false), @('StartMenu', $true))
    foreach ($folder in $folders) {
        $path = [Environment]::GetFolderPath($folder[0])
        if (!$path) { continue }
        $files = Get-ChildItem -LiteralPath $path -Filter *.lnk -File -Recurse:$folder[1] -ErrorAction SilentlyContinue
        foreach ($file in $files) { New-Pointer 'shortcut' $file.FullName $shell.CreateShortcut($file.FullName).TargetPath }
    }
}

function Get-StartupEntries {
    $key = [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey('Software\Microsoft\Windows\CurrentVersion\Run')
    if (!$key) { return }
    foreach ($name in $key.GetValueNames()) { New-Pointer 'startup' $name ([string]$key.GetValue($name)) }
}

function Get-AppPaths {
    $list = [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey('Software\Microsoft\Windows\CurrentVersion\App Paths')
    if (!$list) { return }
    foreach ($name in $list.GetSubKeyNames()) { New-Pointer 'appPath' $name ([string]$list.OpenSubKey($name).GetValue('')) }
}

function Get-Tasks($folder) {
    $withHidden = 1
    $startsProgram = 0
    foreach ($task in $folder.GetTasks($withHidden)) {
        # One that does more than open a program still does the rest when that program is gone.
        if (@($task.Definition.Actions).Count -ne 1) { continue }
        foreach ($action in $task.Definition.Actions) {
            if ($action.Type -eq $startsProgram) { New-Pointer 'task' $task.Path $action.Path }
        }
    }
    foreach ($inner in $folder.GetFolders(0)) {
        if ($inner.Path -ne '\Microsoft') { Get-Tasks $inner }
    }
}

# One kind that can't be read doesn't hide the others.
$readers = @(
    { Get-Shortcuts },
    { Get-StartupEntries },
    { Get-AppPaths },
    { $service = New-Object -ComObject Schedule.Service; $service.Connect(); Get-Tasks $service.GetFolder('\') }
)
$found = foreach ($read in $readers) { try { & $read } catch { [Console]::Error.WriteLine($_) } }
ConvertTo-Json @($found) -Compress
