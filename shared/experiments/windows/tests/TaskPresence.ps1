<#
For the continuous integration tests only: whether one of the kit's tasks
exists, judged without the kit's own Test-ScheduledTaskPresent, so a fault
in it cannot hide a task left behind. Get-ScheduledTask lists every task and
the test looks for the name in the root folder, and schtasks /query asks
for the task by name. Dot source it, then:

    $presence = Get-TaskPresence -TaskName 'tfii experiment 13 probe'
    Format-TaskPresence -Presence $presence

Writes nothing.
#>

function Get-TaskPresence {
    <# Whether the task exists, as Get-ScheduledTask and schtasks each see
       it. Every task is listed, since asking for the root folder alone is
       an error when it is empty; an error from Get-ScheduledTask stops the
       test rather than reading as absent. #>
    param([string]$TaskName)
    $listedTasks = @(Get-ScheduledTask | Where-Object { $_.TaskPath -eq '\' -and $_.TaskName -eq $TaskName })
    # schtasks exits with 0 when it finds the task, and its messages, on
    # either stream, are dropped. Within this function only, its error
    # lines do not stop the test, since a task not found is one.
    $ErrorActionPreference = 'Continue'
    & schtasks.exe /query /tn ('\' + $TaskName) 2>&1 | Out-Null
    $schtasksExitCode = $LASTEXITCODE
    return @{ ScheduledTask = ($listedTasks.Count -gt 0); Schtasks = ($schtasksExitCode -eq 0); SchtasksExitCode = $schtasksExitCode }
}

function Format-TaskPresence {
    param([hashtable]$Presence)
    if ($null -eq $Presence) { return 'not checked' }
    return ('Get-ScheduledTask ' + $(if ($Presence.ScheduledTask) { 'finds it' } else { 'does not find it' }) +
        ', schtasks /query exits ' + $Presence.SchtasksExitCode)
}
