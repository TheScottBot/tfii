<#
Continuous integration only, on a GitHub runner: builds the probe as
Test-ProbeBuild.ps1 does and runs the modes the reruns of experiments 9, 10
and 12 added, against helper windows of the test's own (HelperWindow.ps1)
and keys it sends itself (KeyboardInput.ps1):
  - the survey: the probe's copy of the publishing rule must agree with the
    kit's Get-PublishingRuleReasons on every window of the runner, and
    publish the helper window
  - the event watch for published windows only: while one helper opens and
    is hidden and another opens and is closed directly, the poll must see
    two published windows come and two go, each matched to an event, and
    the closed helper's going matched by its destroy event, which the
    probe's fixed matching keeps although the window has gone
  - the provider focus of rerun 10: aimed at a minimised helper, with each
    of the three grants (the provider's process id, ASFW_ANY, none) made by
    the rerun's own consumer window, which the test presses itself, the
    provider must restore it and report its state; the grant must name the
    process the rerun says; with no go it must give up at its limit
  - the summon modes of rerun 12: Ctrl+Alt+Space sent to the hot key mode,
    and a Right Shift double tap sent to the hook mode, must each create
    one window of the probe's own and close it by its two second timer,
    not by the stop; two taps too far apart, or with Left Shift between,
    must not count as a double tap
Whether Windows lets each window come to the front is printed as a finding,
since it depends on the runner's session. What needs a person cannot run
here and is left to the work machine: another virtual desktop (the runner
has one desktop, and making another needs the shell's keys or an
undocumented interface), a Store application (the runner has none), an
elevated window, and where typed letters land. Prints records without their
text fields. Every probe it starts is stopped at the end, whatever failed,
before the probe's build folder is deleted. Writes only into a new folder
under the temporary folder, which is deleted at the end.

    powershell.exe -NoProfile -File tests\Test-RerunModes.ps1
#>

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version 2.0
# Rerun 10 brings experiment 10 and the kit's common functions with it; it
# is dot sourced before this test's session exists, as dot sourcing binds
# its parameter, the session, in this scope.
. (Join-Path (Split-Path -Parent $PSScriptRoot) 'Invoke-Rerun10ConsumerFocus.ps1')
. (Join-Path $PSScriptRoot 'HelperWindow.ps1')
. (Join-Path $PSScriptRoot 'KeyboardInput.ps1')

$failures = @()
$script:openHelperWindows = @()
$script:startedProbes = @()
$scratchFolderPath = Join-Path ([System.IO.Path]::GetTempPath()) ('tfii-rerun-modes-' + [guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $scratchFolderPath | Out-Null
$experimentSession = @{
    ResultsFolderPath = $scratchFolderPath; Problems = @(); ProbeBuild = $null; ProbeBuildFolderPath = $null
    ProbeExecutablePath = $null; ProbeBuildFolderRemoved = $null; OtherProgramNames = @(); KeptProgramNames = @()
}
$experiment = Start-ExperimentRecord -ExperimentSession $experimentSession -ScriptName 'Test-RerunModes.ps1' -ResultFileName $null
$virtualKeys = @{ Control = 0xA2; Alt = 0xA4; Space = 0x20; LeftShift = 0xA0; RightShift = 0xA1 }

function Show-Records {
    <# Prints a run's records of some kinds, without their text fields. #>
    param([string]$Label, $ProbeRun, [string[]]$RecordKinds)
    Write-Host ('=== ' + $Label + ' outcome: ' + ($ProbeRun.Outcome | ConvertTo-Json -Compress -Depth 4))
    foreach ($probeRecord in @($ProbeRun.Records)) {
        if ($RecordKinds -notcontains $probeRecord.recordKind) { continue }
        Write-Host ('    ' + $probeRecord.recordKind + ' ' + ((Copy-ProbeRecord -ProbeRecord $probeRecord) | ConvertTo-Json -Compress -Depth 4))
    }
}

function Get-KindRecord {
    <# The one record of a kind whose field has a value, or $null. #>
    param($ProbeRun, [string]$RecordKind, [string]$FieldName, $FieldValue)
    $kindRecords = Select-ProbeRecords -ProbeRecords $ProbeRun.Records -RecordKind $RecordKind
    $matchingRecords = @($kindRecords | Where-Object { [string]::IsNullOrEmpty($FieldName) -or $_[$FieldName] -eq $FieldValue })
    if ($matchingRecords.Count -eq 1) { return $matchingRecords[0] }
    return $null
}

function Start-TrackedProbe {
    <# Starts the probe and keeps it for the final stop. #>
    param([string[]]$ProbeArguments)
    $startedProbe = Start-ProbeProcess -Experiment $experiment -ProbeArguments $ProbeArguments
    $script:startedProbes += , $startedProbe
    return $startedProbe
}

function Send-Tap {
    <# One key pressed and released; the number of events accepted. #>
    param([int]$VirtualKey)
    return [TestKeyboardInput]::PressKey([uint16]$VirtualKey)
}

function Test-SummonRun {
    <# The checks both summon modes share: armed, one summon whose window
       was made and then closed, and the foreground printed as a finding. #>
    param([string]$Label, $ProbeRun, $ReadyRecord)
    $summonFailures = @()
    Show-Records -Label $Label -ProbeRun $ProbeRun -RecordKinds @('ready', 'summon', 'activation', 'closed', 'summonSummary', 'error')
    if ($null -eq $ReadyRecord -or -not $ReadyRecord['armed']) { return , @($Label + ' was not armed') }
    $summonRecord = Get-KindRecord -ProbeRun $ProbeRun -RecordKind 'summon' -FieldName 'summonNumber' -FieldValue 1
    $activationRecord = Get-KindRecord -ProbeRun $ProbeRun -RecordKind 'activation' -FieldName 'summonNumber' -FieldValue 1
    $closedRecord = Get-KindRecord -ProbeRun $ProbeRun -RecordKind 'closed' -FieldName 'summonNumber' -FieldValue 1
    $summaryRecord = Get-KindRecord -ProbeRun $ProbeRun -RecordKind 'summonSummary' -FieldName $null -FieldValue $null
    if ($null -eq $summonRecord -or -not $summonRecord['windowCreated']) { $summonFailures += ($Label + ' did not create its window on the trigger') }
    if ($null -eq $activationRecord) { $summonFailures += ($Label + ' recorded no activation after its settle time') }
    else { Write-Host ('  finding: ' + $Label + ' window in front ' + $activationRecord['windowInFront'] + ', SetForegroundWindow returned ' + $summonRecord['setForegroundReturned']) }
    if ($null -eq $closedRecord -or -not ($closedRecord['destroyed'] -and $closedRecord['windowGone'])) { $summonFailures += ($Label + ' did not close its window') }
    elseif ($closedRecord['closedBy'] -ne 'timer') { $summonFailures += ($Label + ' window was closed by ' + $closedRecord['closedBy'] + ', not by its two second timer') }
    if ($null -eq $summaryRecord -or $summaryRecord['summons'] -ne 1) { $summonFailures += ($Label + ' did not summon exactly once') }
    if ($ProbeRun.Outcome.stoppedAtTimeLimit) { $summonFailures += ($Label + ' did not stop on the stop line') }
    return , $summonFailures
}

try {
    $buildFacts = Get-ExperimentProbe -Experiment $experiment
    if (-not $buildFacts.built) { throw 'the probe did not build' }
    $helperTitleMarker = 'tfii rerun helper ' + [guid]::NewGuid().ToString('N').Substring(0, 8)

    # Rerun 9: the probe's rule agrees with the kit's on every window.
    $surveyHelper = Open-HelperWindow -TitleText ($helperTitleMarker + ' surveyed')
    $script:openHelperWindows += $surveyHelper
    $windowSurvey = Invoke-WindowSurvey -Experiment $experiment
    if (-not (Close-HelperWindow -HelperWindow $surveyHelper)) { $failures += 'the survey''s helper window did not close' }
    $disagreements = 0
    $helperPublished = $false
    foreach ($windowRecord in @($windowSurvey.Windows)) {
        $kitPublishes = (Get-PublishingRuleReasons -WindowRecord $windowRecord).Count -eq 0
        if ($null -eq $windowRecord['probePublishes'] -or $kitPublishes -ne [bool]$windowRecord['probePublishes']) { $disagreements += 1 }
        if ($windowRecord['windowHandle'] -eq $surveyHelper.WindowHandle) { $helperPublished = [bool]$windowRecord['probePublishes'] }
    }
    Write-Host ('=== survey: ' + @($windowSurvey.Windows).Count + ' windows, ' + $disagreements + ' where the probe''s rule and the kit''s disagree, ' +
        (Select-ProbeRecords -ProbeRecords $windowSurvey.Records -RecordKind 'storeFrame').Count + ' Store frames')
    if (@($windowSurvey.Windows).Count -eq 0) { $failures += 'the survey listed no windows' }
    if ($disagreements -gt 0) { $failures += ('the probe''s publishing rule and the kit''s disagree on ' + $disagreements + ' windows') }
    if (-not $helperPublished) { $failures += 'the probe''s publishing rule would not publish the helper window' }

    # Rerun 9: the event watch for published windows only.
    $watchProbe = Start-TrackedProbe -ProbeArguments @('window-events', 'seconds=60', 'poll=500')
    if (-not $watchProbe.Started) { throw ('the window event watch did not start: ' + $watchProbe.StartProblem) }
    if ($null -eq (Wait-ProbeRecord -RunningProgram $watchProbe -RecordKind 'ready' -TimeLimitSeconds 20)) { throw 'window-events wrote no ready record within 20 s' }
    $hiddenHelper = Open-HelperWindow -TitleText ($helperTitleMarker + ' hidden later')
    $script:openHelperWindows += $hiddenHelper
    Start-Sleep -Seconds 2
    $closedHelper = Open-HelperWindow -TitleText ($helperTitleMarker + ' closed')
    $script:openHelperWindows += $closedHelper
    Start-Sleep -Seconds 2
    # Closed while publishable, so its going is a disappearance a destroy
    # event must match.
    if (-not (Close-HelperWindow -HelperWindow $closedHelper)) { $failures += 'the closed helper window did not close' }
    Start-Sleep -Seconds 2
    # Hidden while it exists, so it stops being publishable with a hide.
    $hiddenHelper.Hide()
    Start-Sleep -Seconds 2
    if (-not (Close-HelperWindow -HelperWindow $hiddenHelper)) { $failures += 'the hidden helper window did not close' }
    Start-Sleep -Seconds 2
    $watchRun = Complete-RedirectedProgram -Experiment $experiment -RunningProgram $watchProbe -TimeLimitSeconds 30 -StepName 'window event watch' -SendStop
    Show-Records -Label 'window-events' -ProbeRun $watchRun -RecordKinds @('pollChange', 'publishableChange', 'error')
    # A poll can fall between a helper's creation and its showing, or its
    # hiding and its destruction, so a window that came or went may be
    # counted as becoming or stopping being publishable instead; each pair
    # is checked together. The closed helper went between two polls in one
    # DestroyWindow, so its disappearance must be matched by its destroy
    # event, which arrives once the window is gone.
    $changeCounts = @{}
    foreach ($changeKind in @('appeared', 'becamePublishable', 'disappeared', 'stoppedBeingPublishable')) {
        $changeRecord = Get-KindRecord -ProbeRun $watchRun -RecordKind 'publishableChange' -FieldName 'kind' -FieldValue $changeKind
        if ($null -eq $changeRecord) { $failures += ('window-events gave no single publishable ' + $changeKind + ' record'); continue }
        $changeCounts[$changeKind] = $changeRecord
        if ($changeRecord['withLifecycleEvent'] -ge 0) { Write-Host ('  finding: publishable ' + $changeKind + ' ' + $changeRecord['count'] + ', matched by a create or destroy event ' + $changeRecord['withLifecycleEvent']) }
    }
    foreach ($changePair in @(@{ Name = 'came'; Kinds = @('appeared', 'becamePublishable') }, @{ Name = 'went'; Kinds = @('disappeared', 'stoppedBeingPublishable') })) {
        $pairCount = 0
        $pairMatched = 0
        foreach ($changeKind in $changePair.Kinds) {
            if (-not $changeCounts.ContainsKey($changeKind)) { continue }
            $pairCount += $changeCounts[$changeKind]['count']
            $pairMatched += $changeCounts[$changeKind]['withMatchingEvent']
        }
        if ($pairCount -lt 2 -or $pairMatched -lt 2) {
            $failures += ('the poll saw ' + $pairCount + ' published windows that ' + $changePair.Name + ', ' + $pairMatched + ' matched to an event, though the two helpers made 2')
        }
    }
    if ($changeCounts.ContainsKey('disappeared') -and $changeCounts['disappeared']['withLifecycleEvent'] -lt 1) {
        $failures += ('of ' + $changeCounts['disappeared']['count'] + ' published windows that disappeared, none was matched by a destroy event, though the closed helper was destroyed')
    }
    $titledLines = @($watchRun.Lines | Where-Object { $_.Contains($helperTitleMarker) })
    if ($titledLines.Count -gt 0) { $failures += ('window-events printed a helper window''s title in ' + $titledLines.Count + ' lines') }

    # Rerun 10: the provider restores a minimised helper after the consumer
    # window's grant and go; whether it comes to the front is a finding.
    Initialize-ForegroundConsumer
    foreach ($foregroundGrant in $foregroundGrants) {
        $focusHelper = Open-HelperWindow -TitleText ($helperTitleMarker + ' focused, grant ' + $foregroundGrant.Name)
        $script:openHelperWindows += $focusHelper
        $focusHelper.Minimise()
        Start-Sleep -Milliseconds 500
        if (-not $focusHelper.Minimised) { $failures += 'the helper window for focus did not minimise, so the restore is not tested' }
        $provider = Start-FocusProvider -Experiment $experiment -WindowHandle $focusHelper.WindowHandle -SignalWaitSeconds 30
        $script:startedProbes += , $provider.Probe
        if ($null -eq $provider.Ready) { $failures += ('the focus provider gave no ready record, grant ' + $foregroundGrant.Name); continue }
        if ($provider.Ready['processId'] -ne $provider.Probe.Process.Id) { $failures += 'the focus provider''s ready record names another process' }
        $signalFacts = Send-FocusSignal -Experiment $experiment -Provider $provider -ForegroundGrant $foregroundGrant -TimeLimitSeconds 20 -PressAfterMilliseconds 300
        Write-Host ('=== provider-focus, grant ' + $foregroundGrant.Name + ': ' + ($signalFacts | ConvertTo-Json -Compress -Depth 5))
        if (-not $signalFacts.consumerPressed -or -not $signalFacts.Contains('consumer')) { $failures += ('the consumer window was not pressed or made no grant record, grant ' + $foregroundGrant.Name); continue }
        $consumerGrant = $signalFacts.consumer
        # On a runner no one is at the keyboard, so Windows may refuse the
        # grant (error 5, access denied); that is printed as a finding. The
        # provider's attempt, restore and settle check are required either
        # way, since they follow go, not the grant.
        Write-Host ('  finding: grant ' + $foregroundGrant.Name + ', consumer window in front ' + $consumerGrant.consumerWindowInFront + ', foreground process the kit ' + $consumerGrant.foregroundProcessIsTheKit + ', grant returned ' + $(if ($consumerGrant.Contains('grantReturned')) { $consumerGrant.grantReturned } else { 'not called' }))
        if ($foregroundGrant.Name -ne 'none' -and -not $consumerGrant.grantCalled) { $failures += 'the consumer did not call AllowSetForegroundWindow' }
        if ($foregroundGrant.Name -eq 'none' -and $consumerGrant.grantCalled) { $failures += 'the consumer granted in the no grant control' }
        if ($foregroundGrant.Name -eq 'any' -and $consumerGrant.grantCalled -and -not ($consumerGrant.grantedToAnyProcess -and -not $consumerGrant.grantedToTheProvider)) { $failures += 'the ASFW_ANY grant did not name any process' }
        if ($foregroundGrant.Name -eq 'provider' -and $consumerGrant.grantCalled -and -not ($consumerGrant.grantedToTheProvider -and -not $consumerGrant.grantedToAnyProcess)) { $failures += 'the provider grant did not name the provider''s process' }
        if (-not $signalFacts.Contains('attempt')) {
            $failures += ('the provider made no attempt after go, grant ' + $foregroundGrant.Name + '; written ' + ($signalFacts['goSignal'] | ConvertTo-Json -Compress) +
                ', read ' + $(if ($signalFacts.Contains('signalRead')) { $signalFacts['signalRead'] | ConvertTo-Json -Compress } else { 'no signalRead record' }))
        }
        elseif (-not ($signalFacts.attempt['restoreCalled'] -and $signalFacts.attempt['restoreReturned'])) { $failures += 'the provider did not restore the minimised helper window' }
        if (-not $signalFacts.Contains('settle')) { $failures += 'the provider recorded no settle check' }
        if (-not $signalFacts.Contains('after') -or $signalFacts['after'].targetMinimised) { $failures += 'the provider''s after state is missing or still minimised' }
        if ($focusHelper.Minimised) { $failures += 'the helper window is still minimised after the provider''s attempt' }
        Write-Host ('  finding: grant ' + $foregroundGrant.Name + ', in front and not minimised: ' + $signalFacts['inFrontAndNotMinimised'])
        if (-not (Close-HelperWindow -HelperWindow $focusHelper)) { $failures += 'the focus helper window did not close' }
    }
    # With no go, the provider gives up at its limit and says so.
    $waitingProvider = Start-FocusProvider -Experiment $experiment -WindowHandle 0 -SignalWaitSeconds 2
    $script:startedProbes += , $waitingProvider.Probe
    if ($null -eq $waitingProvider.Ready) { $failures += 'the unsignalled focus provider gave no ready record' }
    else {
        Start-Sleep -Seconds 4
        $waitingRun = Complete-RedirectedProgram -Experiment $experiment -RunningProgram $waitingProvider.Probe -TimeLimitSeconds 10 -StepName 'unsignalled focus provider'
        $notSignalled = Get-KindRecord -ProbeRun $waitingRun -RecordKind 'notSignalled' -FieldName $null -FieldValue $null
        if ($null -eq $notSignalled -or -not $notSignalled['timedOut']) { $failures += 'the unsignalled provider did not record that its wait timed out' }
        else {
            # The test closes the provider's input only after 4 s, which
            # also ends an unbounded wait; giving up by 3 s shows the 2 s
            # limit itself ended it.
            $waitedMilliseconds = $notSignalled['unixMilliseconds'] - $waitingProvider.Ready['unixMilliseconds']
            if ($waitedMilliseconds -gt 3000) { $failures += ('the unsignalled provider gave up after ' + $waitedMilliseconds + ' ms, not at its 2 second limit') }
        }
        if ($waitingRun.Outcome.stoppedAtTimeLimit) { $failures += 'the unsignalled provider had to be stopped' }
        # Select-ProbeRecords returns its array whole, so its count is read
        # directly: wrapped in @() it would always count one.
        $waitingAttempts = Select-ProbeRecords -ProbeRecords $waitingRun.Records -RecordKind 'attempt'
        if ($waitingAttempts.Count -gt 0) { $failures += 'the unsignalled provider attempted focus' }
    }

    # Rerun 12: a hot key summons one window of the probe's own.
    $hotKeyProbe = Start-TrackedProbe -ProbeArguments @('summon-hot-key', 'seconds=60', 'modifiers=3', 'key=32')
    $hotKeyReady = Wait-ProbeRecord -RunningProgram $hotKeyProbe -RecordKind 'ready' -TimeLimitSeconds 20
    if ($null -ne $hotKeyReady -and $hotKeyReady['armed']) {
        $acceptedEvents = [TestKeyboardInput]::SendKey($virtualKeys.Control, $false) + [TestKeyboardInput]::SendKey($virtualKeys.Alt, $false) +
            (Send-Tap -VirtualKey $virtualKeys.Space) + [TestKeyboardInput]::SendKey($virtualKeys.Alt, $true) + [TestKeyboardInput]::SendKey($virtualKeys.Control, $true)
        if ($acceptedEvents -ne 6) { $failures += ('SendInput accepted ' + $acceptedEvents + ' of the chord''s 6 events, so the hot key check proves nothing') }
        Start-Sleep -Seconds 4
    }
    $hotKeyRun = Complete-RedirectedProgram -Experiment $experiment -RunningProgram $hotKeyProbe -TimeLimitSeconds 15 -StepName 'summon after a hot key' -SendStop
    $failures += Test-SummonRun -Label 'summon-hot-key' -ProbeRun $hotKeyRun -ReadyRecord $hotKeyReady

    # Rerun 12: a Right Shift double tap summons one window; two taps too
    # far apart, or with Left Shift between, do not count.
    $tapProbe = Start-TrackedProbe -ProbeArguments @('summon-double-tap', 'seconds=60')
    $tapReady = Wait-ProbeRecord -RunningProgram $tapProbe -RecordKind 'ready' -TimeLimitSeconds 20
    if ($null -ne $tapReady -and $tapReady['armed']) {
        $acceptedEvents = Send-Tap -VirtualKey $virtualKeys.RightShift
        Start-Sleep -Milliseconds 700
        $acceptedEvents += Send-Tap -VirtualKey $virtualKeys.RightShift
        Start-Sleep -Milliseconds 1000
        $acceptedEvents += Send-Tap -VirtualKey $virtualKeys.RightShift
        Start-Sleep -Milliseconds 50
        $acceptedEvents += Send-Tap -VirtualKey $virtualKeys.LeftShift
        Start-Sleep -Milliseconds 50
        $acceptedEvents += Send-Tap -VirtualKey $virtualKeys.RightShift
        Start-Sleep -Milliseconds 1000
        $acceptedEvents += Send-Tap -VirtualKey $virtualKeys.RightShift
        Start-Sleep -Milliseconds 80
        $acceptedEvents += Send-Tap -VirtualKey $virtualKeys.RightShift
        if ($acceptedEvents -ne 14) { $failures += ('SendInput accepted ' + $acceptedEvents + ' of the taps'' 14 events, so the double tap check proves nothing') }
        Start-Sleep -Seconds 4
    }
    $tapRun = Complete-RedirectedProgram -Experiment $experiment -RunningProgram $tapProbe -TimeLimitSeconds 15 -StepName 'summon after a double tap' -SendStop
    $failures += Test-SummonRun -Label 'summon-double-tap' -ProbeRun $tapRun -ReadyRecord $tapReady
    $tapSummary = Get-KindRecord -ProbeRun $tapRun -RecordKind 'summonSummary' -FieldName $null -FieldValue $null
    if ($null -ne $tapSummary -and ($tapSummary['doubleTaps'] -ne 1 -or $tapSummary['injectedDoubleTaps'] -ne 1)) {
        $failures += ('the hook saw ' + $tapSummary['doubleTaps'] + ' double taps (' + $tapSummary['injectedDoubleTaps'] + ' injected), not exactly the one sent')
    }
}
finally {
    # Each probe still running is told to stop, and stopped at the limit,
    # so none outlives the test and the build folder can be deleted; an
    # error here is printed rather than replacing the one that ended the
    # test.
    foreach ($startedProbe in $script:startedProbes) {
        if ($null -eq $startedProbe -or -not $startedProbe.Started -or $startedProbe.Process.HasExited) { continue }
        try { Complete-RedirectedProgram -Experiment $experiment -RunningProgram $startedProbe -TimeLimitSeconds 5 -StepName 'final stop of a probe' -SendStop | Out-Null }
        catch { Write-Host ('  final stop of a probe: ' + $_.Exception.Message) }
    }
    foreach ($openHelperWindow in $script:openHelperWindows) { Close-HelperWindow -HelperWindow $openHelperWindow | Out-Null }
    Remove-ExperimentProbe -ExperimentSession $experimentSession
    Remove-Item -LiteralPath $scratchFolderPath -Recurse -Force -ErrorAction SilentlyContinue
}
foreach ($problem in @($experiment.Problems)) { Write-Host ('problem: ' + $problem.step) }
if ($failures.Count -gt 0) {
    foreach ($failure in $failures) { Write-Host ('FAILED: ' + $failure) }
    exit 1
}
Write-Host 'every mode the reruns added ran as expected'
exit 0
