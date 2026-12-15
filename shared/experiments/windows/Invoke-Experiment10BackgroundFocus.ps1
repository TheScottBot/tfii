<#
Experiment 10 of the tfii plan (docs/SPECIFICATION.md, section 17): focusing
a window from a background process with no window of its own (WF17, WF18).

What it does: the author picks, from a list shown on this screen only, an
ordinary window, a minimised window, a window on another virtual desktop
and, if there is one, an elevated application's window. For each, and for
each of two methods, the kit starts its windowless probe, waits while the
author makes another application active, and the probe then calls:
  - SetForegroundWindow alone, or
  - ShowWindow with SW_RESTORE (only when the window is minimised), then
    SetForegroundWindow
It records what each call returned, the error code, and what was actually
in front 500 milliseconds later: the window, another program, or nothing.
No input is injected (no Alt key trick, no keybd_event or SendInput) and no
thread input is attached (no AttachThreadInput): a refusal is recorded as it
comes. The author says what they saw (the window came to the front, its
taskbar button flashed, the desktop switched, nothing).

What it changes: which window is in front, and a minimised window may be
restored. It writes only its own results file and the probe, which the kit
deletes at the end. Titles are never recorded.

Run it alone with .\Invoke-Experiment10BackgroundFocus.ps1, or through
.\Invoke-WindowsExperiments.ps1.
#>
param([hashtable]$ExperimentSession)

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version 2.0
. (Join-Path $PSScriptRoot 'ExperimentKitCommon.ps1')

$switchAwaySeconds = 8
$settleMilliseconds = 500
$attemptTimeLimitSeconds = 40
$screenTitleLength = 70
$candidateLimit = 60

$focusCases = @(
    @{ Name = 'ordinary'; Description = 'an ordinary window that is not minimised'; Preparation = 'Leave the chosen window open and not minimised, behind other windows.' },
    @{ Name = 'minimised'; Description = 'a minimised window'; Preparation = 'Make sure the chosen window is minimised (minimise it again if an earlier attempt restored it).' },
    @{ Name = 'other virtual desktop'; Description = 'a window on another virtual desktop'; Preparation = 'Make sure the chosen window is on another desktop and that you are back on this one (Win+Ctrl+Left or Right).' },
    @{ Name = 'elevated'; Description = 'a window of an application running as administrator'; Preparation = 'Leave the elevated window open and not minimised, behind other windows.' }
)
$focusMethods = @(
    @{ Name = 'alone'; Description = 'SetForegroundWindow alone' },
    @{ Name = 'restore'; Description = 'ShowWindow restore when minimised, then SetForegroundWindow' }
)

function ConvertTo-StateFinding {
    <# The probe's view of the target and of what is in front, with the
       foreground program through the session's naming. #>
    param([hashtable]$Experiment, [System.Collections.IDictionary]$StateRecord)
    if ($null -eq $StateRecord) { return $null }
    $stateFinding = Copy-ProbeRecord -ProbeRecord $StateRecord
    $stateFinding.Remove('unixMilliseconds')
    $stateFinding.foregroundProgram = ConvertTo-RecordedProgramName -ExperimentSession $Experiment.Session -ProgramName $StateRecord.foregroundProgramText
    $stateFinding.foregroundIntegrityLevel = $StateRecord.foregroundIntegrityText
    return $stateFinding
}

function Invoke-FocusAttempt {
    <# One attempt: the author prepares, the probe waits while the author
       switches away, tries once, and the author says what they saw. #>
    param([hashtable]$Experiment, [hashtable]$FocusCase, [hashtable]$FocusMethod, [long]$WindowHandle, [int]$DelaySeconds, [string]$Preparation)
    $attemptFindings = [ordered]@{ case = $FocusCase.Name; method = $FocusMethod.Name; methodDescription = $FocusMethod.Description; switchAwaySeconds = $DelaySeconds }
    $instructionText = $Preparation + "`n"
    if ($DelaySeconds -gt 0) {
        $instructionText += ('When you press Enter, you have ' + $DelaySeconds + ' seconds to click into another application (not the chosen window and not this one). ' +
            'Then leave the keyboard and mouse alone until this window says the attempt is done.')
    }
    else {
        $instructionText += 'When you press Enter, leave this window in front and the keyboard and mouse alone until it says the attempt is done.'
    }
    Wait-ForAuthor -Experiment $Experiment -StepIdentifier ('ready: ' + $FocusCase.Name + ', ' + $FocusMethod.Name + ', switch away ' + $DelaySeconds) -InstructionText $instructionText | Out-Null
    $focusRun = Invoke-ProbeOnce -Experiment $Experiment -ProbeArguments @('focus', ('window=' + $WindowHandle), ('method=' + $FocusMethod.Name), ('delay=' + ($DelaySeconds * 1000)), ('settle=' + $settleMilliseconds)) -TimeLimitSeconds $attemptTimeLimitSeconds
    Write-Host '  The attempt is done. Come back to this window (click its title bar).' -ForegroundColor Green
    $attemptFindings.probeOutcome = $focusRun.Outcome
    $attemptRecords = Select-ProbeRecords -ProbeRecords $focusRun.Records -RecordKind 'attempt'
    if ($attemptRecords.Count -gt 0) {
        $attemptFindings.attempt = Copy-ProbeRecord -ProbeRecord $attemptRecords[0]
        $attemptFindings.attempt.Remove('unixMilliseconds')
    }
    foreach ($stateRecord in (Select-ProbeRecords -ProbeRecords $focusRun.Records -RecordKind 'state')) {
        $attemptFindings[[string]$stateRecord.momentText] = ConvertTo-StateFinding -Experiment $Experiment -StateRecord $stateRecord
    }
    if ($attemptFindings.Contains('after') -and $null -ne $attemptFindings['after']) {
        $attemptFindings.focused = [bool]$attemptFindings['after'].targetIsForeground
    }
    $attemptFindings.seenByAuthor = Read-AuthorAnswer -Experiment $Experiment -QuestionIdentifier ('seen: ' + $FocusCase.Name + ', ' + $FocusMethod.Name + ', switch away ' + $DelaySeconds) `
        -QuestionText 'What did you see? For example: the window came to the front; its taskbar button flashed; Windows switched desktop; nothing.'
    return $attemptFindings
}

function Invoke-BackgroundFocusExperiment {
    param([hashtable]$Experiment)
    $results = [ordered]@{ switchAwaySeconds = $switchAwaySeconds; settleMilliseconds = $settleMilliseconds }
    Wait-ForAuthor -Experiment $Experiment -StepIdentifier 'window setup' -InstructionText (
        'Before the attempts, set up these windows:' + "`n" +
        '  - an ordinary window, for example Notepad, open and not minimised' + "`n" +
        '  - another application''s window, minimised' + "`n" +
        '  - if you use virtual desktops, a window on another desktop (Win+Tab, New desktop, drag a window onto it), then come back to this desktop' + "`n" +
        '  - if you have an application running as administrator, open it; if you have none, that is recorded as not available') | Out-Null
    $windowSurvey = Invoke-WindowSurvey -Experiment $Experiment
    $results.surveyOutcome = $windowSurvey.Outcome
    if ($null -eq $windowSurvey.Survey) {
        $results.skippedReason = 'The probe gave no survey; see surveyOutcome and recordedProblems.'
        return $results
    }
    $candidates = @()
    foreach ($windowRecord in @($windowSurvey.Windows)) {
        # Assigned first: the function returns its list as one object, which
        # @() around the call would wrap once more.
        $candidateReasons = Get-PublishingRuleReasons -WindowRecord $windowRecord
        if ($candidateReasons.Count -eq 0 -and $candidates.Count -lt $candidateLimit) { $candidates += , $windowRecord }
    }
    Write-Host ''
    Write-Host 'Windows you can choose from (shown here only, never recorded):'
    for ($candidateIndex = 0; $candidateIndex -lt $candidates.Count; $candidateIndex++) {
        Write-Host ('  ' + ($candidateIndex + 1) + '. ' + (Get-WindowScreenLabel -WindowRecord $candidates[$candidateIndex] -TitleLength $screenTitleLength))
    }
    $chosenWindows = @{}
    $caseFindings = @()
    foreach ($focusCase in $focusCases) {
        $answerText = Read-AuthorAnswer -Experiment $Experiment -QuestionIdentifier ('window for ' + $focusCase.Name) `
            -QuestionText ('Which number is ' + $focusCase.Description + '? Press Enter if there is none.')
        $chosenNumber = 0
        if ([int]::TryParse($answerText.Trim(), [ref]$chosenNumber) -and $chosenNumber -ge 1 -and $chosenNumber -le $candidates.Count) {
            $chosenWindows[$focusCase.Name] = $candidates[$chosenNumber - 1]
        }
        else {
            $caseFindings += , [ordered]@{ case = $focusCase.Name; available = $false; reason = 'no window chosen' }
        }
    }

    $attempts = @()
    # A control first: the probe tries at once, while this PowerShell window,
    # whose script started it, is still in front.
    if ($chosenWindows.ContainsKey('ordinary')) {
        $attempts += , (Invoke-RecordedStep -Experiment $Experiment -StepName 'focus control attempt' -StepScript {
                Invoke-FocusAttempt -Experiment $Experiment -FocusCase $focusCases[0] -FocusMethod $focusMethods[0] -WindowHandle $chosenWindows['ordinary'].windowHandle `
                    -DelaySeconds 0 -Preparation 'Control attempt: the probe tries at once, while this window is in front.'
            })
    }
    foreach ($focusCase in $focusCases) {
        if (-not $chosenWindows.ContainsKey($focusCase.Name)) { continue }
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
        foreach ($focusMethod in $focusMethods) {
            $attempts += , (Invoke-RecordedStep -Experiment $Experiment -StepName ('focus ' + $focusCase.Name + ' with ' + $focusMethod.Name) -StepScript {
                    Invoke-FocusAttempt -Experiment $Experiment -FocusCase $focusCase -FocusMethod $focusMethod -WindowHandle $chosenWindow.windowHandle `
                        -DelaySeconds $switchAwaySeconds -Preparation $focusCase.Preparation
                })
        }
    }
    $results.cases = $caseFindings
    $results.attempts = $attempts
    return $results
}

# Dot sourced (by its rerun, which reuses its functions), the script only
# defines its functions; run, it runs the experiment.
if ($MyInvocation.InvocationName -ne '.') {
    Invoke-ProbeExperiment -ExperimentSession $ExperimentSession -ExperimentNumber '10' -ScriptName 'Invoke-Experiment10BackgroundFocus.ps1' `
        -ResultFileName 'experiment-10-background-focus.json' `
        -IntroductionLines @(
            'focusing a window from a windowless background process',
            'A small windowless program tries to bring chosen windows to the front, with public functions only, and records what Windows allows.',
            'It changes only which window is in front. It takes about 10 minutes, with up to nine attempts.') `
        -ExperimentBody { param([hashtable]$Experiment) Invoke-BackgroundFocusExperiment -Experiment $Experiment }
}
