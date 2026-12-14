<#
Continuous integration only, on a GitHub runner: checks that experiment 13
removes its scheduled task whatever step it reached. It dot sources the
experiment, which then only defines its functions, and runs the kit's own
Invoke-ScheduledTaskExperiment twice with a failure planted:
  - inside the registration, after the task was created, so the run never
    learns it registered (the case a Ctrl+C during registration also makes);
  - just after a registration that completed.
Each time the task must be gone once the experiment has thrown. Presence
is judged without the kit's own Test-ScheduledTaskPresent, so a fault in it
cannot hide a task left behind: Get-ScheduledTask lists every task and the
test looks for the probe task's name in the root folder, and schtasks
/query asks for the task by name. Both must see the task just after the
registration created it, which also shows that both checks can see it, and
neither may see it once the experiment has thrown. Whatever happens, this
test removes the task itself at the end. Nothing starts the task, and it
writes only into a new folder under the temporary folder, which is deleted
at the end.

    powershell.exe -NoProfile -File tests\Test-ScheduledTaskCleanup.ps1
#>

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version 2.0
. (Join-Path (Split-Path -Parent $PSScriptRoot) 'Invoke-Experiment13ScheduledTask.ps1')

$failures = @()
$scratchFolderPath = Join-Path ([System.IO.Path]::GetTempPath()) ('tfii-task-check-' + [guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $scratchFolderPath | Out-Null
# The task is registered but never started, so the program it names need
# not exist.
$experimentSession = @{ ResultsFolderPath = $scratchFolderPath; Problems = @(); ProbeExecutablePath = (Join-Path $scratchFolderPath $script:ProbeExecutableName) }
$experiment = Start-ExperimentRecord -ExperimentSession $experimentSession -ScriptName 'Test-ScheduledTaskCleanup.ps1' -ResultFileName $null
$kitRegisterProbeTask = ${function:Register-ProbeTask}
$kitGetRegisteredTaskFacts = ${function:Get-RegisteredTaskFacts}
$script:plantedRegistration = $null
$script:presenceAfterRegistration = $null

function Get-TaskPresence {
    <# Whether the probe task exists, as Get-ScheduledTask and schtasks each
       see it, without the kit's Test-ScheduledTaskPresent. Every task is
       listed, since asking for the root folder alone is an error when it
       is empty; an error from Get-ScheduledTask stops the test rather than
       reading as absent. #>
    $listedTasks = @(Get-ScheduledTask | Where-Object { $_.TaskPath -eq '\' -and $_.TaskName -eq $probeTaskName })
    # schtasks exits with 0 when it finds the task, and its messages, on
    # either stream, are dropped. Within this function only, its error
    # lines do not stop the test, since a task not found is one.
    $ErrorActionPreference = 'Continue'
    & schtasks.exe /query /tn ('\' + $probeTaskName) 2>&1 | Out-Null
    $schtasksExitCode = $LASTEXITCODE
    return @{ ScheduledTask = ($listedTasks.Count -gt 0); Schtasks = ($schtasksExitCode -eq 0); SchtasksExitCode = $schtasksExitCode }
}

function Format-TaskPresence {
    param([hashtable]$Presence)
    if ($null -eq $Presence) { return 'not checked' }
    return ('Get-ScheduledTask ' + $(if ($Presence.ScheduledTask) { 'finds it' } else { 'does not find it' }) +
        ', schtasks /query exits ' + $Presence.SchtasksExitCode)
}

function Invoke-PlantedFailure {
    <# Runs the experiment with one failure planted, and reports whether the
       task was registered, whether the planted failure was what stopped it,
       and whether the task is gone afterwards. #>
    param([string]$CaseName)
    $script:plantedRegistration = $null
    $script:presenceAfterRegistration = $null
    $caseFacts = @{ Name = $CaseName; StoppedByPlant = $false; PresenceBefore = (Get-TaskPresence) }
    # A task left by an earlier case would make this one prove nothing, and
    # the experiment would leave it alone, so the case is not run.
    if ($caseFacts.PresenceBefore.ScheduledTask -or $caseFacts.PresenceBefore.Schtasks) {
        Write-Host ('  ' + $CaseName + ': not run, the task is there before it: ' + (Format-TaskPresence -Presence $caseFacts.PresenceBefore))
        return $caseFacts
    }
    try {
        Invoke-ScheduledTaskExperiment -Experiment $experiment | Out-Null
    }
    catch {
        $caughtError = $_
        $caseFacts.StoppedByPlant = ([string]$caughtError.Exception.Message).StartsWith('planted:')
        Write-Host ('  ' + $CaseName + ': stopped by ' + $caughtError.Exception.Message)
    }
    $caseFacts.Registered = $null -ne $script:plantedRegistration -and $script:plantedRegistration.registered
    $caseFacts.PresenceAfterRegistration = $script:presenceAfterRegistration
    $caseFacts.PresenceAfterwards = Get-TaskPresence
    Write-Host ('  ' + $CaseName + ': just after the registration, ' + (Format-TaskPresence -Presence $caseFacts.PresenceAfterRegistration) +
        '; after the experiment, ' + (Format-TaskPresence -Presence $caseFacts.PresenceAfterwards))
    return $caseFacts
}

try {
    # Case 1: the registration creates the task, then fails before it returns.
    function Register-ProbeTask {
        param([hashtable]$Experiment, [string]$HeartbeatFolderPath)
        $script:plantedRegistration = & $kitRegisterProbeTask -Experiment $Experiment -HeartbeatFolderPath $HeartbeatFolderPath
        $script:presenceAfterRegistration = Get-TaskPresence
        throw 'planted: a failure after the task was created, before the registration returned'
    }
    $caseResults = @(Invoke-PlantedFailure -CaseName 'a failure inside the registration')

    # Case 2: the registration completes; the next step fails.
    function Register-ProbeTask {
        param([hashtable]$Experiment, [string]$HeartbeatFolderPath)
        $script:plantedRegistration = & $kitRegisterProbeTask -Experiment $Experiment -HeartbeatFolderPath $HeartbeatFolderPath
        $script:presenceAfterRegistration = Get-TaskPresence
        return $script:plantedRegistration
    }
    function Get-RegisteredTaskFacts {
        param([hashtable]$Experiment)
        throw 'planted: a failure just after the registration'
    }
    $caseResults += @(Invoke-PlantedFailure -CaseName 'a failure after the registration')

    foreach ($caseResult in $caseResults) {
        if ($caseResult.PresenceBefore.ScheduledTask -or $caseResult.PresenceBefore.Schtasks) {
            $failures += ($caseResult.Name + ': not run, as the task was already registered before it (left by the case before, or by an earlier run): ' + (Format-TaskPresence -Presence $caseResult.PresenceBefore))
            continue
        }
        if (-not $caseResult.Registered) { $failures += ($caseResult.Name + ': the task was never registered, so the case proves nothing') }
        if (-not $caseResult.StoppedByPlant) { $failures += ($caseResult.Name + ': the experiment was not stopped by the planted failure') }
        $presenceAfterRegistration = $caseResult.PresenceAfterRegistration
        if ($null -eq $presenceAfterRegistration -or -not ($presenceAfterRegistration.ScheduledTask -and $presenceAfterRegistration.Schtasks)) {
            $failures += ($caseResult.Name + ': just after the registration the task should be seen both ways, but ' + (Format-TaskPresence -Presence $presenceAfterRegistration) + ', so the case proves nothing')
        }
        if ($caseResult.PresenceAfterwards.ScheduledTask -or $caseResult.PresenceAfterwards.Schtasks) {
            $failures += ($caseResult.Name + ': the task was left registered: ' + (Format-TaskPresence -Presence $caseResult.PresenceAfterwards))
        }
    }
}
finally {
    # Removed whether or not it is there, with every error caught and only
    # printed, so an error here neither leaves the task nor replaces the
    # error that ended the test; a task already gone is one such error.
    try { Unregister-ScheduledTask -TaskName $probeTaskName -TaskPath '\' -Confirm:$false -ErrorAction Stop }
    catch { Write-Host ('  final removal: ' + $_.Exception.Message) }
    Set-Item -Path 'function:Register-ProbeTask' -Value $kitRegisterProbeTask
    Set-Item -Path 'function:Get-RegisteredTaskFacts' -Value $kitGetRegisteredTaskFacts
    Remove-Item -LiteralPath $scratchFolderPath -Recurse -Force -ErrorAction SilentlyContinue
}
foreach ($problem in @($experiment.Problems)) { Write-Host ('recorded problem: ' + $problem.step) }
if ($failures.Count -gt 0) {
    foreach ($failure in $failures) { Write-Host ('FAILED: ' + $failure) }
    exit 1
}
Write-Host 'the task was removed in both cases'
exit 0
