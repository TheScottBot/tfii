<#
Continuous integration for the Windows experiment kit: builds the probe as
Test-ProbeBuild.ps1 does and runs every mode that needs no one at the
keyboard, so each Windows call of experiments 9 to 12 runs once before the
work machine: the window survey and a short event watch, focus attempts,
the whole named pipe sequence, the keyboard hook, and a chord held by one
probe while a second registers it. The window modes meet a helper window
the test opens itself (HelperWindow.ps1, never a user application): the
survey must list it with its title, which the kit's copy and description
leave out; the event watch must count the helper's create, show, title
changes, hide and destroy, and must not print its titles, and the watch
must say when its hooks are installed; and a focus
attempt aimed at the minimised helper must name it and restore it. It
prints each record without its text fields (titles, SIDs, messages), and
fails on the facts collected in $failures. Writes only into a new folder
under the temporary folder, which is deleted at the end.

    powershell.exe -NoProfile -File tests\Test-ProbeModes.ps1
#>

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version 2.0
. (Join-Path (Split-Path -Parent $PSScriptRoot) 'ExperimentKitCommon.ps1')
. (Join-Path $PSScriptRoot 'HelperWindow.ps1')

$failures = @()
$script:openHelperWindows = @()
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

    # The helper windows' titles share a marker found nowhere else, so any
    # output line holding it is a title the kit or the probe let through.
    $helperTitleMarker = 'tfii helper window ' + [guid]::NewGuid().ToString('N').Substring(0, 8)
    $helperProgramName = [System.IO.Path]::GetFileName([System.Diagnostics.Process]::GetCurrentProcess().MainModule.FileName)

    # Experiment 9: the survey, with a helper window open.
    $surveyHelperTitle = $helperTitleMarker + ' surveyed'
    $surveyHelper = Open-HelperWindow -TitleText $surveyHelperTitle
    $script:openHelperWindows += $surveyHelper
    Write-Host ('=== helper window for the survey: handle ' + $surveyHelper.WindowHandle + ', program ' + $helperProgramName)
    $surveyRun = Invoke-ProbeOnce -Experiment $experiment -ProbeArguments @('windows') -TimeLimitSeconds 60
    if (-not (Close-HelperWindow -HelperWindow $surveyHelper)) { $failures += 'the survey''s helper window did not close' }
    $surveyRecord = Get-FirstProbeRecord -ProbeRun $surveyRun -RecordKind 'survey'
    $windowRecords = Select-ProbeRecords -ProbeRecords $surveyRun.Records -RecordKind 'window'
    Write-Host ('=== windows: ' + $windowRecords.Count + ' window records')
    if ($null -eq $surveyRecord) { $failures += 'windows mode gave no survey record' }
    else { Write-Host ('    survey ' + ((Copy-ProbeRecord -ProbeRecord $surveyRecord) | ConvertTo-Json -Compress)) }
    $helperRecords = @($windowRecords | Where-Object { $_['windowHandle'] -eq $surveyHelper.WindowHandle })
    if ($helperRecords.Count -ne 1) {
        $failures += ('the survey listed the helper window (handle ' + $surveyHelper.WindowHandle + ') ' + $helperRecords.Count + ' times, not once')
    }
    else {
        $helperRecord = $helperRecords[0]
        $copiedHelperRecord = Copy-ProbeRecord -ProbeRecord $helperRecord
        Write-Host ('    helper window ' + ($copiedHelperRecord | ConvertTo-Json -Compress))
        if ([string]$helperRecord['titleText'] -cne $surveyHelperTitle) { $failures += 'the survey did not read the helper window''s title as it was set' }
        if ([string]$helperRecord['programText'] -ne $helperProgramName) { $failures += ('the survey gave the helper window''s program as something other than ' + $helperProgramName) }
        $helperReasons = Get-PublishingRuleReasons -WindowRecord $helperRecord
        if ($helperReasons.Count -gt 0) { $failures += ('the publishing rule would leave out the helper window, an ordinary titled window, for: ' + ($helperReasons -join ', ')) }
        # The kit's redaction as designed: the copy for the results drops
        # every text field, and the title is recorded only as a description.
        $copiedTextFields = @($copiedHelperRecord.get_Keys() | Where-Object { $_ -clike '*Text' })
        if ($copiedTextFields.Count -gt 0) { $failures += ('Copy-ProbeRecord kept the text fields ' + ($copiedTextFields -join ', ')) }
        if (($copiedHelperRecord | ConvertTo-Json -Compress -Depth 6).Contains($helperTitleMarker)) { $failures += 'Copy-ProbeRecord kept the helper window''s title' }
        $titleDescription = Get-TextDescription -Text $helperRecord['titleText']
        if (($titleDescription | ConvertTo-Json -Compress -Depth 6).Contains($helperTitleMarker)) { $failures += 'Get-TextDescription recorded the helper window''s title' }
        if ($titleDescription['length'] -ne $surveyHelperTitle.Length) { $failures += 'Get-TextDescription gave the wrong length for the helper window''s title' }
    }

    # Experiment 9: the event watch, while a helper window is opened,
    # retitled twice and closed. The watch counts events by kind, not by
    # window, so each kind must reach at least what the helper alone causes;
    # its title changes are also counted by program.
    $watchProbe = Start-ProbeProcess -Experiment $experiment -ProbeArguments @('window-events', 'seconds=40', 'poll=500')
    if (-not $watchProbe.Started) { throw ('the window event watch did not start: ' + $watchProbe.StartProblem) }
    # The probe writes its ready record once its hooks are installed and its
    # first poll is taken, so the helper opens only after that.
    $watchReady = Wait-ProbeRecord -RunningProgram $watchProbe -RecordKind 'ready' -TimeLimitSeconds 20
    if ($null -eq $watchReady) { throw 'window-events wrote no ready record within 20 s, so its hooks were never known to be installed before the helper window opened' }
    Write-Host ('=== window-events ready: ' + ((Copy-ProbeRecord -ProbeRecord $watchReady) | ConvertTo-Json -Compress))
    $watchHelper = Open-HelperWindow -TitleText ($helperTitleMarker + ' watched')
    $script:openHelperWindows += $watchHelper
    Write-Host ('=== helper window for the watch: handle ' + $watchHelper.WindowHandle)
    Start-Sleep -Seconds 2
    $watchHelper.SetTitle($helperTitleMarker + ' renamed once')
    Start-Sleep -Seconds 2
    $watchHelper.SetTitle($helperTitleMarker + ' renamed twice')
    Start-Sleep -Seconds 2
    $helperTitleChanges = 2
    # Hidden apart from its close: the hide inside DestroyWindow can reach
    # the probe after the window is gone, when it no longer reads as top
    # level, so only this hide is counted on.
    $watchHelper.Hide()
    Start-Sleep -Seconds 1
    if (-not (Close-HelperWindow -HelperWindow $watchHelper)) { $failures += 'the watch''s helper window did not close' }
    Start-Sleep -Seconds 2
    $watchRun = Complete-RedirectedProgram -Experiment $experiment -RunningProgram $watchProbe -TimeLimitSeconds 30 -StepName 'window event watch' -SendStop
    Show-ProbeRun -Label 'window-events' -ProbeRun $watchRun
    if ($null -eq (Get-FirstProbeRecord -ProbeRun $watchRun -RecordKind 'watch')) { $failures += 'window-events gave no watch record' }
    if ($watchRun.Outcome.stoppedAtTimeLimit) { $failures += 'window-events did not stop on the stop line' }
    $eventKindRecords = Select-ProbeRecords -ProbeRecords $watchRun.Records -RecordKind 'eventKind'
    foreach ($expectedEvent in @(@{ Kind = 'create'; Least = 1 }, @{ Kind = 'show'; Least = 1 }, @{ Kind = 'nameChange'; Least = $helperTitleChanges }, @{ Kind = 'hide'; Least = 1 }, @{ Kind = 'destroy'; Least = 1 })) {
        $kindRecords = @($eventKindRecords | Where-Object { $_['kind'] -eq $expectedEvent.Kind })
        if ($kindRecords.Count -ne 1) { $failures += ('window-events gave ' + $kindRecords.Count + ' records for ' + $expectedEvent.Kind + ' events, not 1'); continue }
        Write-Host ('  ' + $expectedEvent.Kind + ': allCount ' + $kindRecords[0]['allCount'] + ', topLevelCount ' + $kindRecords[0]['topLevelCount'])
        if (-not $kindRecords[0]['installed']) { $failures += ('the ' + $expectedEvent.Kind + ' event hook was not installed, error ' + $kindRecords[0]['installError']); continue }
        if ($kindRecords[0]['topLevelCount'] -lt $expectedEvent.Least) {
            $failures += ('window-events counted ' + $kindRecords[0]['topLevelCount'] + ' top level ' + $expectedEvent.Kind + ' events while the helper window made at least ' + $expectedEvent.Least)
        }
    }
    $pollChangeRecords = Select-ProbeRecords -ProbeRecords $watchRun.Records -RecordKind 'pollChange'
    foreach ($expectedChange in @('appeared', 'titleChanged', 'disappeared')) {
        $changeRecords = @($pollChangeRecords | Where-Object { $_['kind'] -eq $expectedChange })
        if ($changeRecords.Count -ne 1) { $failures += ('window-events gave ' + $changeRecords.Count + ' poll records for ' + $expectedChange + ', not 1'); continue }
        if ($changeRecords[0]['withMatchingEvent'] -lt 1) {
            $failures += ('the poll saw ' + $changeRecords[0]['count'] + ' ' + $expectedChange + ' changes, none matched to an event, though the helper window made one with its events')
        }
    }
    # Program names are file names, never titles; the helper's title changes
    # are counted under its program.
    $nameChangeRecords = Select-ProbeRecords -ProbeRecords $watchRun.Records -RecordKind 'nameChanges'
    $helperNameChanges = @($nameChangeRecords | Where-Object { [string]$_['programText'] -eq $helperProgramName })
    if ($helperNameChanges.Count -ne 1 -or $helperNameChanges[0]['count'] -lt $helperTitleChanges) {
        $failures += ('window-events did not count the helper window''s ' + $helperTitleChanges + ' title changes under ' + $helperProgramName)
    }
    $titledLines = @($watchRun.Lines | Where-Object { $_.Contains($helperTitleMarker) })
    if ($titledLines.Count -gt 0) { $failures += ('window-events printed the helper window''s title in ' + $titledLines.Count + ' lines; the watch must write no title') }

    # Experiment 10: a focus attempt on no window records the refusal.
    $noWindowRun = Invoke-ProbeOnce -Experiment $experiment -ProbeArguments @('focus', 'window=0', 'method=restore', 'delay=0', 'settle=100') -TimeLimitSeconds 30
    Show-ProbeRun -Label 'focus on no window' -ProbeRun $noWindowRun
    $noWindowAttempt = Get-FirstProbeRecord -ProbeRun $noWindowRun -RecordKind 'attempt'
    if ($null -eq $noWindowAttempt) { $failures += 'focus on no window gave no attempt record' }
    elseif ($noWindowAttempt['setForegroundReturned']) { $failures += 'focus on no window says SetForegroundWindow succeeded' }

    # Experiment 10: a focus attempt with restore, aimed at a minimised
    # helper window. Whether Windows lets a background program take the
    # foreground depends on the session, so that is printed as a finding;
    # the probe must name the helper as its target and restore it.
    $focusHelper = Open-HelperWindow -TitleText ($helperTitleMarker + ' focused')
    $script:openHelperWindows += $focusHelper
    $focusHelper.Minimise()
    Start-Sleep -Milliseconds 500
    Write-Host ('=== helper window for focus: handle ' + $focusHelper.WindowHandle + ', minimised ' + $focusHelper.Minimised)
    if (-not $focusHelper.Minimised) { $failures += 'the helper window for focus did not minimise, so the restore is not tested' }
    $focusRun = Invoke-ProbeOnce -Experiment $experiment -ProbeArguments @('focus', ('window=' + $focusHelper.WindowHandle), 'method=restore', 'delay=0', 'settle=500') -TimeLimitSeconds 30
    Show-ProbeRun -Label 'focus on the helper window' -ProbeRun $focusRun
    $helperMinimisedAfter = $focusHelper.Minimised
    $helperVisibleAfter = $focusHelper.Visible
    $focusAttempt = Get-FirstProbeRecord -ProbeRun $focusRun -RecordKind 'attempt'
    $focusStates = @{}
    foreach ($stateRecord in (Select-ProbeRecords -ProbeRecords $focusRun.Records -RecordKind 'state')) { $focusStates[[string]$stateRecord['momentText']] = $stateRecord }
    if ($null -eq $focusAttempt) { $failures += 'focus on the helper window gave no attempt record' }
    else {
        if ($focusAttempt['setForegroundError'] -eq 1400) { $failures += 'focus on the helper window was refused as an invalid window (1400): the probe did not aim at it' }
        if (-not $focusAttempt['restoreCalled']) { $failures += 'focus with restore did not call ShowWindow on the minimised helper window' }
        elseif (-not $focusAttempt['restoreReturned']) { $failures += ('ShowWindow restore returned false for the helper window, which was visible and minimised, error ' + $focusAttempt['restoreError']) }
        Write-Host ('  finding: SetForegroundWindow on the helper window returned ' + $focusAttempt['setForegroundReturned'] + ', error ' + $focusAttempt['setForegroundError'])
    }
    foreach ($momentName in @('before', 'after')) {
        if (-not $focusStates.ContainsKey($momentName)) { $failures += ('focus on the helper window gave no ' + $momentName + ' state'); continue }
        if (-not $focusStates[$momentName]['targetExists']) { $failures += ('the probe''s ' + $momentName + ' state says the helper window does not exist') }
    }
    if ($focusStates.ContainsKey('before') -and -not $focusStates['before']['targetMinimised']) { $failures += 'the probe''s before state does not see the helper window minimised' }
    if ($focusStates.ContainsKey('after')) {
        if ($focusStates['after']['targetMinimised']) { $failures += 'the probe''s after state still sees the helper window minimised' }
        Write-Host ('  finding: after the attempt the helper window is in front: ' + $focusStates['after']['targetIsForeground'])
    }
    # Checked from this process too, not only by the probe's own report.
    if ($helperMinimisedAfter -or -not $helperVisibleAfter) { $failures += ('the helper window is not restored after the attempt (minimised ' + $helperMinimisedAfter + ', visible ' + $helperVisibleAfter + ')') }
    if (-not (Close-HelperWindow -HelperWindow $focusHelper)) { $failures += 'the focus helper window did not close' }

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
    foreach ($openHelperWindow in $script:openHelperWindows) { Close-HelperWindow -HelperWindow $openHelperWindow | Out-Null }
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
