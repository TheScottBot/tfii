<#
The rerun of experiment 13 of the tfii plan (docs/SPECIFICATION.md, section
17): the scheduled task as tfii would now use it (WD19).

The question: does a task with a logon trigger to start tfii's daemon and a
repetition trigger, with a second instance ignored, leave a running daemon
alone and start a dead one again within the interval? This rerun asks it,
without administrator rights:

  - registers one task for the author's own account, named
    "tfii experiment 13 rerun probe": a logon trigger for that account and
    a time trigger repeating every minute with no end to the repetition
    (the least interval allowed), principal the current user with
    LogonType Interactive and RunLevel Limited, MultipleInstances IgnoreNew
    and an execution time limit of none (PT0S); it reads back what Task
    Scheduler stored. If the logon trigger is refused, that is recorded and
    the task is registered with the time trigger alone. Both triggers
    expire 30 minutes after registration, so a task left behind by a
    stopped kit stops starting its program, at logon too.
  - starts the task (the kit's probe in its heartbeat mode, which writes a
    start line into a folder inside the results folder and waits), starts
    it again at once and waits through a repetition, counting starts and
    running probe processes, to see that a running instance is not
    duplicated
  - kills the probe's process and waits up to two and a half minutes for
    the task to start it again
  - always removes the task at the end, also after an error, verifies it
    is gone, stops any probe process still running, and deletes the
    heartbeat folder

What it changes: one scheduled task exists for about six minutes and is
removed. It writes only its own results file, the heartbeat folder and the
probe, which the kit deletes. If the kit is stopped before it removes the
task, delete "tfii experiment 13 rerun probe" in Task Scheduler (Task
Scheduler Library).

Run it with .\Invoke-WindowsExperiments.ps1 -Rerun, or alone with
.\Invoke-Rerun13ScheduledTaskRepetition.ps1.
#>
param([hashtable]$ExperimentSession)

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version 2.0
# Experiment 13's heartbeat reading, waits, task state and log reading;
# they read the task's name from $probeTaskName when called, so the rerun's
# own name below is the one they use.
. (Join-Path $PSScriptRoot 'Invoke-Experiment13ScheduledTask.ps1') -ExperimentSession $ExperimentSession

$probeTaskName = 'tfii experiment 13 rerun probe'
$repetitionMinutes = 1
$triggerLifetimeMinutes = 30
$probeLifetimeSeconds = 900
# A repetition is due within a minute of the start; ten seconds more lets
# Task Scheduler act on it.
$duplicateWatchSeconds = 70

function Register-RepeatingProbeTask {
    <# Registers the task with its logon and repeating time triggers; if the
       logon trigger is refused, records that and registers the time
       trigger alone. It follows experiment 13's Register-ProbeTask, written
       out again on purpose: its triggers, settings and fallback differ, and
       experiment 13 must keep registering exactly what it did. #>
    param([hashtable]$Experiment, [string]$HeartbeatFolderPath)
    $registrationFacts = [ordered]@{ registered = $false; withLogonTrigger = $false }
    $currentUser = [System.Security.Principal.WindowsIdentity]::GetCurrent().Name
    $taskAction = New-ScheduledTaskAction -Execute ('"' + $Experiment.Session.ProbeExecutablePath + '"') `
        -Argument ('heartbeat "folder=' + $HeartbeatFolderPath + '" seconds=' + $probeLifetimeSeconds) -WorkingDirectory $HeartbeatFolderPath
    $taskPrincipal = New-ScheduledTaskPrincipal -UserId $currentUser -LogonType Interactive -RunLevel Limited
    $taskSettings = New-ScheduledTaskSettingsSet -MultipleInstances IgnoreNew -ExecutionTimeLimit (New-TimeSpan -Seconds 0) -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries
    # With no repetition duration given, the repetition has no end.
    $repeatingTrigger = New-ScheduledTaskTrigger -Once -At (Get-Date).AddSeconds(30) -RepetitionInterval (New-TimeSpan -Minutes $repetitionMinutes)
    $triggerEndText = (Get-Date).AddMinutes($triggerLifetimeMinutes).ToString('s')
    $repeatingTrigger.EndBoundary = $triggerEndText
    $taskDescription = 'tfii experiment 13 rerun: repetition trigger test; removed at the end of the experiment'
    try {
        $logonTrigger = New-ScheduledTaskTrigger -AtLogOn -User $currentUser
        # Expires with the time trigger, so a task left behind does not
        # start the probe at every later logon.
        $logonTrigger.EndBoundary = $triggerEndText
        Register-ScheduledTask -TaskName $probeTaskName -TaskPath '\' -Action $taskAction -Trigger @($logonTrigger, $repeatingTrigger) -Principal $taskPrincipal -Settings $taskSettings -Description $taskDescription | Out-Null
        $registrationFacts.registered = $true
        $registrationFacts.withLogonTrigger = $true
    }
    catch {
        $caughtError = $_
        Add-ExperimentProblem -Experiment $Experiment -StepName 'register the task with a logon trigger' -CaughtError $caughtError
        $registrationFacts.logonTriggerRefusal = Protect-ExternalName -ExternalName $caughtError.Exception.Message
    }
    if (-not $registrationFacts.registered -and -not (Test-ScheduledTaskPresent -Experiment $Experiment -TaskName $probeTaskName)) {
        try {
            Register-ScheduledTask -TaskName $probeTaskName -TaskPath '\' -Action $taskAction -Trigger $repeatingTrigger -Principal $taskPrincipal -Settings $taskSettings -Description $taskDescription | Out-Null
            $registrationFacts.registered = $true
        }
        catch {
            $caughtError = $_
            Add-ExperimentProblem -Experiment $Experiment -StepName 'register the task with the repeating trigger alone' -CaughtError $caughtError
            $registrationFacts.repeatingTriggerRefusal = Protect-ExternalName -ExternalName $caughtError.Exception.Message
        }
    }
    return $registrationFacts
}

function Get-RepeatingTaskFacts {
    <# What Task Scheduler stored: principal, each trigger with its
       repetition, and the instance and time limit settings, as read back.
       An empty repetition duration means no end. #>
    param([hashtable]$Experiment)
    $registeredTask = Get-ScheduledTask -TaskName $probeTaskName -TaskPath '\'
    $triggerFacts = @()
    foreach ($taskTrigger in @($registeredTask.Triggers)) {
        if ($null -eq $taskTrigger) { continue }
        $repetition = $taskTrigger.Repetition
        $triggerFacts += , [ordered]@{
            kind = [string]$taskTrigger.CimClass.CimClassName
            repetitionInterval = $(if ($null -ne $repetition) { [string]$repetition.Interval } else { $null })
            repetitionDuration = $(if ($null -ne $repetition) { [string]$repetition.Duration } else { $null })
            hasEndBoundary = -not [string]::IsNullOrEmpty([string]$taskTrigger.EndBoundary)
            enabled = [bool]$taskTrigger.Enabled
        }
    }
    return [ordered]@{
        logonType = [string]$registeredTask.Principal.LogonType
        runLevel = [string]$registeredTask.Principal.RunLevel
        triggers = $triggerFacts
        executionTimeLimit = [string]$registeredTask.Settings.ExecutionTimeLimit
        multipleInstances = [string]$registeredTask.Settings.MultipleInstances
    }
}

function Get-RunningHeartbeatCount {
    <# How many of the probe processes the heartbeat file names are still
       running as the probe. #>
    param([hashtable]$Experiment, [string]$HeartbeatPath)
    $runningCount = 0
    foreach ($heartbeat in @(Get-HeartbeatLines -Experiment $Experiment -HeartbeatPath $HeartbeatPath | Where-Object { $_.event -eq 'start' })) {
        $runningProcess = Get-Process -Id $heartbeat.processId -ErrorAction SilentlyContinue
        if ($null -ne $runningProcess -and $runningProcess.ProcessName -eq [System.IO.Path]::GetFileNameWithoutExtension($script:ProbeExecutableName)) { $runningCount += 1 }
    }
    return $runningCount
}

function Test-InstanceNotDuplicated {
    <# With the probe running, starts the task again at once, then waits
       through a repetition, and counts starts and running probes. #>
    param([hashtable]$Experiment, [string]$HeartbeatPath, [int]$KnownStartCount)
    $duplicateFacts = [ordered]@{ watchedSeconds = $duplicateWatchSeconds }
    Write-Host '- starting the task again while it runs'
    Start-ScheduledTask -TaskName $probeTaskName -TaskPath '\'
    Start-Sleep -Seconds 5
    $duplicateFacts.startsAfterSecondStartRequest = (Get-StartCount -Experiment $Experiment -HeartbeatPath $HeartbeatPath) - $KnownStartCount
    Write-Host ('- waiting ' + $duplicateWatchSeconds + ' seconds through a repetition; please wait')
    Start-Sleep -Seconds $duplicateWatchSeconds
    $duplicateFacts.startsAfterRepetition = (Get-StartCount -Experiment $Experiment -HeartbeatPath $HeartbeatPath) - $KnownStartCount
    $duplicateFacts.probesRunning = Get-RunningHeartbeatCount -Experiment $Experiment -HeartbeatPath $HeartbeatPath
    $duplicateFacts.notDuplicated = ($duplicateFacts.startsAfterRepetition -eq 0) -and ($duplicateFacts.probesRunning -eq 1)
    $duplicateFacts.taskState = Get-TaskStateFacts -Experiment $Experiment
    return $duplicateFacts
}

function Invoke-RepeatingTaskRerun {
    param([hashtable]$Experiment)
    $taskFacts = [ordered]@{ taskName = $probeTaskName; repetitionMinutes = $repetitionMinutes; removed = $false; verifiedGone = $false }
    if (Test-ScheduledTaskPresent -Experiment $Experiment -TaskName $probeTaskName) {
        # A task of that name that this run did not make is left alone.
        $taskFacts.skippedReason = 'a task with the probe name already exists, or could not be looked for; nothing was touched'
        return $taskFacts
    }
    $heartbeatFolderPath = Join-Path $Experiment.Session.ResultsFolderPath $heartbeatFolderName
    $heartbeatPath = Join-Path $heartbeatFolderPath 'heartbeat.txt'
    $experimentStartedAt = Get-Date
    $experimentStartedAtMilliseconds = Get-UnixMilliseconds
    $taskFacts.registration = [ordered]@{ registered = $false }
    try {
        New-Item -ItemType Directory -Path $heartbeatFolderPath -Force | Out-Null
        $taskFacts.registration = Register-RepeatingProbeTask -Experiment $Experiment -HeartbeatFolderPath $heartbeatFolderPath
        if (-not $taskFacts.registration.registered) { return $taskFacts }
        $taskFacts.asRegistered = Get-RepeatingTaskFacts -Experiment $Experiment

        Write-Host '- starting the task'
        $startRequestedAt = Get-UnixMilliseconds
        Start-ScheduledTask -TaskName $probeTaskName -TaskPath '\'
        $firstStart = Wait-ForHeartbeat -Experiment $Experiment -HeartbeatPath $heartbeatPath -EventName 'start' -KnownCount 0 -TimeLimitSeconds $heartbeatWaitSeconds
        $taskFacts.firstStart = [ordered]@{ started = $null -ne $firstStart; taskState = (Get-TaskStateFacts -Experiment $Experiment) }
        if ($null -eq $firstStart) { return $taskFacts }
        $taskFacts.firstStart.secondsFromStartRequest = [math]::Round(($firstStart.unixMilliseconds - $startRequestedAt) / 1000.0, 1)

        $taskFacts.whileRunning = Test-InstanceNotDuplicated -Experiment $Experiment -HeartbeatPath $heartbeatPath -KnownStartCount 1

        Write-Host '- killing the probe''s process'
        $knownStarts = Get-StartCount -Experiment $Experiment -HeartbeatPath $heartbeatPath
        $killedAt = Get-UnixMilliseconds
        $taskFacts.killed = Stop-HeartbeatProcess -Experiment $Experiment -ProcessId $firstStart.processId
        $taskFacts.afterKill = Wait-ForRestart -Experiment $Experiment -HeartbeatPath $heartbeatPath -KnownStartCount $knownStarts -EndedAt $killedAt
        $taskFacts.afterKill.probesRunning = Get-RunningHeartbeatCount -Experiment $Experiment -HeartbeatPath $heartbeatPath
    }
    finally {
        # The name was proved absent before the try, so a task of that name
        # now is this run's, whatever step the run reached.
        if ($taskFacts.registration.registered -or (Test-ScheduledTaskPresent -Experiment $Experiment -TaskName $probeTaskName)) {
            Remove-KitScheduledTask -Experiment $Experiment -TaskName $probeTaskName -TaskFacts $taskFacts
        }
        $stoppedProcesses = 0
        foreach ($heartbeat in @(Get-HeartbeatLines -Experiment $Experiment -HeartbeatPath $heartbeatPath | Where-Object { $_.event -eq 'start' })) {
            try {
                if (Stop-HeartbeatProcess -Experiment $Experiment -ProcessId $heartbeat.processId) { $stoppedProcesses += 1 }
            }
            catch {
                $caughtError = $_
                Add-ExperimentProblem -Experiment $Experiment -StepName 'stop a probe process the task started' -CaughtError $caughtError
            }
        }
        $taskFacts.probeProcessesStoppedAtTheEnd = $stoppedProcesses
        $taskFacts.heartbeats = @(Get-HeartbeatLines -Experiment $Experiment -HeartbeatPath $heartbeatPath | ForEach-Object {
                [ordered]@{ event = $_.event; secondsAfterStart = [math]::Round(($_.unixMilliseconds - $experimentStartedAtMilliseconds) / 1000.0, 1); exitCode = $_.exitCode }
            })
        try {
            Start-Sleep -Milliseconds 500
            if (Test-Path -LiteralPath $heartbeatFolderPath) { Remove-Item -LiteralPath $heartbeatFolderPath -Recurse -Force -ErrorAction Stop }
        }
        catch {
            $caughtError = $_
            Add-ExperimentProblem -Experiment $Experiment -StepName 'delete the heartbeat folder' -CaughtError $caughtError
        }
        $taskFacts.heartbeatFolderRemoved = -not (Test-Path -LiteralPath $heartbeatFolderPath)
        $taskFacts.operationalLog = Get-OperationalLogFacts -Experiment $Experiment -SinceTime $experimentStartedAt
    }
    return $taskFacts
}

# Dot sourced (by tests\Test-RerunScheduledTask.ps1), the script only
# defines its functions; run, it runs the rerun.
if ($MyInvocation.InvocationName -ne '.') {
    Invoke-ProbeExperiment -ExperimentSession $ExperimentSession -ExperimentNumber '13 (rerun)' -ScriptName 'Invoke-Rerun13ScheduledTaskRepetition.ps1' `
        -ResultFileName 'rerun-13-scheduled-task-repetition.json' `
        -IntroductionLines @(
            'a scheduled task that repeats every minute',
            'This registers one scheduled task for your account with a logon trigger and a trigger that repeats every minute, kills its program, and records whether Task Scheduler starts it again.',
            'It takes about six minutes and needs nothing from you; the task is removed at the end.') `
        -ConfirmationExplanation ('This rerun registers one scheduled task for your own account, "' + $probeTaskName + '", with a logon trigger and a trigger repeating every minute, ' +
            'runs it, and removes it at the end, also after an error. Endpoint security may notice a new task; that is part of what is recorded.') `
        -ExperimentBody { param([hashtable]$Experiment) Invoke-RepeatingTaskRerun -Experiment $Experiment }
}
