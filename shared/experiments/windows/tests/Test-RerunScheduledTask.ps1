<#
Continuous integration only, on a GitHub runner: the rerun of experiment 13
with a real task. It dot sources the rerun, which then only defines its
functions, builds the probe, and runs the kit's own
Invoke-RepeatingTaskRerun twice:
  - with a failure planted just after the registration: the task must be
    gone once the rerun has thrown
  - for real: Task Scheduler must have stored a logon trigger and a time
    trigger repeating every minute with no end, IgnoreNew and no execution
    time limit (PT0S), each trigger with an end boundary; the task must
    start; a second start request and a
    repetition while it runs must start nothing more, with one probe
    running; after the kill the restart is printed as a finding, since
    that is the question the work machine answers; and at the end the task
    must be gone, no probe process left, and the heartbeat folder deleted
Presence is judged as Test-ScheduledTaskCleanup.ps1 does, without the
kit's Test-ScheduledTaskPresent (TaskPresence.ps1). Whatever happens, this
test removes the task and stops the probes it can find itself at the end.
It takes about four minutes, most of it waiting for a repetition and the
restart. Writes only into a new folder under the temporary folder, which
is deleted at the end.

    powershell.exe -NoProfile -File tests\Test-RerunScheduledTask.ps1
#>

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version 2.0
# Dot sourced before this test's session exists, as dot sourcing binds the
# rerun's parameter, the session, in this scope.
. (Join-Path (Split-Path -Parent $PSScriptRoot) 'Invoke-Rerun13ScheduledTaskRepetition.ps1')
. (Join-Path $PSScriptRoot 'TaskPresence.ps1')

$failures = @()
$scratchFolderPath = Join-Path ([System.IO.Path]::GetTempPath()) ('tfii-rerun-task-' + [guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $scratchFolderPath | Out-Null
$experimentSession = @{
    ResultsFolderPath = $scratchFolderPath; Problems = @(); ProbeBuild = $null; ProbeBuildFolderPath = $null
    ProbeExecutablePath = $null; ProbeBuildFolderRemoved = $null; OtherProgramNames = @(); KeptProgramNames = @()
}
$experiment = Start-ExperimentRecord -ExperimentSession $experimentSession -ScriptName 'Test-RerunScheduledTask.ps1' -ResultFileName $null
$kitGetRepeatingTaskFacts = ${function:Get-RepeatingTaskFacts}

function Get-RunningProbeProcesses {
    <# Every probe process, by name: the stage runs its tests one at a time,
       so on the runner only this test runs the probe now. By name rather
       than by folder, since the temporary folder can be given in its short
       8.3 form while a process reports its long path. #>
    return , @(Get-Process -Name ([System.IO.Path]::GetFileNameWithoutExtension($script:ProbeExecutableName)) -ErrorAction SilentlyContinue)
}

function Test-TaskGone {
    param([string]$CaseName)
    $presence = Get-TaskPresence -TaskName $probeTaskName
    Write-Host ('  ' + $CaseName + ': after the rerun, ' + (Format-TaskPresence -Presence $presence))
    if ($presence.ScheduledTask -or $presence.Schtasks) { return , @($CaseName + ': the task was left registered: ' + (Format-TaskPresence -Presence $presence)) }
    return , @()
}

try {
    $buildFacts = Get-ExperimentProbe -Experiment $experiment
    if (-not $buildFacts.built) { throw 'the probe did not build' }
    $presenceBefore = Get-TaskPresence -TaskName $probeTaskName
    if ($presenceBefore.ScheduledTask -or $presenceBefore.Schtasks) { throw ('the task is there before the test: ' + (Format-TaskPresence -Presence $presenceBefore)) }

    # Case 1: a failure just after the registration.
    $script:presenceAfterRegistration = $null
    function Get-RepeatingTaskFacts {
        param([hashtable]$Experiment)
        $script:presenceAfterRegistration = Get-TaskPresence -TaskName $probeTaskName
        throw 'planted: a failure just after the registration'
    }
    $stoppedByPlant = $false
    try { Invoke-RepeatingTaskRerun -Experiment $experiment | Out-Null }
    catch { $stoppedByPlant = ([string]$_.Exception.Message).StartsWith('planted:') }
    Set-Item -Path 'function:Get-RepeatingTaskFacts' -Value $kitGetRepeatingTaskFacts
    if (-not $stoppedByPlant) { $failures += 'a failure after the registration: the rerun was not stopped by the planted failure' }
    if ($null -eq $script:presenceAfterRegistration -or -not ($script:presenceAfterRegistration.ScheduledTask -and $script:presenceAfterRegistration.Schtasks)) {
        $failures += ('a failure after the registration: the task should be seen both ways just after it, but ' + (Format-TaskPresence -Presence $script:presenceAfterRegistration))
    }
    $failures += Test-TaskGone -CaseName 'a failure after the registration'

    # Case 2: the rerun for real.
    $taskFacts = Invoke-RepeatingTaskRerun -Experiment $experiment
    Write-Host ('=== rerun 13: ' + ($taskFacts | ConvertTo-Json -Compress -Depth 6))
    if (-not $taskFacts.registration.registered) { throw 'the rerun did not register its task' }
    if (-not $taskFacts.registration.withLogonTrigger) { $failures += 'the task was registered without its logon trigger' }
    $storedFacts = $taskFacts.asRegistered
    if ($storedFacts.multipleInstances -ne 'IgnoreNew') { $failures += ('Task Scheduler stored MultipleInstances ' + $storedFacts.multipleInstances + ', not IgnoreNew') }
    if ($storedFacts.executionTimeLimit -ne 'PT0S') { $failures += ('Task Scheduler stored ExecutionTimeLimit ' + $storedFacts.executionTimeLimit + ', not PT0S') }
    $repeatingTriggers = @($storedFacts.triggers | Where-Object { $_.repetitionInterval -eq 'PT1M' })
    if ($repeatingTriggers.Count -ne 1) { $failures += ('Task Scheduler stored ' + $repeatingTriggers.Count + ' triggers repeating every minute, not 1') }
    elseif (-not [string]::IsNullOrEmpty($repeatingTriggers[0].repetitionDuration)) { $failures += ('the repetition stops after ' + $repeatingTriggers[0].repetitionDuration + ' rather than never') }
    elseif (-not $repeatingTriggers[0].hasEndBoundary) { $failures += 'the repeating trigger has no end boundary, so a task left behind would never stop starting' }
    if (@($storedFacts.triggers | Where-Object { $_.kind -like '*LogonTrigger' }).Count -ne 1) { $failures += 'Task Scheduler stored no logon trigger' }
    $openEndedTriggers = @($storedFacts.triggers | Where-Object { -not $_.hasEndBoundary })
    if ($openEndedTriggers.Count -gt 0) { $failures += ('Task Scheduler stored ' + $openEndedTriggers.Count + ' triggers with no end boundary (' + (($openEndedTriggers | ForEach-Object { $_.kind }) -join ', ') + '), so a task left behind would go on starting the probe') }
    if (-not $taskFacts.firstStart.started) { $failures += 'the task did not start its program on request' }
    else {
        $whileRunning = $taskFacts.whileRunning
        if (-not $whileRunning.notDuplicated) {
            $failures += ('a running instance was duplicated: ' + $whileRunning.startsAfterRepetition + ' more starts, ' + $whileRunning.probesRunning + ' probes running')
        }
        if (-not $taskFacts.killed) { $failures += 'the rerun did not kill the probe' }
        Write-Host ('  finding: after the kill, started again ' + $taskFacts.afterKill.restarted + ', after ' + $(if ($taskFacts.afterKill.Contains('secondsUntilRestart')) { $taskFacts.afterKill.secondsUntilRestart } else { 'no' }) + ' seconds')
    }
    if (-not ($taskFacts.removed -and $taskFacts.verifiedGone)) { $failures += 'the rerun did not report the task removed and verified gone' }
    if (-not $taskFacts.heartbeatFolderRemoved) { $failures += 'the heartbeat folder was left' }
    $failures += Test-TaskGone -CaseName 'the rerun for real'
    $leftProbes = Get-RunningProbeProcesses
    if ($leftProbes.Count -gt 0) { $failures += ($leftProbes.Count.ToString() + ' probe processes were left running') }
}
finally {
    # Removed whether or not it is there, every error only printed, so an
    # error here neither leaves the task nor replaces the one that ended
    # the test; a task already gone is one such error.
    try { Unregister-ScheduledTask -TaskName $probeTaskName -TaskPath '\' -Confirm:$false -ErrorAction Stop }
    catch { Write-Host ('  final removal: ' + $_.Exception.Message) }
    foreach ($leftProbe in (Get-RunningProbeProcesses)) {
        try { Stop-Process -Id $leftProbe.Id -Force -ErrorAction Stop }
        catch { Write-Host ('  final stop of a probe: ' + $_.Exception.Message) }
    }
    Remove-ExperimentProbe -ExperimentSession $experimentSession
    Remove-Item -LiteralPath $scratchFolderPath -Recurse -Force -ErrorAction SilentlyContinue
}
foreach ($problem in @($experiment.Problems)) { Write-Host ('recorded problem: ' + $problem.step) }
if ($failures.Count -gt 0) {
    foreach ($failure in $failures) { Write-Host ('FAILED: ' + $failure) }
    exit 1
}
Write-Host 'the rerun''s task was stored as asked, not duplicated, and removed in both cases'
exit 0
