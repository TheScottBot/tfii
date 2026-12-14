<#
Experiment 13 of the tfii plan (docs/SPECIFICATION.md, section 17): a per
user scheduled task with a logon trigger and restart on failure, as the
supervisor of tfii's daemon and owned providers (WD19).

What it does, without administrator rights:
  - registers one task for the author's own account, named
    "tfii experiment 13 probe": a logon trigger for that account, principal
    the current user with LogonType Interactive and RunLevel Limited,
    RestartCount 3 and RestartInterval 1 minute (the least allowed). If the
    logon trigger is refused, the refusal is recorded and the task is
    registered once more without a trigger, so restarting can still be
    tried. The action is the kit's probe in its heartbeat mode, which writes
    a start line into a folder inside the results folder and waits.
  - starts the task, waits for the heartbeat, kills the probe's process, and
    waits up to two and a half minutes for Task Scheduler to start it again
  - then asks the probe to exit with code 3, a failure distinct from being
    killed, and waits again for a restart
  - reads the task's state and last result after each step, and the Task
    Scheduler operational log's entries for this task where readable
  - always unregisters the task at the end, also after an error, stops any
    probe process still running, deletes the heartbeat folder, and records
    that each was done

What it changes: one scheduled task exists for the length of the
experiment, about seven minutes, and is removed. It writes only its own
results file, the heartbeat folder and the probe, which the kit deletes.
If the kit is stopped before it removes the task, delete
"tfii experiment 13 probe" in Task Scheduler (Task Scheduler Library).

Run it alone with .\Invoke-Experiment13ScheduledTask.ps1, or through
.\Invoke-WindowsExperiments.ps1.
#>
param([hashtable]$ExperimentSession)

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version 2.0
. (Join-Path $PSScriptRoot 'ExperimentKitCommon.ps1')

$probeTaskName = 'tfii experiment 13 probe'
$heartbeatFolderName = 'task-heartbeat'
$heartbeatWaitSeconds = 45
$restartWaitSeconds = 150
$exitWaitSeconds = 20
$probeLifetimeSeconds = 1800
$operationalLogName = 'Microsoft-Windows-TaskScheduler/Operational'

function Get-HeartbeatLines {
    <# The heartbeat file's lines as records: what happened, when, which
       process, and with what exit code. They are written to the pipeline
       one by one, so callers wrap the call in @() and filter it. #>
    param([hashtable]$Experiment, [string]$HeartbeatPath)
    $heartbeats = @()
    if (-not (Test-Path -LiteralPath $HeartbeatPath)) { return $heartbeats }
    try {
        foreach ($heartbeatLine in @(Get-Content -LiteralPath $HeartbeatPath -TotalCount 200)) {
            $lineFields = ([string]$heartbeatLine).Split("`t")
            if ($lineFields.Length -lt 4) { continue }
            $heartbeats += , [ordered]@{ event = $lineFields[0]; unixMilliseconds = [long]$lineFields[1]; processId = [int]$lineFields[2]; exitCode = [int]$lineFields[3] }
        }
    }
    catch {
        $caughtError = $_
        Add-ExperimentProblem -Experiment $Experiment -StepName 'read the heartbeat file' -CaughtError $caughtError
    }
    return $heartbeats
}

function Wait-ForHeartbeat {
    <# Waits for the heartbeat file to hold more lines of one kind than
       before, showing the time left now and then. Returns the new line, or
       $null at the time limit. #>
    param([hashtable]$Experiment, [string]$HeartbeatPath, [string]$EventName, [int]$KnownCount, [int]$TimeLimitSeconds)
    $deadline = (Get-Date).AddSeconds($TimeLimitSeconds)
    $nextNotice = Get-Date
    while ((Get-Date) -lt $deadline) {
        $matchingLines = @(Get-HeartbeatLines -Experiment $Experiment -HeartbeatPath $HeartbeatPath | Where-Object { $_.event -eq $EventName })
        if ($matchingLines.Count -gt $KnownCount) { return $matchingLines[$matchingLines.Count - 1] }
        if ((Get-Date) -ge $nextNotice) {
            Write-Host ('  waiting for the probe''s ' + $EventName + ' line, ' + [int]($deadline - (Get-Date)).TotalSeconds + ' seconds left')
            $nextNotice = (Get-Date).AddSeconds(30)
        }
        Start-Sleep -Seconds 1
    }
    return $null
}

function Get-StartCount {
    param([hashtable]$Experiment, [string]$HeartbeatPath)
    return @(Get-HeartbeatLines -Experiment $Experiment -HeartbeatPath $HeartbeatPath | Where-Object { $_.event -eq 'start' }).Count
}

function Get-TaskStateFacts {
    <# The task's state, last run result and missed runs, as Task Scheduler
       reports them now. #>
    param([hashtable]$Experiment)
    $stateFacts = [ordered]@{}
    try {
        $taskInfo = Get-ScheduledTaskInfo -TaskName $probeTaskName -TaskPath '\'
        $stateFacts.state = [string](Get-ScheduledTask -TaskName $probeTaskName -TaskPath '\').State
        $stateFacts.lastTaskResult = $taskInfo.LastTaskResult
        $stateFacts.lastTaskResultHex = '0x' + ([uint32]$taskInfo.LastTaskResult).ToString('X8')
        $stateFacts.numberOfMissedRuns = $taskInfo.NumberOfMissedRuns
    }
    catch {
        $caughtError = $_
        Add-ExperimentProblem -Experiment $Experiment -StepName 'read the task state' -CaughtError $caughtError
        $stateFacts.readFailed = $true
    }
    return $stateFacts
}

function Get-RegisteredTaskFacts {
    <# What Task Scheduler stored for the task: its principal, trigger and
       restart settings, as read back. #>
    param([hashtable]$Experiment)
    $registeredTask = Get-ScheduledTask -TaskName $probeTaskName -TaskPath '\'
    $triggerKinds = @()
    foreach ($taskTrigger in @($registeredTask.Triggers)) {
        if ($null -ne $taskTrigger) { $triggerKinds += [string]$taskTrigger.CimClass.CimClassName }
    }
    return [ordered]@{
        logonType = [string]$registeredTask.Principal.LogonType
        runLevel = [string]$registeredTask.Principal.RunLevel
        triggerKinds = $triggerKinds
        restartCount = $registeredTask.Settings.RestartCount
        restartInterval = [string]$registeredTask.Settings.RestartInterval
        executionTimeLimit = [string]$registeredTask.Settings.ExecutionTimeLimit
        multipleInstances = [string]$registeredTask.Settings.MultipleInstances
    }
}

function Register-ProbeTask {
    <# Registers the task with its logon trigger; if that is refused, records
       the refusal and registers it once more without a trigger. #>
    param([hashtable]$Experiment, [string]$HeartbeatFolderPath)
    $registrationFacts = [ordered]@{ registered = $false; withLogonTrigger = $false }
    $currentUser = [System.Security.Principal.WindowsIdentity]::GetCurrent().Name
    # Quoted, since the results folder's path may hold spaces.
    $taskAction = New-ScheduledTaskAction -Execute ('"' + $Experiment.Session.ProbeExecutablePath + '"') `
        -Argument ('heartbeat "folder=' + $HeartbeatFolderPath + '" seconds=' + $probeLifetimeSeconds) -WorkingDirectory $HeartbeatFolderPath
    $taskPrincipal = New-ScheduledTaskPrincipal -UserId $currentUser -LogonType Interactive -RunLevel Limited
    $taskSettings = New-ScheduledTaskSettingsSet -RestartCount 3 -RestartInterval (New-TimeSpan -Minutes 1) -ExecutionTimeLimit (New-TimeSpan -Hours 1) `
        -MultipleInstances IgnoreNew -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries
    $taskDescription = 'tfii experiment 13: restart on failure test; removed at the end of the experiment'
    try {
        $logonTrigger = New-ScheduledTaskTrigger -AtLogOn -User $currentUser
        Register-ScheduledTask -TaskName $probeTaskName -TaskPath '\' -Action $taskAction -Trigger $logonTrigger -Principal $taskPrincipal -Settings $taskSettings -Description $taskDescription | Out-Null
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
            Register-ScheduledTask -TaskName $probeTaskName -TaskPath '\' -Action $taskAction -Principal $taskPrincipal -Settings $taskSettings -Description $taskDescription | Out-Null
            $registrationFacts.registered = $true
        }
        catch {
            $caughtError = $_
            Add-ExperimentProblem -Experiment $Experiment -StepName 'register the task without a trigger' -CaughtError $caughtError
            $registrationFacts.withoutTriggerRefusal = Protect-ExternalName -ExternalName $caughtError.Exception.Message
        }
    }
    return $registrationFacts
}

function Wait-ForRestart {
    <# After the probe ended (killed, or exiting with a failure code), waits
       for Task Scheduler to start it again and records when. #>
    param([hashtable]$Experiment, [string]$HeartbeatPath, [int]$KnownStartCount, [long]$EndedAt)
    Write-Host ('  Waiting up to ' + $restartWaitSeconds + ' seconds for Task Scheduler to restart the task; please wait.')
    $restartLine = Wait-ForHeartbeat -Experiment $Experiment -HeartbeatPath $HeartbeatPath -EventName 'start' -KnownCount $KnownStartCount -TimeLimitSeconds $restartWaitSeconds
    $restartFacts = [ordered]@{ restarted = $null -ne $restartLine; waitedSeconds = $restartWaitSeconds }
    if ($null -ne $restartLine) { $restartFacts.secondsUntilRestart = [math]::Round(($restartLine.unixMilliseconds - $EndedAt) / 1000.0, 1) }
    $restartFacts.taskState = Get-TaskStateFacts -Experiment $Experiment
    return $restartFacts
}

function Stop-HeartbeatProcess {
    <# Stops one of the probe's processes, only if it is still the probe. #>
    param([hashtable]$Experiment, [int]$ProcessId)
    $runningProcess = Get-Process -Id $ProcessId -ErrorAction SilentlyContinue
    if ($null -eq $runningProcess -or $runningProcess.ProcessName -ne [System.IO.Path]::GetFileNameWithoutExtension($script:ProbeExecutableName)) { return $false }
    Stop-Process -Id $ProcessId -Force
    return $true
}

function Get-OperationalLogFacts {
    <# The Task Scheduler operational log's entries that name this task, as
       event identifiers and times; the log may be off or unreadable, and
       that is recorded. #>
    param([hashtable]$Experiment, [datetime]$SinceTime)
    $logFacts = [ordered]@{ readable = $false }
    $taskPathText = '\' + $probeTaskName
    try {
        $logEvents = @(Get-WinEvent -FilterHashtable @{ LogName = $operationalLogName; StartTime = $SinceTime } -MaxEvents 1000 -ErrorAction Stop)
    }
    catch {
        $caughtError = $_
        if ([string]$caughtError.FullyQualifiedErrorId -like 'NoMatchingEventsFound*') {
            $logFacts.readable = $true
            $logFacts.events = @()
            $logFacts.note = 'No entries since the experiment began; Task Scheduler history may be off.'
            return $logFacts
        }
        Add-ExperimentProblem -Experiment $Experiment -StepName 'read the Task Scheduler operational log' -CaughtError $caughtError
        return $logFacts
    }
    $logFacts.readable = $true
    $taskEvents = @()
    foreach ($logEvent in ($logEvents | Sort-Object -Property TimeCreated)) {
        $namesTask = $false
        foreach ($eventProperty in @($logEvent.Properties)) {
            if ([string]$eventProperty.Value -eq $taskPathText) { $namesTask = $true }
        }
        if ($namesTask) {
            $taskEvents += , [ordered]@{ eventId = $logEvent.Id; secondsAfterStart = [math]::Round(($logEvent.TimeCreated - $SinceTime).TotalSeconds, 1); level = [string]$logEvent.LevelDisplayName }
        }
    }
    $logFacts.events = $taskEvents
    return $logFacts
}

function Invoke-ScheduledTaskExperiment {
    param([hashtable]$Experiment)
    $taskFacts = [ordered]@{ taskName = $probeTaskName; removed = $false; verifiedGone = $false }
    if (Test-ScheduledTaskPresent -Experiment $Experiment -TaskName $probeTaskName) {
        # A task of that name that this run did not make is left alone.
        $taskFacts.skippedReason = 'a task with the probe name already exists, or could not be looked for; nothing was touched'
        return $taskFacts
    }
    $heartbeatFolderPath = Join-Path $Experiment.Session.ResultsFolderPath $heartbeatFolderName
    $heartbeatPath = Join-Path $heartbeatFolderPath 'heartbeat.txt'
    $exitRequestPath = Join-Path $heartbeatFolderPath 'exit-request.txt'
    $experimentStartedAt = Get-Date
    $experimentStartedAtMilliseconds = Get-UnixMilliseconds
    $taskFacts.registration = [ordered]@{ registered = $false }
    try {
        New-Item -ItemType Directory -Path $heartbeatFolderPath -Force | Out-Null
        $taskFacts.registration = Register-ProbeTask -Experiment $Experiment -HeartbeatFolderPath $heartbeatFolderPath
        if (-not $taskFacts.registration.registered) { return $taskFacts }
        $taskFacts.asRegistered = Get-RegisteredTaskFacts -Experiment $Experiment

        Write-Host '- starting the task'
        $startRequestedAt = Get-UnixMilliseconds
        Start-ScheduledTask -TaskName $probeTaskName -TaskPath '\'
        $firstStart = Wait-ForHeartbeat -Experiment $Experiment -HeartbeatPath $heartbeatPath -EventName 'start' -KnownCount 0 -TimeLimitSeconds $heartbeatWaitSeconds
        $taskFacts.firstStart = [ordered]@{ started = $null -ne $firstStart; taskState = (Get-TaskStateFacts -Experiment $Experiment) }
        if ($null -eq $firstStart) { return $taskFacts }
        $taskFacts.firstStart.secondsFromStartRequest = [math]::Round(($firstStart.unixMilliseconds - $startRequestedAt) / 1000.0, 1)

        Write-Host '- killing the probe''s process'
        $knownStarts = Get-StartCount -Experiment $Experiment -HeartbeatPath $heartbeatPath
        $killedAt = Get-UnixMilliseconds
        $taskFacts.killed = Stop-HeartbeatProcess -Experiment $Experiment -ProcessId $firstStart.processId
        $taskFacts.afterKill = Wait-ForRestart -Experiment $Experiment -HeartbeatPath $heartbeatPath -KnownStartCount $knownStarts -EndedAt $killedAt

        $knownStarts = Get-StartCount -Experiment $Experiment -HeartbeatPath $heartbeatPath
        if (-not $taskFacts.afterKill.restarted) {
            Write-Host '- the task did not restart; starting it again for the failure exit test'
            Start-ScheduledTask -TaskName $probeTaskName -TaskPath '\'
            $startedAgain = Wait-ForHeartbeat -Experiment $Experiment -HeartbeatPath $heartbeatPath -EventName 'start' -KnownCount $knownStarts -TimeLimitSeconds $heartbeatWaitSeconds
            $taskFacts.startedAgainByKit = $null -ne $startedAgain
            if ($null -eq $startedAgain) { return $taskFacts }
            $knownStarts = Get-StartCount -Experiment $Experiment -HeartbeatPath $heartbeatPath
        }

        Write-Host '- asking the probe to exit with failure code 3'
        $knownExits = @(Get-HeartbeatLines -Experiment $Experiment -HeartbeatPath $heartbeatPath | Where-Object { $_.event -eq 'exit' }).Count
        Set-Content -LiteralPath $exitRequestPath -Value 'exit' -Encoding ASCII
        $exitLine = Wait-ForHeartbeat -Experiment $Experiment -HeartbeatPath $heartbeatPath -EventName 'exit' -KnownCount $knownExits -TimeLimitSeconds $exitWaitSeconds
        $taskFacts.failureExit = [ordered]@{ exited = $null -ne $exitLine }
        if ($null -ne $exitLine) {
            $taskFacts.failureExit.exitCode = $exitLine.exitCode
            $taskFacts.afterFailureExit = Wait-ForRestart -Experiment $Experiment -HeartbeatPath $heartbeatPath -KnownStartCount $knownStarts -EndedAt $exitLine.unixMilliseconds
        }
    }
    finally {
        # The name was proved absent before the try, so a task of that name
        # now is this run's, whatever step the run reached: a registration
        # that threw after creating it, or Ctrl+C during one.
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

# Dot sourced (by tests\Test-ScheduledTaskCleanup.ps1), the script only
# defines its functions; run, it runs the experiment.
if ($MyInvocation.InvocationName -ne '.') {
    Invoke-ProbeExperiment -ExperimentSession $ExperimentSession -ExperimentNumber '13' -ScriptName 'Invoke-Experiment13ScheduledTask.ps1' `
        -ResultFileName 'experiment-13-scheduled-task.json' `
        -IntroductionLines @(
            'a per user scheduled task that restarts on failure',
            'This registers one scheduled task for your account, kills its program and makes it fail, and records whether Task Scheduler restarts it.',
            'It takes about seven minutes and needs nothing from you; the task is removed at the end.') `
        -ConfirmationExplanation ('This experiment registers one scheduled task for your own account, "' + $probeTaskName + '", with a logon trigger and restart on failure, ' +
            'runs it, and removes it at the end, also after an error. Endpoint security may notice a new task; that is part of what is recorded.') `
        -ExperimentBody { param([hashtable]$Experiment) Invoke-ScheduledTaskExperiment -Experiment $Experiment }
}
