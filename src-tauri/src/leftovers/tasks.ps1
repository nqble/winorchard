# Saves, deletes or restores one scheduled task of this account. Run by tasks.rs, which passes what to do and the task's
# path as environment variables. Never replaces a task that exists.
$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = [Text.Encoding]::UTF8
$onlyIfNew = 2

$path = $env:WINORCHARD_TASK
$parent, $name = ($path -replace '\\[^\\]*$'), ($path -split '\\')[-1]
if (!$parent) { $parent = '\' }
$service = New-Object -ComObject Schedule.Service
$service.Connect()

# Some tasks take administrator rights or a password to create. A switched-off copy shows whether this one could come back.
function Test-Return([string]$xml, [int]$logon) {
    $copy = $service.NewTask(0)
    $copy.XmlText = $xml
    $copy.Settings.Enabled = $false
    $folder = $service.GetFolder($parent)
    $copyName = "$name (WinOrchard test)"
    $null = $folder.RegisterTaskDefinition($copyName, $copy, $onlyIfNew, $null, $null, $logon)
    $folder.DeleteTask($copyName, 0)
}

function Get-OrAddFolder([string]$path) {
    try { $service.GetFolder($path) } catch { $service.GetFolder('\').CreateFolder($path) }
}

switch ($env:WINORCHARD_DO) {
    'save' {
        $task = $service.GetFolder($parent).GetTask($name)
        $logon = [int]$task.Definition.Principal.LogonType
        Test-Return $task.Xml $logon
        [pscustomobject]@{ xml = $task.Xml; logon = $logon } | ConvertTo-Json -Compress
    }
    'delete' { $service.GetFolder($parent).DeleteTask($name, 0) }
    'restore' {
        $folder = Get-OrAddFolder $parent
        $null = $folder.RegisterTask($name, $env:WINORCHARD_XML, $onlyIfNew, $null, $null, [int]$env:WINORCHARD_LOGON)
    }
}
