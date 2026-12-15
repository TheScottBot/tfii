<#
The rerun of experiment 10 of the tfii plan (docs/SPECIFICATION.md, section
17): focus through the path tfii will use (WF17, WF18, section 9).

The question: can a windowless background process bring a chosen window
to the front when the consumer the author is using, which holds the
foreground, grants it the right just before asking it to focus? That is
the path tfii means to use. Here a small window of the kit's own
PowerShell process, titled "tfii experiment consumer", plays the consumer,
and the probe plays the provider:

  - for each chosen window (an ordinary one, a minimised one, one on another
    virtual desktop and, if the author has one, an elevated application's),
    and for each grant, the kit starts the windowless provider probe, which
    waits, and opens the consumer window; the author clicks into another
    application, then clicks the consumer window's button, so the kit's
    own process holds the foreground and has the last input
  - in that click the consumer calls AllowSetForegroundWindow with the
    provider's process id, or with ASFW_ANY (any process), or, as the
    control, grants nothing, and writes go to the provider; it stays open
    until the provider has checked, then closes
  - the provider restores the window if it is minimised, calls
    SetForegroundWindow, and checks every 50 ms for up to half a second
    whether the window is in front (GetForegroundWindow) and not minimised
    (IsIconic); it records what each call returned
  - the author then types a few letters without clicking, and says where
    they appeared; the kit also records whether they reached its console

It records which program held the foreground when the consumer granted,
whether that was the consumer window itself, and what the grant returned.
The console is used only for instructions and questions: its window and
keyboard belong to the console host (or Windows Terminal), not to
PowerShell, so it could not show what a consumer's grant does. No input is
injected and no thread input is attached. The consumer's calls are
compiled in memory with Add-Type, which PowerShell logs as suspicious
content (event 4104).

What it changes: which window is in front, a minimised window may be
restored, and the letters the author types land wherever the keyboard is.
It writes only its own results file and the probe, which the kit deletes at
the end. Titles are never recorded.

Run it with .\Invoke-WindowsExperiments.ps1 -Rerun, or alone with
.\Invoke-Rerun10ConsumerFocus.ps1.
#>
param([hashtable]$ExperimentSession)

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version 2.0
# Experiment 10's cases and its state findings.
. (Join-Path $PSScriptRoot 'Invoke-Experiment10BackgroundFocus.ps1') -ExperimentSession $ExperimentSession

$providerSettleMilliseconds = 500
$providerFinishSeconds = 15
$providerReadySeconds = 20
$consumerWindowTitle = 'tfii experiment consumer'
$foregroundGrants = @(
    @{ Name = 'provider'; Description = 'AllowSetForegroundWindow with the provider''s process id' },
    @{ Name = 'any'; Description = 'AllowSetForegroundWindow with ASFW_ANY, any process' },
    @{ Name = 'none'; Description = 'no grant, the control' }
)

function Initialize-ForegroundConsumer {
    <# Loads Windows Forms for the consumer window and compiles, in memory,
       the consumer's grant and what is in front. Once per PowerShell
       session. #>
    Add-Type -AssemblyName System.Windows.Forms, System.Drawing
    if ($null -ne ('TfiiForegroundConsumer' -as [type])) { return }
    Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;

public static class TfiiForegroundConsumer
{
    public const uint AnyProcess = 0xFFFFFFFF;

    [DllImport("user32.dll", SetLastError = true)]
    [return: MarshalAs(UnmanagedType.Bool)]
    private static extern bool AllowSetForegroundWindow(uint processId);

    [DllImport("user32.dll")]
    public static extern IntPtr GetForegroundWindow();

    [DllImport("user32.dll")]
    private static extern uint GetWindowThreadProcessId(IntPtr windowHandle, out uint processId);

    // The error is read here, at once, as PowerShell's own calls between
    // two statements could replace it.
    public static int Grant(uint processId, out bool granted)
    {
        granted = AllowSetForegroundWindow(processId);
        return granted ? 0 : Marshal.GetLastWin32Error();
    }

    public static uint ForegroundProcessId()
    {
        uint processId;
        GetWindowThreadProcessId(GetForegroundWindow(), out processId);
        return processId;
    }
}
'@
}

function Invoke-ConsumerGrant {
    <# The consumer's grant, with what was in front when it was made. #>
    param([hashtable]$Experiment, [hashtable]$ForegroundGrant, [int]$ProviderProcessId, [IntPtr]$ConsumerWindowHandle)
    $foregroundProcessId = [TfiiForegroundConsumer]::ForegroundProcessId()
    $foregroundProgramName = $null
    $foregroundProcess = Get-Process -Id $foregroundProcessId -ErrorAction SilentlyContinue
    if ($null -ne $foregroundProcess) { $foregroundProgramName = $foregroundProcess.ProcessName + '.exe' }
    $grantFacts = [ordered]@{
        grant = $ForegroundGrant.Name
        consumerWindowInFront = $ConsumerWindowHandle -eq [TfiiForegroundConsumer]::GetForegroundWindow()
        foregroundProcessIsTheKit = $foregroundProcessId -eq $PID
        foregroundProgram = ConvertTo-RecordedProgramName -ExperimentSession $Experiment.Session -ProgramName $foregroundProgramName
        grantCalled = $false
    }
    if ($ForegroundGrant.Name -eq 'none') { return $grantFacts }
    $grantedProcessId = [uint32]$ProviderProcessId
    if ($ForegroundGrant.Name -eq 'any') { $grantedProcessId = [TfiiForegroundConsumer]::AnyProcess }
    $granted = $false
    $grantFacts.grantError = [TfiiForegroundConsumer]::Grant($grantedProcessId, [ref]$granted)
    $grantFacts.grantCalled = $true
    $grantFacts.grantedToAnyProcess = $grantedProcessId -eq [TfiiForegroundConsumer]::AnyProcess
    $grantFacts.grantedToTheProvider = $grantedProcessId -eq [uint32]$ProviderProcessId
    $grantFacts.grantReturned = $granted
    return $grantFacts
}

function Show-ConsumerWindow {
    <# The consumer: a small window of the kit's own PowerShell process with
       one button. Its click, or Enter while it is in front, grants and then
       runs the signal script with the window still open, so the consumer
       holds the foreground while the provider tries, as tfii's panel
       would. The window closes after the signal script, or unpressed at
       the time limit. PressAfterMilliseconds is for the tests alone: it
       presses the button itself, since no one is at a runner's keyboard.
       Returns whether it was pressed and the grant's facts. #>
    param(
        [hashtable]$Experiment,
        [hashtable]$ForegroundGrant,
        [int]$ProviderProcessId,
        [scriptblock]$SignalScript,
        [int]$TimeLimitSeconds,
        [int]$PressAfterMilliseconds = 0
    )
    $consumerFacts = [ordered]@{ pressed = $false }
    $consumerForm = New-Object System.Windows.Forms.Form
    $consumerForm.Text = $consumerWindowTitle
    $consumerForm.Width = 420
    $consumerForm.Height = 160
    $consumerForm.StartPosition = [System.Windows.Forms.FormStartPosition]::CenterScreen
    $grantButton = New-Object System.Windows.Forms.Button
    $grantButton.Text = 'Grant and focus'
    $grantButton.Dock = [System.Windows.Forms.DockStyle]::Fill
    $consumerForm.Controls.Add($grantButton)
    $consumerForm.AcceptButton = $grantButton
    $limitTimer = New-Object System.Windows.Forms.Timer
    $limitTimer.Interval = [math]::Max(1, $TimeLimitSeconds) * 1000
    $pressTimer = New-Object System.Windows.Forms.Timer
    $pressTimer.Interval = [math]::Max(1, $PressAfterMilliseconds)
    # The handlers run on this thread while the window is shown, so they
    # see this function's variables; an error in one is recorded, and the
    # window closes, rather than leaving the window open.
    $grantButton.Add_Click({
            if ($consumerFacts.pressed) { return }
            $consumerFacts.pressed = $true
            try {
                $consumerFacts.grant = Invoke-ConsumerGrant -Experiment $Experiment -ForegroundGrant $ForegroundGrant -ProviderProcessId $ProviderProcessId -ConsumerWindowHandle $consumerForm.Handle
                $consumerFacts.signalled = & $SignalScript
            }
            catch {
                $caughtError = $_
                Add-ExperimentProblem -Experiment $Experiment -StepName 'the consumer window''s grant' -CaughtError $caughtError
            }
            finally { $consumerForm.Close() }
        })
    $limitTimer.Add_Tick({ $limitTimer.Stop(); $consumerForm.Close() })
    $pressTimer.Add_Tick({ $pressTimer.Stop(); $grantButton.PerformClick() })
    $consumerForm.Add_Shown({
            $limitTimer.Start()
            if ($PressAfterMilliseconds -gt 0) { $pressTimer.Start() }
            $consumerForm.Activate()
        })
    try { $consumerForm.ShowDialog() | Out-Null }
    finally {
        $limitTimer.Dispose()
        $pressTimer.Dispose()
        $consumerForm.Dispose()
    }
    return $consumerFacts
}

function Start-FocusProvider {
    <# Starts the windowless provider aimed at one window and waits for its
       ready record, which names its process. #>
    param([hashtable]$Experiment, [long]$WindowHandle, [int]$SignalWaitSeconds)
    $providerProbe = Start-ProbeProcess -Experiment $Experiment -ProbeArguments @('provider-focus', ('window=' + $WindowHandle), ('wait=' + $SignalWaitSeconds), ('settle=' + $providerSettleMilliseconds))
    if (-not $providerProbe.Started) { return @{ Probe = $providerProbe; Ready = $null } }
    return @{ Probe = $providerProbe; Ready = (Wait-ProbeRecord -RunningProgram $providerProbe -RecordKind 'ready' -TimeLimitSeconds $providerReadySeconds) }
}

function Send-FocusSignal {
    <# Opens the consumer window, which grants and tells the provider to go
       when pressed, then collects what the provider found. #>
    param([hashtable]$Experiment, [hashtable]$Provider, [hashtable]$ForegroundGrant, [int]$TimeLimitSeconds, [int]$PressAfterMilliseconds = 0)
    $signalFacts = [ordered]@{}
    $signalScript = {
        # Written as ASCII bytes on the raw stream, past the writer, whose
        # first write would start with the byte order mark of the kit's
        # console code page; what was written, and when, is recorded.
        $goFacts = [ordered]@{ written = $false; flushed = $false }
        $goBytes = [System.Text.Encoding]::ASCII.GetBytes("go`r`n")
        $goFacts.bytesHex = ($goBytes | ForEach-Object { $_.ToString('X2') }) -join ' '
        $providerInput = $Provider.Probe.Process.StandardInput.BaseStream
        $providerInput.Write($goBytes, 0, $goBytes.Length)
        $goFacts.written = $true
        $providerInput.Flush()
        $goFacts.flushed = $true
        $goFacts.sentAt = Get-UnixMilliseconds
        $goFacts.settleRecordSeen = $null -ne (Wait-ProbeRecord -RunningProgram $Provider.Probe -RecordKind 'settle' -TimeLimitSeconds $providerFinishSeconds)
        $goFacts
    }
    $consumerFacts = Show-ConsumerWindow -Experiment $Experiment -ForegroundGrant $ForegroundGrant -ProviderProcessId ([int]$Provider.Ready.processId) `
        -SignalScript $signalScript -TimeLimitSeconds $TimeLimitSeconds -PressAfterMilliseconds $PressAfterMilliseconds
    $signalFacts.consumerPressed = $consumerFacts.pressed
    if ($consumerFacts.Contains('grant')) { $signalFacts.consumer = $consumerFacts.grant }
    $goFacts = $null
    if ($consumerFacts.Contains('signalled')) { $goFacts = $consumerFacts.signalled }
    # Unpressed, the provider is still waiting for go, so it is told to stop.
    $inputClosedAt = Get-UnixMilliseconds
    $providerRun = Complete-RedirectedProgram -Experiment $Experiment -RunningProgram $Provider.Probe -TimeLimitSeconds $providerFinishSeconds -StepName 'focus provider' -SendStop:(-not $consumerFacts.pressed)
    $signalFacts.providerOutcome = $providerRun.Outcome
    # What the kit wrote and what the provider read, with times relative to
    # go, so a signal that does not arrive shows where it was lost.
    $signalFacts.goSignal = [ordered]@{ sent = $null -ne $goFacts; inputClosedAfterGo = $false }
    if ($null -ne $goFacts) {
        foreach ($goFactName in @('bytesHex', 'written', 'flushed', 'settleRecordSeen')) { $signalFacts.goSignal[$goFactName] = $goFacts[$goFactName] }
        $signalFacts.goSignal.inputClosedAfterGo = $inputClosedAt -ge $goFacts.sentAt
        $signalFacts.goSignal.inputClosedMillisecondsAfterGo = $inputClosedAt - $goFacts.sentAt
    }
    $signalReads = Select-ProbeRecords -ProbeRecords $providerRun.Records -RecordKind 'signalRead'
    if ($signalReads.Count -gt 0) {
        $signalFacts.signalRead = Copy-ProbeRecord -ProbeRecord $signalReads[0]
        $signalFacts.signalRead.Remove('unixMilliseconds')
        if ($null -ne $goFacts) { $signalFacts.signalRead.millisecondsAfterGo = $signalReads[0].unixMilliseconds - $goFacts.sentAt }
    }
    foreach ($recordKind in @('attempt', 'settle', 'notSignalled')) {
        $kindRecords = Select-ProbeRecords -ProbeRecords $providerRun.Records -RecordKind $recordKind
        if ($kindRecords.Count -gt 0) {
            $signalFacts[$recordKind] = Copy-ProbeRecord -ProbeRecord $kindRecords[0]
            $signalFacts[$recordKind].Remove('unixMilliseconds')
        }
    }
    foreach ($stateRecord in (Select-ProbeRecords -ProbeRecords $providerRun.Records -RecordKind 'state')) {
        $signalFacts[[string]$stateRecord.momentText] = ConvertTo-StateFinding -Experiment $Experiment -StateRecord $stateRecord
    }
    if ($signalFacts.Contains('after') -and $null -ne $signalFacts['after']) {
        $afterState = $signalFacts['after']
        $signalFacts.inFrontAndNotMinimised = ([bool]$afterState.targetIsForeground -or [bool]$afterState.foregroundOwnedByTarget) -and -not [bool]$afterState.targetMinimised
    }
    return $signalFacts
}

function Invoke-GrantedFocusAttempt {
    <# One attempt: the author prepares the window, the provider starts and
       waits, the author clicks away and then the consumer window's button,
       the consumer grants and signals, and the author types to show where
       the keyboard went. #>
    param([hashtable]$Experiment, [hashtable]$FocusCase, [hashtable]$ForegroundGrant, [long]$WindowHandle)
    $attemptName = $FocusCase.Name + ', grant ' + $ForegroundGrant.Name
    $attemptFindings = [ordered]@{ case = $FocusCase.Name; grant = $ForegroundGrant.Name; grantDescription = $ForegroundGrant.Description }
    Wait-ForAuthor -Experiment $Experiment -StepIdentifier ('prepared: ' + $attemptName) -InstructionText ('Attempt: ' + $FocusCase.Description + ', ' + $ForegroundGrant.Description + ".`n" + $FocusCase.Preparation) | Out-Null
    $provider = Start-FocusProvider -Experiment $Experiment -WindowHandle $WindowHandle -SignalWaitSeconds ($script:SetupWaitLimitSeconds + 60)
    if ($null -eq $provider.Ready) {
        $attemptFindings.providerReady = $false
        if ($provider.Probe.Started) { $attemptFindings.providerOutcome = (Complete-RedirectedProgram -Experiment $Experiment -RunningProgram $provider.Probe -TimeLimitSeconds 5 -StepName 'focus provider' -SendStop).Outcome }
        else { $attemptFindings.providerStartProblem = $provider.Probe.StartProblem }
        return $attemptFindings
    }
    $attemptFindings.providerReady = $true
    $signalled = $false
    try {
        Write-Host ''
        Write-Host ('A small window titled "' + $consumerWindowTitle + '" opens now. Click into another application (not the chosen window), then click the small window''s button.') -ForegroundColor Cyan
        Write-Host 'On that click, the small window grants the right and the probe tries to bring the chosen window to the front; the small window then closes.'
        $attemptFindings.signal = Send-FocusSignal -Experiment $Experiment -Provider $provider -ForegroundGrant $ForegroundGrant -TimeLimitSeconds $script:SetupWaitLimitSeconds
        $signalled = $true
    }
    finally {
        if (-not $signalled) { Complete-RedirectedProgram -Experiment $Experiment -RunningProgram $provider.Probe -TimeLimitSeconds 5 -StepName 'focus provider' -SendStop | Out-Null }
    }
    Write-Host ''
    Write-Host 'Now, without clicking anything, type three letters (for example abc), but not Enter. Then click this window''s title bar and press Enter.' -ForegroundColor Cyan
    Write-Host 'If the letters land in a document or a terminal, delete them afterwards.'
    $typedLine = Read-TimedLine -Experiment $Experiment -PromptText 'Press Enter when done.' -TimeLimitSeconds $script:SetupWaitLimitSeconds
    # Only whether letters arrived here is kept, never what they were.
    $attemptFindings.lettersReachedTheKitWindow = $typedLine.Text.Length -gt 0
    $attemptFindings.seenByAuthor = Read-AuthorAnswer -Experiment $Experiment -QuestionIdentifier ('seen: ' + $attemptName) `
        -QuestionText ('Where did the letters appear (the chosen window, this window, another application, nowhere)? ' +
            'And what did you see (the window came to the front, its taskbar button flashed, Windows switched desktop, nothing)?')
    return $attemptFindings
}

function Select-FocusTargets {
    <# The author's window for each case, from a list on this screen only. #>
    param([hashtable]$Experiment, [object[]]$WindowRecords)
    $candidates = @()
    foreach ($windowRecord in $WindowRecords) {
        $candidateReasons = Get-PublishingRuleReasons -WindowRecord $windowRecord
        if ($candidateReasons.Count -eq 0 -and $candidates.Count -lt $candidateLimit) { $candidates += , $windowRecord }
    }
    Write-Host ''
    Write-Host 'Windows you can choose from (shown here only, never recorded):'
    for ($candidateIndex = 0; $candidateIndex -lt $candidates.Count; $candidateIndex++) {
        Write-Host ('  ' + ($candidateIndex + 1) + '. ' + (Get-WindowScreenLabel -WindowRecord $candidates[$candidateIndex] -TitleLength $screenTitleLength))
    }
    $chosenWindows = [ordered]@{}
    foreach ($focusCase in $focusCases) {
        $answerText = Read-AuthorAnswer -Experiment $Experiment -QuestionIdentifier ('window for ' + $focusCase.Name) `
            -QuestionText ('Which number is ' + $focusCase.Description + '? Press Enter if there is none.')
        $chosenNumber = 0
        if ([int]::TryParse($answerText.Trim(), [ref]$chosenNumber) -and $chosenNumber -ge 1 -and $chosenNumber -le $candidates.Count) {
            $chosenWindows[$focusCase.Name] = $candidates[$chosenNumber - 1]
        }
    }
    return $chosenWindows
}

function Invoke-ConsumerFocusRerun {
    param([hashtable]$Experiment)
    $results = [ordered]@{ providerSettleMilliseconds = $providerSettleMilliseconds }
    $consumerReady = Invoke-RecordedStep -Experiment $Experiment -StepName 'compile the consumer''s grant with Add-Type' -StepScript { Initialize-ForegroundConsumer; $true }
    if ($consumerReady -isnot [bool]) {
        $results.skippedReason = 'The consumer''s grant could not be compiled; see recordedProblems.'
        return $results
    }
    Wait-ForAuthor -Experiment $Experiment -StepIdentifier 'window setup' -InstructionText (
        'Before the attempts, set up these windows, choosing ones where typing three letters does no harm (Notepad with a new document is ideal):' + "`n" +
        '  - an ordinary window, open and not minimised' + "`n" +
        '  - another application''s window, minimised' + "`n" +
        '  - if you use virtual desktops, a window on another desktop (Win+Tab, New desktop, drag a window onto it), then come back to this desktop' + "`n" +
        '  - if you have an application running as administrator, open it; if you have none, that is recorded as not available') | Out-Null
    $windowSurvey = Invoke-WindowSurvey -Experiment $Experiment
    $results.surveyOutcome = $windowSurvey.Outcome
    if ($null -eq $windowSurvey.Survey) {
        $results.skippedReason = 'The probe gave no survey; see surveyOutcome and recordedProblems.'
        return $results
    }
    $chosenWindows = Select-FocusTargets -Experiment $Experiment -WindowRecords @($windowSurvey.Windows)
    $caseFindings = @()
    $attempts = @()
    foreach ($focusCase in $focusCases) {
        if (-not $chosenWindows.Contains($focusCase.Name)) {
            $caseFindings += , [ordered]@{ case = $focusCase.Name; available = $false; reason = 'no window chosen' }
            continue
        }
        $chosenWindow = $chosenWindows[$focusCase.Name]
        $caseFindings += , [ordered]@{
            case = $focusCase.Name
            available = $true
            program = ConvertTo-RecordedProgramName -ExperimentSession $Experiment.Session -ProgramName $chosenWindow.programText
            integrityLevel = $chosenWindow.integrityText
            tokenReadError = $chosenWindow.tokenReadError
            minimisedWhenChosen = $chosenWindow.minimised
            onOtherVirtualDesktopWhenChosen = Test-OnOtherVirtualDesktop -WindowRecord $chosenWindow
        }
        foreach ($foregroundGrant in $foregroundGrants) {
            $attempts += , (Invoke-RecordedStep -Experiment $Experiment -StepName ('focus ' + $focusCase.Name + ', grant ' + $foregroundGrant.Name) -StepScript {
                    Invoke-GrantedFocusAttempt -Experiment $Experiment -FocusCase $focusCase -ForegroundGrant $foregroundGrant -WindowHandle $chosenWindow.windowHandle
                })
        }
    }
    $results.cases = $caseFindings
    $results.attempts = $attempts
    return $results
}

# Dot sourced (by a test, which uses the consumer window), the script only
# defines its functions; run, it runs the rerun.
if ($MyInvocation.InvocationName -ne '.') {
    Invoke-ProbeExperiment -ExperimentSession $ExperimentSession -ExperimentNumber '10 (rerun)' -ScriptName 'Invoke-Rerun10ConsumerFocus.ps1' `
        -ResultFileName 'rerun-10-consumer-focus.json' `
        -IntroductionLines @(
            'focus granted by the window in front, the path tfii will use',
            'A small window of this kit grants a small windowless program the right to take the foreground, and the program then tries to bring a chosen window to the front.',
            'It changes only which window is in front, and you type a few letters after each attempt. It takes about 15 minutes, with up to twelve attempts.') `
        -ExperimentBody { param([hashtable]$Experiment) Invoke-ConsumerFocusRerun -Experiment $Experiment }
}
