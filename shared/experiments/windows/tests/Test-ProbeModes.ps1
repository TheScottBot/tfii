<#
Continuous integration for the Windows experiment kit: builds the probe as
Test-ProbeBuild.ps1 does and runs every mode that needs no one at the
keyboard, so each Windows call of experiments 9 to 12 runs once before the
work machine: the window survey and a short event watch, a focus attempt on
no window, the whole named pipe sequence, the keyboard hook, and a chord
held by one probe while a second registers it. It prints each record
without its text fields (titles, SIDs, messages), and fails on the facts
collected in $failures. Writes only into a new folder under the temporary
folder, which is deleted at the end.

    powershell.exe -NoProfile -File tests\Test-ProbeModes.ps1
#>

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version 2.0
. (Join-Path (Split-Path -Parent $PSScriptRoot) 'ExperimentKitCommon.ps1')

$failures = @()
$scratchFolderPath = Join-Path ([System.IO.Path]::GetTempPath()) ('tfii-probe-modes-' + [guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $scratchFolderPath | Out-Null
$experimentSession = @{
    ResultsFolderPath = $scratchFolderPath; Problems = @(); ProbeBuild = $null; ProbeBuildFolderPath = $null
    ProbeExecutablePath = $null; ProbeBuildFolderRemoved = $null; OtherProgramNames = @(); KeptProgramNames = @()
}
$experiment = Start-ExperimentRecord -ExperimentSession $experimentSession -ScriptName 'Test-ProbeModes.ps1' -ResultFileName $null

function Show-ProbeRun {
    <# Prints a run's outcome and its records, without their text fields. #>
    param([string]$Label, $ProbeRun)
    Write-Host ('=== ' + $Label + ' outcome: ' + ($ProbeRun.Outcome | ConvertTo-Json -Compress -Depth 4))
    foreach ($probeRecord in @($ProbeRun.Records)) {
        $shownRecord = Copy-ProbeRecord -ProbeRecord $probeRecord
        # An error record's step, exception and message are the probe's own
        # words about the runner, so they are shown to make a failure readable.
        if ($probeRecord.recordKind -eq 'error') {
            foreach ($fieldName in @('step', 'exceptionText', 'messageText', 'reasonText')) {
                if ($probeRecord.Contains($fieldName)) { $shownRecord[$fieldName] = $probeRecord[$fieldName] }
            }
        }
        Write-Host ('    ' + $probeRecord.recordKind + ' ' + ($shownRecord | ConvertTo-Json -Compress -Depth 4))
    }
}

function Get-FirstProbeRecord {
    param($ProbeRun, [string]$RecordKind)
    $foundRecords = Select-ProbeRecords -ProbeRecords $ProbeRun.Records -RecordKind $RecordKind
    if ($foundRecords.Count -gt 0) { return $foundRecords[0] }
    return $null
}

try {
    $buildFacts = Get-ExperimentProbe -Experiment $experiment
    if (-not $buildFacts.built) { throw 'the probe did not build' }

    # Experiment 9: the survey, then a short event watch.
    $surveyRun = Invoke-ProbeOnce -Experiment $experiment -ProbeArguments @('windows') -TimeLimitSeconds 60
    $surveyRecord = Get-FirstProbeRecord -ProbeRun $surveyRun -RecordKind 'survey'
    $windowCount = (Select-ProbeRecords -ProbeRecords $surveyRun.Records -RecordKind 'window').Count
    Write-Host ('=== windows: ' + $windowCount + ' window records')
    if ($null -eq $surveyRecord) { $failures += 'windows mode gave no survey record' }
    else { Write-Host ('    survey ' + ((Copy-ProbeRecord -ProbeRecord $surveyRecord) | ConvertTo-Json -Compress)) }
    $watchProbe = Start-ProbeProcess -Experiment $experiment -ProbeArguments @('window-events', 'seconds=20', 'poll=500')
    Start-Sleep -Seconds 3
    $watchRun = Complete-RedirectedProgram -Experiment $experiment -RunningProgram $watchProbe -TimeLimitSeconds 30 -StepName 'window event watch' -SendStop
    Show-ProbeRun -Label 'window-events' -ProbeRun $watchRun
    if ($null -eq (Get-FirstProbeRecord -ProbeRun $watchRun -RecordKind 'watch')) { $failures += 'window-events gave no watch record' }
    if ($watchRun.Outcome.stoppedAtTimeLimit) { $failures += 'window-events did not stop on the stop line' }

    # Experiment 10: a focus attempt on no window at all.
    $focusRun = Invoke-ProbeOnce -Experiment $experiment -ProbeArguments @('focus', 'window=0', 'method=restore', 'delay=0', 'settle=100') -TimeLimitSeconds 30
    Show-ProbeRun -Label 'focus' -ProbeRun $focusRun
    if ($null -eq (Get-FirstProbeRecord -ProbeRun $focusRun -RecordKind 'attempt')) { $failures += 'focus gave no attempt record' }

    # Experiment 11: the whole pipe sequence.
    $pipeName = 'tfii-probe-modes-' + [guid]::NewGuid().ToString('N').Substring(0, 8)
    $serverProbe = Start-ProbeProcess -Experiment $experiment -ProbeArguments @('pipe-server', ('name=' + $pipeName), 'seconds=120')
    $serverReady = Wait-ProbeRecord -RunningProgram $serverProbe -RecordKind 'ready' -TimeLimitSeconds 20
    $clientRuns = [ordered]@{}
    foreach ($identityName in @('anonymous', 'restricted', 'user')) {
        $clientRuns[$identityName] = Invoke-ProbeOnce -Experiment $experiment -ProbeArguments @('pipe-client', ('name=' + $pipeName), ('identity=' + $identityName)) -TimeLimitSeconds 30
        Show-ProbeRun -Label ('pipe-client ' + $identityName) -ProbeRun $clientRuns[$identityName]
    }
    $squatFirst = Invoke-ProbeOnce -Experiment $experiment -ProbeArguments @('pipe-create', ('name=' + $pipeName), 'first=true', 'hold=0') -TimeLimitSeconds 30
    $squatMore = Invoke-ProbeOnce -Experiment $experiment -ProbeArguments @('pipe-create', ('name=' + $pipeName), 'first=false', 'hold=0') -TimeLimitSeconds 30
    Show-ProbeRun -Label 'pipe-create first' -ProbeRun $squatFirst
    Show-ProbeRun -Label 'pipe-create not first' -ProbeRun $squatMore
    $serverRun = Complete-RedirectedProgram -Experiment $experiment -RunningProgram $serverProbe -TimeLimitSeconds 15 -StepName 'pipe server' -SendStop
    Show-ProbeRun -Label 'pipe-server' -ProbeRun $serverRun
    if ($null -eq $serverReady -or -not $serverReady.created) { $failures += 'the pipe server did not get ready' }
    # A refused identity passes if it was refused (access denied is the
    # expected code) or never connected with its reason recorded; a client
    # that connected, or stopped with no client record, fails.
    foreach ($refusedName in @('anonymous', 'restricted')) {
        $clientRecord = Get-FirstProbeRecord -ProbeRun $clientRuns[$refusedName] -RecordKind 'client'
        if ($null -eq $clientRecord) { $failures += ($refusedName + ' gave no client record') }
        elseif ($clientRecord['connected']) { $failures += ($refusedName + ' connected') }
        elseif ($clientRecord['attempted'] -and $clientRecord['errorCode'] -eq 0) { $failures += ($refusedName + ' did not connect, with no error recorded') }
        elseif (-not $clientRecord['attempted'] -and [string]::IsNullOrEmpty([string]$clientRecord['reasonText'])) { $failures += ($refusedName + ' was not attempted, with no reason recorded') }
        elseif ($clientRecord['attempted'] -and $clientRecord['errorCode'] -ne 5) { Write-Host ('  finding: ' + $refusedName + ' was refused with error ' + $clientRecord['errorCode'] + ', not access denied') }
    }
    $userRecord = Get-FirstProbeRecord -ProbeRun $clientRuns['user'] -RecordKind 'client'
    if ($null -eq $userRecord -or -not $userRecord['connected']) { $failures += 'the user could not connect' }
    $connectionRecords = Select-ProbeRecords -ProbeRecords $serverRun.Records -RecordKind 'connection'
    if ($connectionRecords.Count -ne 1) { $failures += ('the server accepted ' + $connectionRecords.Count + ' connections, not 1') }
    else {
        if ($connectionRecords[0]['requestText'] -cne 'hello as user') { $failures += 'the accepted connection was not the user''s' }
        if (-not ($connectionRecords[0]['impersonatedMatchesUser'] -and $connectionRecords[0]['processMatchesUser'])) { $failures += 'the server did not read the user both ways' }
    }
    $squatRecord = Get-FirstProbeRecord -ProbeRun $squatFirst -RecordKind 'instance'
    if ($null -eq $squatRecord -or $squatRecord['created']) { $failures += 'a first instance was created on a held name' }

    # Experiment 12: the hook installs and stops on the stop line; a chord
    # held by one probe is refused to a second with 1409.
    $hookProbe = Start-ProbeProcess -Experiment $experiment -ProbeArguments @('keyboard-hook', 'seconds=30')
    $hookRecord = Wait-ProbeRecord -RunningProgram $hookProbe -RecordKind 'hook' -TimeLimitSeconds 20
    $hookRun = Complete-RedirectedProgram -Experiment $experiment -RunningProgram $hookProbe -TimeLimitSeconds 15 -StepName 'keyboard hook' -SendStop
    if ($null -ne $hookRecord) { Write-Host ('=== keyboard-hook: ' + ((Copy-ProbeRecord -ProbeRecord $hookRecord) | ConvertTo-Json -Compress)) }
    Show-ProbeRun -Label 'keyboard-hook' -ProbeRun $hookRun
    if ($null -eq $hookRecord -or -not $hookRecord['installed']) { $failures += 'the keyboard hook was not installed' }
    if ($hookRun.Outcome.stoppedAtTimeLimit) { $failures += 'the hook probe did not stop on the stop line' }
    $holderProbe = Start-ProbeProcess -Experiment $experiment -ProbeArguments @('hot-keys', 'seconds=60', 'chord=1:7:122')
    $holderReady = Wait-ProbeRecord -RunningProgram $holderProbe -RecordKind 'ready' -TimeLimitSeconds 20
    $secondRun = Invoke-ProbeOnce -Experiment $experiment -ProbeArguments @('hot-keys', 'seconds=1', 'chord=1:7:122', 'chord=2:8:69') -TimeLimitSeconds 30
    $holderRun = Complete-RedirectedProgram -Experiment $experiment -RunningProgram $holderProbe -TimeLimitSeconds 15 -StepName 'chord holder' -SendStop
    Show-ProbeRun -Label 'hot-keys holder' -ProbeRun $holderRun
    Show-ProbeRun -Label 'hot-keys second' -ProbeRun $secondRun
    if ($null -eq $holderReady -or $holderReady['registeredCount'] -ne 1) { $failures += 'the holder probe did not register its chord' }
    # Assigned before filtering: Select-ProbeRecords returns its array as one
    # object, so piping the call itself would hand Where-Object the whole
    # array as a single item. Chord 2 is Win+E, which the shell holds, so it
    # is refused with 1409 too; only chord 1 is held by the holder probe.
    $secondRegistrations = Select-ProbeRecords -ProbeRecords $secondRun.Records -RecordKind 'registration'
    $heldRecords = @($secondRegistrations | Where-Object { $_['chordId'] -eq 1 })
    if ($heldRecords.Count -ne 1 -or $heldRecords[0]['registered'] -or $heldRecords[0]['errorCode'] -ne 1409) { $failures += 'a chord held by another probe was not refused with 1409' }
}
finally {
    Remove-ExperimentProbe -ExperimentSession $experimentSession
    Remove-Item -LiteralPath $scratchFolderPath -Recurse -Force -ErrorAction SilentlyContinue
}
foreach ($problem in @($experiment.Problems)) { Write-Host ('problem: ' + $problem.step) }
if ($failures.Count -gt 0) {
    foreach ($failure in $failures) { Write-Host ('FAILED: ' + $failure) }
    exit 1
}
Write-Host 'every probe mode that needs no one at the keyboard ran as expected'
exit 0
