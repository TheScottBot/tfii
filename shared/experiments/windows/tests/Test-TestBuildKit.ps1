<#
Continuous integration for the Windows test build kit (T25, test-build
folder): its logic, with no test framework, as the experiment kit's other
tests. Hidden Windows PowerShell processes stand in for tfiid, the window
provider and tfii.exe, and a script block stands in for the providers
question where an answer from a real daemon is needed. It checks
  - every path the kit writes lies inside the kit's folder;
  - the process record round trips through processes.json;
  - stopping stops a recorded process, leaves alone a process whose id is
    recorded with another start time or another name, reports one that had
    already ended, and keeps processes.json while a process will not end,
    removing it once all have;
  - Invoke-TfiiCommand returns the exit code and both outputs, stops a
    command at the time limit, and says when tfii.exe cannot be started;
  - Start's refusals (an executable missing, an earlier start recorded,
    tfii.exe that cannot be started, recorded in start.json, and a daemon
    already answering), and that a start failing after it started a program
    (the daemon never answering, the record not written, the provider never
    connecting) stops everything it started; and a whole start and stop;
  - the CLI's machine output in its real shapes (a Thing, a search result,
    a providers line) keeps identifiers, public program names and the
    minimised value and keeps titles, window titles, context lines and
    other programs' names only as descriptions; a query's standard error,
    when its words are not kept, only as descriptions (the daemon echoes
    the field before a colon); the providers summary, the found count and
    the leading hyphen refusal;
  - the log record's line limit;
  - the bundle made under invented identities holds the build description
    and the executables' digests, no title, name, machine, domain or path,
    and only JSON files;
  - arguments are quoted as the Microsoft C runtime reads them.
The identifying environment values are set to invented ones for this
process only, and restored at the end. Every process it starts is stopped.
Writes only into a new folder under the temporary folder, which is deleted
at the end. Exits with 1 on any failure.

    powershell.exe -NoProfile -File tests\Test-TestBuildKit.ps1
#>

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version 2.0
. (Join-Path (Split-Path -Parent $PSScriptRoot) 'test-build\TestBuildCommon.ps1')

# Short limits, so the waits that are meant to fail fail quickly.
$script:DaemonWaitLimitSeconds = 3
$script:ProviderSessionWaitLimitSeconds = 3
$script:PollIntervalMilliseconds = 100
$script:CommandTimeLimitSeconds = 3

$failures = @()
$startedPrograms = @()
$powerShellPath = (Get-Command 'powershell.exe').Source
$sleepingArguments = @('-NoProfile', '-NonInteractive', '-Command', 'Start-Sleep -Seconds 120')
$scratchFolderPath = Join-Path ([System.IO.Path]::GetTempPath()) ('tfii-test-build-check-' + [guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $scratchFolderPath | Out-Null

$inventedEnvironment = [ordered]@{
    USERNAME = 'jdoe-buildcheck'
    USERPROFILE = 'C:\Users\jd-profbuild'
    USERDOMAIN = 'FABBUILDDOM'
    USERDNSDOMAIN = 'corp.fabrikambuildcheck.example'
    COMPUTERNAME = 'LAPTOP-BUILDCHECK'
    LOGONSERVER = '\\DC-BUILDCHECK'
}
$savedEnvironment = @{}
foreach ($variableName in @($inventedEnvironment.get_Keys())) {
    $savedEnvironment[$variableName] = [System.Environment]::GetEnvironmentVariable($variableName, 'Process')
}

function New-ScratchKit {
    <# An empty kit folder of the test's own. #>
    param([string]$KitName)
    $kitFolderPath = Join-Path $scratchFolderPath $KitName
    New-Item -ItemType Directory -Path $kitFolderPath | Out-Null
    return $kitFolderPath
}

function Get-StandInKitPaths {
    <# The kit's paths with sleeping Windows PowerShell processes as tfiid
       and the provider, and Windows PowerShell as tfii.exe. #>
    param([string]$KitFolderPath)
    $kitPaths = Get-TestBuildPaths -KitFolderPath $KitFolderPath
    $kitPaths.DaemonExecutablePath = $powerShellPath
    $kitPaths.ProviderExecutablePath = $powerShellPath
    $kitPaths.CommandLineExecutablePath = $powerShellPath
    $kitPaths.DaemonArguments = $sleepingArguments
    $kitPaths.ProviderArguments = $sleepingArguments
    return $kitPaths
}

function Start-SleepingProgram {
    <# A hidden Windows PowerShell that sleeps, as a stand in for a program
       the kit started; noted so the test stops it whatever happens. #>
    $sleepingProgram = Start-Process -FilePath $powerShellPath -ArgumentList $sleepingArguments -WindowStyle Hidden -PassThru
    $script:startedPrograms += , $sleepingProgram
    return $sleepingProgram
}

function New-CommandAnswer {
    <# A result shaped as Invoke-TfiiCommand returns it. #>
    param([bool]$Started = $true, [object]$ExitCode = 0, [string[]]$OutputLines = @(), [string[]]$ErrorLines = @())
    $startProblem = $null
    if (-not $Started) { $startProblem = 'the stand in tfii.exe was refused' }
    return @{ Started = $Started; StartProblem = $startProblem; ProcessId = $null; ExitCode = $ExitCode; TimedOut = $false; OutputLines = @($OutputLines); ErrorLines = @($ErrorLines); DurationMilliseconds = 1 }
}

function Invoke-StandInStart {
    <# Runs Start against stand ins and notes every program it started. #>
    param([hashtable]$KitPaths, [scriptblock]$ProvidersQuery)
    $script:queryCallCount = 0
    $startOutcome = Invoke-TestBuildStart -KitPaths $KitPaths -ProvidersQuery $ProvidersQuery
    foreach ($startedProgram in @($startOutcome.StartedPrograms)) { $script:startedPrograms += , $startedProgram.Program }
    return $startOutcome
}

function Test-AllStartedEnded {
    param([hashtable]$StartOutcome)
    foreach ($startedProgram in @($StartOutcome.StartedPrograms)) {
        $startedProgram.Program.Refresh()
        if (-not $startedProgram.Program.HasExited) { return $false }
    }
    return $true
}

function ConvertTo-ReadableJson {
    <# JSON as Write-ResultFile writes it: Windows PowerShell 5.1 escapes
       angle brackets, which the result writer undoes, and so does this. #>
    param($RecordedValue)
    return (ConvertTo-Json -InputObject $RecordedValue -Depth 16) -replace '\\u003c', '<' -replace '\\u003e', '>'
}

try {
    # Every path the kit writes is inside its folder, and the check behind
    # that is not fooled by .. or a sibling whose name starts the same.
    $kitFolderPath = New-ScratchKit -KitName 'paths'
    $kitPaths = Get-TestBuildPaths -KitFolderPath $kitFolderPath
    $attempt = Get-TestBuildAttempt -KitFolderPath $kitFolderPath -AttemptName 'attempt-check'
    New-Item -ItemType Directory -Path $attempt.FolderPath -Force | Out-Null
    foreach ($writtenPath in @($kitPaths.ProcessRecordFilePath, $kitPaths.AttemptsFolderPath, $attempt.FolderPath, $attempt.DaemonLogPath, $attempt.ProviderLogPath)) {
        if (-not (Test-PathInsideFolder -CandidatePath $writtenPath -FolderPath $kitFolderPath)) { $failures += ('a path the kit writes lies outside its folder: ' + $writtenPath) }
    }
    foreach ($outsidePath in @((Join-Path $kitFolderPath '..\outside.json'), ($kitFolderPath + '-other\x.json'), $scratchFolderPath)) {
        if (Test-PathInsideFolder -CandidatePath $outsidePath -FolderPath $kitFolderPath) { $failures += ('a path outside the kit''s folder was taken as inside it: ' + $outsidePath) }
    }
    $refusedOutside = $false
    try { Start-BackgroundProgram -ProgramPath $powerShellPath -WorkingFolderPath $kitFolderPath -LogPath (Join-Path $scratchFolderPath 'outside.log') | Out-Null }
    catch { $refusedOutside = $true }
    if (-not $refusedOutside) { $failures += 'a log outside the kit''s folder was not refused' }

    # The process record round trips, and stop touches only its own.
    $recordedProgram = Start-SleepingProgram
    $decoyProgram = Start-SleepingProgram
    $renamedProgram = Start-SleepingProgram
    $endedProgram = Start-SleepingProgram
    $recordedRecord = New-ProcessRecord -Role 'daemon' -StartedProgram $recordedProgram -ProgramPath $powerShellPath
    $endedRecord = New-ProcessRecord -Role 'window provider' -StartedProgram $endedProgram -ProgramPath $powerShellPath
    # The decoy's id is recorded with a start time an hour earlier, and the
    # renamed one's under another program's name, as if the kit's process
    # had ended and Windows had given its id to another program since.
    $decoyRecord = New-ProcessRecord -Role 'decoy' -StartedProgram $decoyProgram -ProgramPath $powerShellPath
    $decoyRecord['startTimeUnixMilliseconds'] = [long]$decoyRecord['startTimeUnixMilliseconds'] - 3600000
    $renamedRecord = New-ProcessRecord -Role 'renamed' -StartedProgram $renamedProgram -ProgramPath 'C:\stand-in\tfiid.exe'
    if ((Get-RecordedProcess -ProcessRecord $renamedRecord).State -ne 'foreign') { $failures += 'a recorded id running under another name was not taken as another program' }
    $writtenRecordPath = Write-ProcessRecordFile -KitFolderPath $kitFolderPath -AttemptName $attempt.Name -ProcessRecords @($recordedRecord, $endedRecord, $decoyRecord, $renamedRecord)
    if ($writtenRecordPath -ne $kitPaths.ProcessRecordFilePath) { $failures += ('the process record was written to ' + $writtenRecordPath) }
    $readRecordFile = Read-ProcessRecordFile -KitFolderPath $kitFolderPath
    if ([string]$readRecordFile['attempt'] -ne $attempt.Name) { $failures += 'the process record lost its attempt' }
    $readRecords = @($readRecordFile['processes'])
    if ($readRecords.Count -ne 4) { $failures += ('the process record read back ' + $readRecords.Count + ' processes, not 4') }
    else {
        foreach ($fieldName in @('role', 'processId', 'processName', 'startTimeUnixMilliseconds')) {
            if ([string]$readRecords[0][$fieldName] -ne [string]$recordedRecord[$fieldName]) { $failures += ('the process record changed ' + $fieldName) }
        }
    }
    Stop-Process -Id $endedProgram.Id -Force
    $endedProgram.WaitForExit(10000) | Out-Null
    $stopOutcomes = Stop-RecordedProcesses -ProcessRecords $readRecords
    $outcomesByRole = @{}
    foreach ($stopOutcome in $stopOutcomes) { $outcomesByRole[[string]$stopOutcome['role']] = $stopOutcome }
    if ([string]$stopOutcomes[0]['role'] -ne 'renamed') { $failures += 'the last recorded process was not stopped first' }
    $recordedProgram.Refresh()
    if (-not $recordedProgram.HasExited) { $failures += 'the recorded process is still running after the stop' }
    if ($outcomesByRole['daemon']['outcome'] -ne 'stopped' -or -not $outcomesByRole['daemon']['confirmedEnded']) { $failures += ('the recorded process was reported as ' + $outcomesByRole['daemon']['outcome']) }
    foreach ($foreignRole in @('decoy', 'renamed')) {
        if (-not ([string]$outcomesByRole[$foreignRole]['outcome']).Contains('another program')) { $failures += ('the ' + $foreignRole + ' was reported as ' + $outcomesByRole[$foreignRole]['outcome']) }
    }
    $decoyProgram.Refresh()
    if ($decoyProgram.HasExited) { $failures += 'the process with a recorded id but another start time was stopped' }
    $renamedProgram.Refresh()
    if ($renamedProgram.HasExited) { $failures += 'the process with a recorded id but another name was stopped' }
    if ($outcomesByRole['window provider']['outcome'] -ne 'had already ended') { $failures += ('the ended process was reported as ' + $outcomesByRole['window provider']['outcome']) }

    # Stop keeps processes.json while a process will not end, and removes it
    # once every one has; with nothing recorded it does nothing.
    $stopKitFolderPath = New-ScratchKit -KitName 'stop'
    $stopAttempt = Get-TestBuildAttempt -KitFolderPath $stopKitFolderPath -AttemptName 'attempt-stop'
    New-Item -ItemType Directory -Path $stopAttempt.FolderPath -Force | Out-Null
    $stubbornProgram = Start-SleepingProgram
    Write-ProcessRecordFile -KitFolderPath $stopKitFolderPath -AttemptName $stopAttempt.Name -ProcessRecords @((New-ProcessRecord -Role 'daemon' -StartedProgram $stubbornProgram -ProgramPath $powerShellPath)) | Out-Null
    $stopKitPaths = Get-TestBuildPaths -KitFolderPath $stopKitFolderPath
    $keptStop = Invoke-TestBuildStop -KitFolderPath $stopKitFolderPath -StopAction { param($TargetProcessId) }
    if ($keptStop.AllEnded) { $failures += 'stop reported every process ended though one was still running' }
    if (-not (Test-Path -LiteralPath $stopKitPaths.ProcessRecordFilePath -PathType Leaf)) { $failures += 'stop removed processes.json while a process was still running' }
    $finishedStop = Invoke-TestBuildStop -KitFolderPath $stopKitFolderPath
    $stubbornProgram.Refresh()
    if (-not $finishedStop.AllEnded -or -not $stubbornProgram.HasExited) { $failures += 'stop did not stop the recorded process on its second run' }
    if (Test-Path -LiteralPath $stopKitPaths.ProcessRecordFilePath) { $failures += 'stop kept processes.json after every process had ended' }
    if ((Invoke-TestBuildStop -KitFolderPath $stopKitFolderPath).Recorded) { $failures += 'stop found a record after removing it' }
    if (@(Get-ChildItem -LiteralPath $stopAttempt.FolderPath -Filter 'stop-*.json').Count -ne 2) { $failures += 'stop did not record each of its two runs' }

    # Invoke-TfiiCommand: exit code and both outputs, the time limit, and a
    # program that cannot be started.
    $commandKitFolderPath = New-ScratchKit -KitName 'command'
    $commandKitPaths = Get-StandInKitPaths -KitFolderPath $commandKitFolderPath
    $commandExperiment = Start-ExperimentRecord -ExperimentSession (New-TestBuildFolderSession -FolderPath $commandKitFolderPath) -ScriptName 'check' -ResultFileName 'check.json'
    $exitResult = Invoke-TfiiCommand -Experiment $commandExperiment -KitPaths $commandKitPaths -CommandArguments @('-NoProfile', '-NonInteractive', '-Command', 'Write-Output ''first line''; [Console]::Error.WriteLine(''said on error''); exit 4')
    if ($exitResult.ExitCode -ne 4) { $failures += ('the command''s exit code was read as ' + $exitResult.ExitCode + ', not 4') }
    if (@($exitResult.OutputLines) -notcontains 'first line') { $failures += 'the command''s output was not read' }
    if (@($exitResult.ErrorLines) -notcontains 'said on error') { $failures += 'the command''s standard error was not read' }
    if ($exitResult.TimedOut) { $failures += 'a command that ended was reported as stopped at the limit' }
    $slowResult = Invoke-TfiiCommand -Experiment $commandExperiment -KitPaths $commandKitPaths -CommandArguments @('-NoProfile', '-NonInteractive', '-Command', 'Start-Sleep -Seconds 60')
    if (-not $slowResult.TimedOut) { $failures += 'a command past the time limit was not reported as stopped' }
    if ($slowResult.DurationMilliseconds -gt 30000) { $failures += ('a command past the time limit ran for ' + $slowResult.DurationMilliseconds + ' ms') }
    if ($null -ne $slowResult.ProcessId -and $null -ne (Get-Process -Id $slowResult.ProcessId -ErrorAction SilentlyContinue)) {
        $failures += 'a command past the time limit is still running'
        Stop-Process -Id $slowResult.ProcessId -Force
    }
    # A tfii.exe that holds JSON, not a program, which Windows refuses.
    $refusedKitPaths = Get-TestBuildPaths -KitFolderPath $commandKitFolderPath
    Write-ResultFile -ExperimentSession (New-TestBuildFolderSession -FolderPath $commandKitFolderPath) -FileName 'tfii.exe' -ResultObject ([ordered]@{ standIn = 'not a program' }) | Out-Null
    $refusedResult = Invoke-TfiiCommand -Experiment $commandExperiment -KitPaths $refusedKitPaths -CommandArguments @('--json', 'providers')
    if ($refusedResult.Started -or -not $refusedResult.StartProblem) { $failures += 'a tfii.exe that cannot be started was not reported as such' }

    # Start's refusals.
    $missingKitFolderPath = New-ScratchKit -KitName 'start-missing'
    $missingKitPaths = Get-StandInKitPaths -KitFolderPath $missingKitFolderPath
    $missingKitPaths.DaemonExecutablePath = Join-Path $missingKitFolderPath 'tfiid.exe'
    $missingOutcome = Invoke-StandInStart -KitPaths $missingKitPaths -ProvidersQuery { param($QueryExperiment, $QueryKitPaths) $script:queryCallCount += 1; New-CommandAnswer -ExitCode 6 }
    if ($missingOutcome.Refusal -ne 'missing executables' -or $script:queryCallCount -ne 0) { $failures += ('a missing executable gave the refusal [' + $missingOutcome.Refusal + ']') }
    if (Test-Path -LiteralPath $missingKitPaths.AttemptsFolderPath) { $failures += 'a refused start for a missing executable wrote an attempt' }

    $recordedKitFolderPath = New-ScratchKit -KitName 'start-recorded'
    $recordedKitPaths = Get-StandInKitPaths -KitFolderPath $recordedKitFolderPath
    Write-ProcessRecordFile -KitFolderPath $recordedKitFolderPath -AttemptName 'attempt-earlier' -ProcessRecords @() | Out-Null
    $recordedOutcome = Invoke-StandInStart -KitPaths $recordedKitPaths -ProvidersQuery { param($QueryExperiment, $QueryKitPaths) $script:queryCallCount += 1; New-CommandAnswer -ExitCode 6 }
    if ($recordedOutcome.Refusal -ne 'an earlier start is recorded' -or @($recordedOutcome.StartedPrograms).Count -ne 0) { $failures += ('an earlier record gave the refusal [' + $recordedOutcome.Refusal + ']') }

    $answeringKitFolderPath = New-ScratchKit -KitName 'start-answering'
    $answeringKitPaths = Get-StandInKitPaths -KitFolderPath $answeringKitFolderPath
    $answeringOutcome = Invoke-StandInStart -KitPaths $answeringKitPaths -ProvidersQuery { param($QueryExperiment, $QueryKitPaths) $script:queryCallCount += 1; New-CommandAnswer -ExitCode 0 }
    if ($answeringOutcome.Refusal -ne 'a daemon already answers' -or @($answeringOutcome.StartedPrograms).Count -ne 0) { $failures += ('a daemon already answering gave the refusal [' + $answeringOutcome.Refusal + ']') }
    if (Test-Path -LiteralPath $answeringKitPaths.ProcessRecordFilePath) { $failures += 'a start refused for a daemon already answering wrote processes.json' }

    $unstartableKitFolderPath = New-ScratchKit -KitName 'start-unstartable'
    $unstartableKitPaths = Get-StandInKitPaths -KitFolderPath $unstartableKitFolderPath
    $unstartableOutcome = Invoke-StandInStart -KitPaths $unstartableKitPaths -ProvidersQuery { param($QueryExperiment, $QueryKitPaths) $script:queryCallCount += 1; New-CommandAnswer -Started $false -ExitCode $null }
    if ($unstartableOutcome.Refusal -ne 'tfii.exe cannot be started' -or @($unstartableOutcome.StartedPrograms).Count -ne 0) { $failures += ('a tfii.exe that cannot start gave the refusal [' + $unstartableOutcome.Refusal + ']') }
    $unstartableRecord = Read-TestBuildJsonFile -JsonFilePath (Join-Path (Get-TestBuildAttempt -KitFolderPath $unstartableKitFolderPath -AttemptName $unstartableOutcome.AttemptName).FolderPath 'start.json')
    if ($null -eq $unstartableRecord -or [string]$unstartableRecord['findings']['refusal'] -ne 'tfii.exe cannot be started' -or $unstartableRecord['findings']['firstProvidersAnswer']['started']) {
        $failures += 'a tfii.exe that cannot start was not recorded in start.json'
    }

    # A start that fails after starting a program stops all it started.
    $silentKitFolderPath = New-ScratchKit -KitName 'start-silent-daemon'
    $silentKitPaths = Get-StandInKitPaths -KitFolderPath $silentKitFolderPath
    $silentOutcome = Invoke-StandInStart -KitPaths $silentKitPaths -ProvidersQuery { param($QueryExperiment, $QueryKitPaths) $script:queryCallCount += 1; New-CommandAnswer -ExitCode 6 }
    if ($silentOutcome.Succeeded -or $null -ne $silentOutcome.Refusal -or @($silentOutcome.StartedPrograms).Count -ne 1) { $failures += 'a daemon that never answers did not end the start as a failure after starting it' }
    if (-not (Test-AllStartedEnded -StartOutcome $silentOutcome)) { $failures += 'a daemon that never answered was left running' }
    if (Test-Path -LiteralPath $silentKitPaths.ProcessRecordFilePath) { $failures += 'processes.json was kept after a failed start had stopped everything' }
    $silentRecord = Read-TestBuildJsonFile -JsonFilePath (Join-Path (Get-TestBuildAttempt -KitFolderPath $silentKitFolderPath -AttemptName $silentOutcome.AttemptName).FolderPath 'start.json')
    if ($null -eq $silentRecord -or -not $silentRecord['findings']['cleanup']['allEnded'] -or $null -eq $silentRecord['findings']['daemonAnswer']['lastAnswer']) {
        $failures += 'a failed start did not record its last answer and its clean up'
    }

    $unwritableKitFolderPath = New-ScratchKit -KitName 'start-unwritable'
    $unwritableKitPaths = Get-StandInKitPaths -KitFolderPath $unwritableKitFolderPath
    # A folder where processes.json should go makes the record fail to write.
    New-Item -ItemType Directory -Path $unwritableKitPaths.ProcessRecordFilePath | Out-Null
    $unwritableOutcome = Invoke-StandInStart -KitPaths $unwritableKitPaths -ProvidersQuery { param($QueryExperiment, $QueryKitPaths) $script:queryCallCount += 1; New-CommandAnswer -ExitCode 6 }
    if ($unwritableOutcome.Succeeded -or @($unwritableOutcome.StartedPrograms).Count -ne 1) { $failures += 'a record that could not be written did not end the start as a failure' }
    if (-not (Test-AllStartedEnded -StartOutcome $unwritableOutcome)) { $failures += 'a daemon whose record could not be written was left running, unrecorded' }

    $lonelyKitFolderPath = New-ScratchKit -KitName 'start-lonely-daemon'
    $lonelyKitPaths = Get-StandInKitPaths -KitFolderPath $lonelyKitFolderPath
    $lonelyOutcome = Invoke-StandInStart -KitPaths $lonelyKitPaths -ProvidersQuery {
        param($QueryExperiment, $QueryKitPaths)
        $script:queryCallCount += 1
        if ($script:queryCallCount -eq 1) { return New-CommandAnswer -ExitCode 6 }
        New-CommandAnswer -ExitCode 0 -OutputLines @('{"provider_id":"win32-windows","display_name":"win32-windows","sessions":[]}')
    }
    if ($lonelyOutcome.Succeeded -or @($lonelyOutcome.StartedPrograms).Count -ne 2) { $failures += 'a provider that never connects did not end the start as a failure after starting both' }
    if (-not (Test-AllStartedEnded -StartOutcome $lonelyOutcome)) { $failures += 'a start whose provider never connected left a program running' }
    if (Test-Path -LiteralPath $lonelyKitPaths.ProcessRecordFilePath) { $failures += 'processes.json was kept after the provider''s failed start had stopped everything' }

    # A whole start and stop.
    $wholeKitFolderPath = New-ScratchKit -KitName 'start-whole'
    $wholeKitPaths = Get-StandInKitPaths -KitFolderPath $wholeKitFolderPath
    $wholeOutcome = Invoke-StandInStart -KitPaths $wholeKitPaths -ProvidersQuery {
        param($QueryExperiment, $QueryKitPaths)
        $script:queryCallCount += 1
        if ($script:queryCallCount -eq 1) { return New-CommandAnswer -ExitCode 6 }
        $recordSoFar = Read-ProcessRecordFile -KitFolderPath $QueryKitPaths.KitFolderPath
        $providerIds = @(@($recordSoFar['processes']) | Where-Object { $_['role'] -eq 'window provider' } | ForEach-Object { $_['processId'] })
        if ($providerIds.Count -eq 0) { return New-CommandAnswer -ExitCode 0 }
        New-CommandAnswer -ExitCode 0 -OutputLines @('{"provider_id":"win32-windows","display_name":"win32-windows","sessions":[{"instance_label":"Windows","status":{"state":"healthy"},"process_id":' + $providerIds[0] + '}]}')
    }
    if (-not $wholeOutcome.Succeeded) { $failures += 'a start whose daemon answered and whose provider connected did not succeed' }
    if (-not $wholeOutcome.Findings['providerSessionProcessIdMatches']) { $failures += 'the provider''s session was not matched to the process start recorded' }
    $wholeRecord = Read-ProcessRecordFile -KitFolderPath $wholeKitFolderPath
    if ($null -eq $wholeRecord -or @($wholeRecord['processes']).Count -ne 2) { $failures += 'a whole start did not record both programs' }
    $wholeStop = Invoke-TestBuildStop -KitFolderPath $wholeKitFolderPath
    if (-not $wholeStop.AllEnded -or -not (Test-AllStartedEnded -StartOutcome $wholeOutcome)) { $failures += 'stop did not end both programs of a whole start' }

    # The CLI's machine output in its real shapes.
    $outputSession = New-TestBuildFolderSession -FolderPath $attempt.FolderPath
    $sensitiveTexts = New-Object System.Collections.Generic.List[string]
    $titleText = 'Quarterly budget secretword'
    $notepadThing = '{"id":"win32-windows:3:4242","provider":"win32-windows","details":{"title":"TITLE","kind":"win32.window","application":{"bundle_identifier":"notepad.exe","display_name":"Notepad"},"focusable":{"state":"focusable"},"metadata":[{"name":"minimised","value":"no","searchable":false}],"icon":{"source":"bundle","bundle_identifier":"notepad.exe"},"anchors":{"process_id":4242,"window_number":198004,"window_title":"TITLE","bounds":{"x":0,"y":0,"width":800,"height":600}}}}'.Replace('TITLE', $titleText)
    $ledgerThing = '{"id":"win32-windows:3:4243","provider":"win32-windows","details":{"title":"Plan secretword","kind":"win32.window","application":{"bundle_identifier":"fabrikamledger.exe","display_name":"Fabrikam Ledger"},"focusable":{"state":"focusable"},"metadata":[{"name":"minimised","value":"yes","searchable":false}],"icon":{"source":"bundle","bundle_identifier":"fabrikamledger.exe"},"anchors":{"process_id":4243,"window_number":198010,"window_title":"Plan secretword"}}}'
    $searchLine = '{"thing":' + $ledgerThing + ',"context":"Fabrikam Ledger ' + [char]0x00B7 + ' Window"}'
    $providersLines = @('{"provider_id":"browser-bridge","display_name":"Browser bridge","sessions":[]}', '{"provider_id":"win32-windows","display_name":"win32-windows","sessions":[{"instance_label":"Windows","status":{"state":"healthy"},"process_id":4321}]}')
    $listRecord = ConvertTo-TfiiCommandRecord -CommandArguments @('--json', 'list') -QueryText '' -KeepQueryText $false `
        -CommandResult (New-CommandAnswer -OutputLines @($notepadThing, $ledgerThing, 'not JSON: secretword')) -ExperimentSession $outputSession -SensitiveTexts $sensitiveTexts
    $searchRecord = ConvertTo-TfiiCommandRecord -CommandArguments @('--json', 'search', 'ledger plan') -QueryText 'ledger plan' -KeepQueryText $false `
        -CommandResult (New-CommandAnswer -OutputLines @($searchLine)) -ExperimentSession $outputSession -SensitiveTexts $sensitiveTexts
    $providersRecord = ConvertTo-TfiiCommandRecord -CommandArguments @('--json', 'providers') -QueryText '' -KeepQueryText $false `
        -CommandResult (New-CommandAnswer -OutputLines $providersLines) -ExperimentSession $outputSession -SensitiveTexts $sensitiveTexts
    $outputJson = ConvertTo-ReadableJson -RecordedValue @($listRecord, $searchRecord, $providersRecord)
    foreach ($forbiddenText in @('secretword', 'Quarterly', 'fabrikamledger', 'Fabrikam Ledger', 'ledger plan')) {
        if ($outputJson.IndexOf($forbiddenText, [System.StringComparison]::OrdinalIgnoreCase) -ge 0) { $failures += ('the recorded output holds ' + $forbiddenText) }
    }
    foreach ($keptText in @('win32-windows:3:4242', '"notepad.exe"', '"Notepad"', 'win32.window', '<other program 1>', '<query text>', '"Browser bridge"', '"healthy"')) {
        if ($outputJson.IndexOf($keptText) -lt 0) { $failures += ('the recorded output lost ' + $keptText) }
    }
    $notepadDetails = $listRecord['output'][0]['details']
    if ($notepadDetails['title'] -isnot [System.Collections.IDictionary] -or $notepadDetails['title']['length'] -ne $titleText.Length) { $failures += 'a title was not recorded as its description' }
    if ($notepadDetails['anchors']['window_title'] -isnot [System.Collections.IDictionary]) { $failures += 'a window title in the anchors was not recorded as its description' }
    if ($notepadDetails['metadata'][0]['value'] -ne 'no' -or $listRecord['output'][1]['details']['metadata'][0]['value'] -ne 'yes') { $failures += 'the minimised value was not kept' }
    if ($searchRecord['output'][0]['context'] -isnot [System.Collections.IDictionary]) { $failures += 'a context line was not recorded as its description' }
    if ($providersRecord['output'][1]['sessions'][0]['process_id'] -ne 4321) { $failures += 'a session''s process id was not kept' }

    # A query's standard error, when its words are not kept.
    foreach ($echoCase in @(@{ Query = 'Budget: Q3'; Echo = 'Budget is not a filter field'; Echoed = 'Budget' }, @{ Query = 'ab:x'; Echo = 'ab is not a filter field'; Echoed = 'ab is' })) {
        $echoRecord = ConvertTo-TfiiCommandRecord -CommandArguments @('--json', 'search', $echoCase.Query) -QueryText $echoCase.Query -KeepQueryText $false `
            -CommandResult (New-CommandAnswer -ExitCode 2 -ErrorLines @($echoCase.Echo)) -ExperimentSession $outputSession -SensitiveTexts (New-Object System.Collections.Generic.List[string])
        $echoJson = ConvertTo-ReadableJson -RecordedValue $echoRecord
        if ($echoJson.IndexOf($echoCase.Echoed) -ge 0) { $failures += ('the query [' + $echoCase.Query + '] leaked through standard error: ' + $echoJson) }
        if ($echoRecord['standardError'][0] -isnot [System.Collections.IDictionary] -or $echoRecord['standardError'][0]['length'] -ne $echoCase.Echo.Length) { $failures += ('the standard error of [' + $echoCase.Query + '] was not recorded as its description') }
    }
    $keptEchoRecord = ConvertTo-TfiiCommandRecord -CommandArguments @('--json', 'search', 'Budget: Q3') -QueryText 'Budget: Q3' -KeepQueryText $true `
        -CommandResult (New-CommandAnswer -ExitCode 2 -ErrorLines @('Budget is not a filter field')) -ExperimentSession $outputSession -SensitiveTexts (New-Object System.Collections.Generic.List[string])
    if ($keptEchoRecord['command'] -ne 'tfii --json search Budget: Q3' -or $keptEchoRecord['standardError'][0] -ne 'Budget is not a filter field') { $failures += 'words the author kept were not kept with their standard error' }

    # The providers summary, the found count and the leading hyphen refusal.
    $sessionSummary = Get-ProviderSessionSummary -OutputLines ($providersLines + @('not JSON'))
    if ($sessionSummary.SessionCount -ne 1 -or @($sessionSummary.ProcessIds) -notcontains 4321) { $failures += ('the providers summary read ' + $sessionSummary.SessionCount + ' sessions') }
    if ((Get-ProviderSessionSummary -OutputLines @($providersLines[0])).SessionCount -ne 0) { $failures += 'another provider''s line was read as the window provider''s' }
    if ((Get-FoundThingCount -OutputLines @($notepadThing, $ledgerThing)) -ne 2 -or (Get-FoundThingCount -OutputLines @($searchLine)) -ne 1 -or (Get-FoundThingCount -OutputLines $providersLines) -ne 0) { $failures += 'Things were miscounted' }
    if ($null -eq (Get-QueryTextRefusal -QueryText '-json notepad')) { $failures += 'words with a leading hyphen were not refused' }
    if ($null -ne (Get-QueryTextRefusal -QueryText 'notepad -draft')) { $failures += 'words with a hyphen inside were refused' }

    # The log record's line limit.
    $logLines = @('{"event":"line_one"}', 'line two', 'line three', 'line four', '{"event":"line_five"}')
    $logScript = (@($logLines) | ForEach-Object { '[Console]::Error.WriteLine(''' + $_.Replace('''', '''''') + ''')' }) -join '; '
    $encodedLogScript = [System.Convert]::ToBase64String([System.Text.Encoding]::Unicode.GetBytes($logScript))
    $limitedLogProgram = Start-BackgroundProgram -ProgramPath $powerShellPath -ArgumentList @('-NoProfile', '-NonInteractive', '-EncodedCommand', $encodedLogScript) -WorkingFolderPath $kitFolderPath -LogPath (Join-Path $attempt.FolderPath 'limit.log')
    $script:startedPrograms += , $limitedLogProgram
    if (-not $limitedLogProgram.WaitForExit(60000)) { $failures += 'the stand in program writing a log did not end' }
    $savedLineLimit = $script:LogLineLimit
    $script:LogLineLimit = 3
    $limitedLogRecord = ConvertTo-LogRecord -LogPath (Join-Path $attempt.FolderPath 'limit.log')
    $script:LogLineLimit = $savedLineLimit
    if ($limitedLogRecord['lineCount'] -lt 5 -or $limitedLogRecord['keptLineCount'] -ne 3) { $failures += ('the log record kept ' + $limitedLogRecord['keptLineCount'] + ' of ' + $limitedLogRecord['lineCount'] + ' lines, not the newest 3') }
    elseif ($limitedLogRecord['lines'][2] -isnot [System.Collections.IDictionary] -or $limitedLogRecord['lines'][2]['event'] -ne 'line_five') { $failures += 'the log record did not keep the newest line last, as its fields' }

    # The bundle, under invented identities.
    foreach ($variableName in @($inventedEnvironment.get_Keys())) {
        [System.Environment]::SetEnvironmentVariable($variableName, $inventedEnvironment[$variableName], 'Process')
    }
    $script:IdentifyingValuesForNames = $null
    $bundleKitFolderPath = New-ScratchKit -KitName 'bundle'
    $bundleKitPaths = Get-TestBuildPaths -KitFolderPath $bundleKitFolderPath
    $bundleKitSession = New-TestBuildFolderSession -FolderPath $bundleKitFolderPath
    Write-ResultFile -ExperimentSession $bundleKitSession -FileName 'build-info.json' -ResultObject ([ordered]@{ commit = 'c0ffee1234'; profile = 'release' }) | Out-Null
    # A stand in executable: only its digest and size are read.
    Write-ResultFile -ExperimentSession $bundleKitSession -FileName 'tfiid.exe' -ResultObject ([ordered]@{ standIn = 'daemon' }) | Out-Null
    $bundleAttempt = Get-TestBuildAttempt -KitFolderPath $bundleKitFolderPath -AttemptName 'attempt-bundle'
    New-Item -ItemType Directory -Path $bundleAttempt.FolderPath -Force | Out-Null
    $bundleAttemptSession = New-TestBuildFolderSession -FolderPath $bundleAttempt.FolderPath
    $tryExperiment = Start-ExperimentRecord -ExperimentSession $bundleAttemptSession -ScriptName 'Invoke-TestBuildTry.ps1' -ResultFileName 'try-check.json'
    Save-ExperimentRecord -Experiment $tryExperiment -Findings ([ordered]@{ commands = @($listRecord, $searchRecord); note = 'run by jdoe-buildcheck on LAPTOP-BUILDCHECK at corp.fabrikambuildcheck.example' })
    $bundleLogLines = @(
        '{"event":"daemon_started","protocol":{"major":0,"minor":2},"where":"C:\\Users\\jd-profbuild\\Desktop\\test-build"}',
        'thread main panicked for jdoe-buildcheck on LAPTOP-BUILDCHECK in FABBUILDDOM, joined to corp.fabrikambuildcheck.example'
    )
    $bundleLogScript = (@($bundleLogLines) | ForEach-Object { '[Console]::Error.WriteLine(''' + $_.Replace('''', '''''') + ''')' }) -join '; '
    $encodedBundleLogScript = [System.Convert]::ToBase64String([System.Text.Encoding]::Unicode.GetBytes($bundleLogScript))
    foreach ($logPath in @($bundleAttempt.DaemonLogPath, $bundleAttempt.ProviderLogPath)) {
        $loggingProgram = Start-BackgroundProgram -ProgramPath $powerShellPath -ArgumentList @('-NoProfile', '-NonInteractive', '-EncodedCommand', $encodedBundleLogScript) -WorkingFolderPath $bundleKitFolderPath -LogPath $logPath
        $script:startedPrograms += , $loggingProgram
        if (-not $loggingProgram.WaitForExit(60000)) { $failures += 'the stand in program writing a log did not end' }
    }
    $bundleBaseFolderPath = Join-Path $scratchFolderPath 'bundle-base'
    New-Item -ItemType Directory -Path $bundleBaseFolderPath | Out-Null
    $bundleSession = @{
        KitVersion = $script:ExperimentKitVersion
        StartedAt = Get-Date
        FolderName = 'tfii-experiments-check'
        OutputBasePath = $bundleBaseFolderPath
        OutputLocationKind = 'test folder'
        OutputLocationReason = 'a test'
        ResultsFolderPath = (Join-Path $bundleBaseFolderPath 'tfii-experiments-check')
        ScriptRecords = @()
        Problems = @()
        WrittenFileNames = @()
        ExperimentChoices = @('test build')
        ProbeBuild = $null
        ProbeBuildFolderPath = $null
        ProbeExecutablePath = $null
        ProbeBuildFolderRemoved = $null
        OtherProgramNames = @()
        KeptProgramNames = @()
        Rerun = $false
    }
    New-Item -ItemType Directory -Path $bundleSession.ResultsFolderPath | Out-Null
    $bundleExperiment = Start-ExperimentRecord -ExperimentSession $bundleSession -ScriptName 'Save-TestBuildBundle.ps1' -ResultFileName 'test-build.json'
    $bundleFindings = Add-TestBuildBundleFiles -Experiment $bundleExperiment -KitFolderPath $bundleKitFolderPath
    if ($null -eq $bundleFindings['build'] -or $bundleFindings['build']['commit'] -ne 'c0ffee1234') { $failures += 'the bundle did not hold the build description' }
    $daemonExecutableRecord = $bundleFindings['executables'][0]
    $expectedDigest = (Get-FileHash -LiteralPath $bundleKitPaths.DaemonExecutablePath -Algorithm SHA256).Hash
    if (-not $daemonExecutableRecord['present'] -or $daemonExecutableRecord['sha256'] -ne $expectedDigest -or $daemonExecutableRecord['sizeBytes'] -ne (Get-Item -LiteralPath $bundleKitPaths.DaemonExecutablePath).Length) { $failures += 'the bundle did not hold the executable''s digest and size' }
    if ($bundleFindings['executables'][1]['present']) { $failures += 'an absent executable was recorded as present' }
    Save-ExperimentRecord -Experiment $bundleExperiment -Findings $bundleFindings
    Complete-ExperimentSession -ExperimentSession $bundleSession
    $zipPath = Join-Path $bundleBaseFolderPath 'tfii-experiments-check.zip'
    if (-not (Test-Path -LiteralPath $zipPath)) { $failures += 'the bundle made no zip' }
    else {
        $expandedFolderPath = Join-Path $scratchFolderPath 'expanded'
        Expand-Archive -LiteralPath $zipPath -DestinationPath $expandedFolderPath
        $bundledFiles = @(Get-ChildItem -LiteralPath $expandedFolderPath -File -Recurse)
        foreach ($bundledFile in $bundledFiles) {
            if ($bundledFile.Extension -ne '.json') { $failures += ('the bundle holds a file that is not JSON: ' + $bundledFile.Name) }
        }
        $bundledNames = @($bundledFiles | ForEach-Object { $_.Name })
        foreach ($expectedName in @('attempt-bundle-try-check.json', 'attempt-bundle-tfiid-log.json', 'attempt-bundle-provider-log.json', 'test-build.json', 'manifest.json')) {
            if ($bundledNames -notcontains $expectedName) { $failures += ('the bundle lacks ' + $expectedName) }
        }
        $bundledText = ($bundledFiles | ForEach-Object { Get-Content -LiteralPath $_.FullName -Raw -Encoding UTF8 }) -join "`n"
        foreach ($forbiddenText in @('secretword', 'Quarterly', 'fabrikamledger', 'Fabrikam Ledger', 'jdoe-buildcheck', 'jd-profbuild', 'LAPTOP-BUILDCHECK', 'FABBUILDDOM', 'fabrikambuildcheck')) {
            if ($bundledText.IndexOf($forbiddenText, [System.StringComparison]::OrdinalIgnoreCase) -ge 0) { $failures += ('the bundle holds ' + $forbiddenText) }
        }
        foreach ($keptText in @('daemon_started', '<user name>', '<machine name>', '<domain>', 'win32-windows:3:4242', 'c0ffee1234', $expectedDigest)) {
            if ($bundledText.IndexOf($keptText) -lt 0) { $failures += ('the bundle lost ' + $keptText) }
        }
    }

    # Quoting as the Microsoft C runtime reads a command line.
    $quotingCases = @(
        @{ Text = 'notepad'; Quoted = 'notepad' },
        @{ Text = 'two words'; Quoted = '"two words"' },
        @{ Text = 'say "hi"'; Quoted = '"say \"hi\""' },
        @{ Text = 'end\'; Quoted = 'end\' },
        @{ Text = 'a b\'; Quoted = '"a b\\"' },
        @{ Text = 'a\"b'; Quoted = '"a\\\"b"' },
        @{ Text = ''; Quoted = '""' }
    )
    foreach ($quotingCase in $quotingCases) {
        $quotedText = ConvertTo-QuotedArgument -ArgumentText $quotingCase.Text
        if ($quotedText -cne $quotingCase.Quoted) { $failures += ('[' + $quotingCase.Text + '] was quoted as [' + $quotedText + '], not [' + $quotingCase.Quoted + ']') }
    }
}
catch {
    $failures += ('the test stopped: ' + $_.Exception.Message + ' at line ' + $_.InvocationInfo.ScriptLineNumber)
}
finally {
    foreach ($variableName in @($savedEnvironment.Keys)) {
        [System.Environment]::SetEnvironmentVariable($variableName, $savedEnvironment[$variableName], 'Process')
    }
    foreach ($startedProgram in $startedPrograms) {
        try {
            if (-not $startedProgram.HasExited) {
                $startedProgram.Kill()
                $startedProgram.WaitForExit(10000) | Out-Null
            }
        }
        catch { $failures += ('a program the test started could not be stopped: ' + $_.Exception.Message) }
    }
    foreach ($startedProgram in $startedPrograms) {
        if (-not $startedProgram.HasExited) { $failures += ('a program the test started is still running: ' + $startedProgram.Id) }
    }
    Remove-Item -LiteralPath $scratchFolderPath -Recurse -Force
}

if ($failures.Count -gt 0) {
    foreach ($failure in $failures) { Write-Host ('FAILED: ' + $failure) }
    exit 1
}
Write-Host ('the test build kit holds: paths, the process record, stop, the CLI runner, start''s refusals and clean up, output and standard error protection, the log limit, the bundle, quoting; ' + $startedPrograms.Count + ' programs started and stopped')
exit 0
