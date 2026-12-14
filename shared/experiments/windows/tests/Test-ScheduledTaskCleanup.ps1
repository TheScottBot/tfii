<#
Continuous integration only, on a GitHub runner: checks that experiment 13
removes its scheduled task whatever step it reached. It dot sources the
experiment, which then only defines its functions, and runs the kit's own
Invoke-ScheduledTaskExperiment twice with a failure planted:
  - inside the registration, after the task was created, so the run never
    learns it registered (the case a Ctrl+C during registration also makes);
  - just after a registration that completed.
Each time the task must be gone once the experiment has thrown. Whatever
happens, this test removes the task itself at the end. Nothing starts the
task, and it writes only into a new folder under the temporary folder,
which is deleted at the end.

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

function Invoke-PlantedFailure {
    <# Runs the experiment with one failure planted, and reports whether the
       task was registered, whether the planted failure was what stopped it,
       and whether the task is gone afterwards. #>
    param([string]$CaseName)
    $script:plantedRegistration = $null
    $caseFacts = @{ Name = $CaseName; StoppedByPlant = $false }
    if (Test-ScheduledTaskPresent -Experiment $experiment -TaskName $probeTaskName) { throw ('the task already exists before the case: ' + $CaseName) }
    try {
        Invoke-ScheduledTaskExperiment -Experiment $experiment | Out-Null
    }
    catch {
        $caughtError = $_
        $caseFacts.StoppedByPlant = ([string]$caughtError.Exception.Message).StartsWith('planted:')
        Write-Host ('  ' + $CaseName + ': stopped by ' + $caughtError.Exception.Message)
    }
    $caseFacts.Registered = $null -ne $script:plantedRegistration -and $script:plantedRegistration.registered
    $caseFacts.Gone = -not (Test-ScheduledTaskPresent -Experiment $experiment -TaskName $probeTaskName)
    return $caseFacts
}

try {
    # Case 1: the registration creates the task, then fails before it returns.
    function Register-ProbeTask {
        param([hashtable]$Experiment, [string]$HeartbeatFolderPath)
        $script:plantedRegistration = & $kitRegisterProbeTask -Experiment $Experiment -HeartbeatFolderPath $HeartbeatFolderPath
        throw 'planted: a failure after the task was created, before the registration returned'
    }
    $caseResults = @(Invoke-PlantedFailure -CaseName 'a failure inside the registration')

    # Case 2: the registration completes; the next step fails.
    function Register-ProbeTask {
        param([hashtable]$Experiment, [string]$HeartbeatFolderPath)
        $script:plantedRegistration = & $kitRegisterProbeTask -Experiment $Experiment -HeartbeatFolderPath $HeartbeatFolderPath
        return $script:plantedRegistration
    }
    function Get-RegisteredTaskFacts {
        param([hashtable]$Experiment)
        throw 'planted: a failure just after the registration'
    }
    $caseResults += @(Invoke-PlantedFailure -CaseName 'a failure after the registration')

    foreach ($caseResult in $caseResults) {
        if (-not $caseResult.Registered) { $failures += ($caseResult.Name + ': the task was never registered, so the case proves nothing') }
        if (-not $caseResult.StoppedByPlant) { $failures += ($caseResult.Name + ': the experiment was not stopped by the planted failure') }
        if (-not $caseResult.Gone) { $failures += ($caseResult.Name + ': the task was left registered') }
    }
}
finally {
    Set-Item -Path 'function:Register-ProbeTask' -Value $kitRegisterProbeTask
    Set-Item -Path 'function:Get-RegisteredTaskFacts' -Value $kitGetRegisteredTaskFacts
    if (Test-ScheduledTaskPresent -Experiment $experiment -TaskName $probeTaskName) {
        Unregister-ScheduledTask -TaskName $probeTaskName -TaskPath '\' -Confirm:$false
    }
    Remove-Item -LiteralPath $scratchFolderPath -Recurse -Force -ErrorAction SilentlyContinue
}
foreach ($problem in @($experiment.Problems)) { Write-Host ('recorded problem: ' + $problem.step) }
if ($failures.Count -gt 0) {
    foreach ($failure in $failures) { Write-Host ('FAILED: ' + $failure) }
    exit 1
}
Write-Host 'the task was removed in both cases'
exit 0
