<#
Experiment 12 of the tfii plan (docs/SPECIFICATION.md, section 17): the
summon trigger on Windows (WD18, WF19, WF20).

What it does, through the kit's probe, with no elevation:
  - installs a low level keyboard hook (WH_KEYBOARD_LL) that keeps only the
    eight modifier keys: left and right Control, Shift and Alt, and left and
    right Windows. Its callback reads the key code and passes every other
    key on at once, without storing, counting or timing it. For each
    modifier event it keeps the key, down or up, the scan code, the injected
    and extended flags and the time. The Left Control that Windows adds to
    each Right Alt press on AltGr layouts is skipped and only counted.
  - asks the author to double tap each modifier over an application of
    their choice, and optionally over an elevated application, on the lock
    screen, and at a comfortable pace; after each, asks which application was
    in front and whether anything acted on the double tap (the Windows clash
    table). Only the modifier presses inside each of those rounds are
    analysed, and only the round's own modifier's presses are recorded, with
    a count of the others; for the lock screen round, only whether a Left
    Control event arrived and whether the double tap was seen.
  - registers a list of key chords with RegisterHotKey, including ones
    Windows or the shell already holds (Win+E, Win+L, Ctrl+Alt+Delete), and
    records what registration reports; then, while the author presses the
    registered ones, which arrive; every chord is unregistered at the end.
    Last, one probe holds Ctrl+Alt+Space while a second tries to register
    it, to see what registration reports for a chord another program holds.

What it changes: nothing. The hook and the chords last only while the probe
runs. It writes only its own results file and the probe, which the kit
deletes at the end. Please tell IT before running it: a program compiled on
this machine that installs a keyboard hook is what endpoint security looks
for.

Run it alone with .\Invoke-Experiment12KeyboardTriggers.ps1, or through
.\Invoke-WindowsExperiments.ps1.
#>
param([hashtable]$ExperimentSession)

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version 2.0
. (Join-Path $PSScriptRoot 'ExperimentKitCommon.ps1')

$hookTimeLimitSeconds = 3600
$hotKeyPressSeconds = 120
$extraRoundLimit = 12
$doubleTapHoldLimitMilliseconds = 400
$doubleTapIntervalLimits = @(300, 400, 500, 700)

$modifierKeys = @(
    @{ Name = 'Left Control'; VirtualKey = 0xA2 },
    @{ Name = 'Right Control'; VirtualKey = 0xA3 },
    @{ Name = 'Left Shift'; VirtualKey = 0xA0 },
    @{ Name = 'Right Shift'; VirtualKey = 0xA1 },
    @{ Name = 'Left Alt'; VirtualKey = 0xA4 },
    @{ Name = 'Right Alt (AltGr on some layouts)'; VirtualKey = 0xA5 },
    @{ Name = 'Left Windows'; VirtualKey = 0x5B },
    @{ Name = 'Right Windows'; VirtualKey = 0x5C }
)

# RegisterHotKey modifiers: Alt 1, Control 2, Shift 4, Windows 8.
$candidateChords = @(
    @{ Identifier = 1; Name = 'Ctrl+Alt+Space'; Modifiers = 3; VirtualKey = 0x20 },
    @{ Identifier = 2; Name = 'Ctrl+Shift+Space'; Modifiers = 6; VirtualKey = 0x20 },
    @{ Identifier = 3; Name = 'Alt+Space (the window menu)'; Modifiers = 1; VirtualKey = 0x20 },
    @{ Identifier = 4; Name = 'Ctrl+Space'; Modifiers = 2; VirtualKey = 0x20 },
    @{ Identifier = 5; Name = 'Win+Space (input language)'; Modifiers = 8; VirtualKey = 0x20 },
    @{ Identifier = 6; Name = 'Win+Alt+Space'; Modifiers = 9; VirtualKey = 0x20 },
    @{ Identifier = 7; Name = 'Win+Shift+Space'; Modifiers = 12; VirtualKey = 0x20 },
    @{ Identifier = 8; Name = 'Ctrl+Alt+T'; Modifiers = 3; VirtualKey = 0x54 },
    @{ Identifier = 9; Name = 'Win+E (File Explorer)'; Modifiers = 8; VirtualKey = 0x45 },
    @{ Identifier = 10; Name = 'Win+R (Run)'; Modifiers = 8; VirtualKey = 0x52 },
    @{ Identifier = 11; Name = 'Win+L (lock)'; Modifiers = 8; VirtualKey = 0x4C },
    @{ Identifier = 12; Name = 'Win+Period (emoji panel)'; Modifiers = 8; VirtualKey = 0xBE },
    @{ Identifier = 13; Name = 'Win+Shift+S (screen snip)'; Modifiers = 12; VirtualKey = 0x53 },
    @{ Identifier = 14; Name = 'Ctrl+Shift+Escape (Task Manager)'; Modifiers = 6; VirtualKey = 0x1B },
    @{ Identifier = 15; Name = 'Ctrl+Alt+Delete (secure attention)'; Modifiers = 3; VirtualKey = 0x2E },
    @{ Identifier = 16; Name = 'F12 alone (kept for debuggers)'; Modifiers = 0; VirtualKey = 0x7B }
)

function Get-ModifierName {
    param([long]$VirtualKey)
    foreach ($modifierKey in $modifierKeys) {
        if ($modifierKey.VirtualKey -eq $VirtualKey) { return $modifierKey.Name }
    }
    return 'unknown'
}

function Get-ModifierPresses {
    <# The hook's down and up events within one round, as presses: the key,
       when it went down after the round began, how long it was held, how
       many repeats arrived while it was held, and its flags. #>
    param([object[]]$ModifierEvents, [long]$RoundStart, [long]$RoundEnd)
    $presses = @()
    $openPresses = @{}
    foreach ($modifierEvent in $ModifierEvents) {
        $eventTime = [long]$modifierEvent.unixMilliseconds
        if ($eventTime -lt $RoundStart -or $eventTime -gt $RoundEnd) { continue }
        $virtualKey = [int]$modifierEvent.virtualKey
        if ($modifierEvent.down) {
            if ($openPresses.ContainsKey($virtualKey)) {
                $openPresses[$virtualKey].repeatCount += 1
                continue
            }
            $press = [ordered]@{
                modifier = Get-ModifierName -VirtualKey $virtualKey
                virtualKey = $virtualKey
                downAfterMilliseconds = $eventTime - $RoundStart
                heldMilliseconds = $null
                repeatCount = 0
                scanCode = $modifierEvent.scanCode
                extended = $modifierEvent.extended
                injected = $modifierEvent.injected
                lowerIntegrityInjected = $modifierEvent.lowerIntegrityInjected
            }
            $openPresses[$virtualKey] = $press
            $presses += , $press
        }
        elseif ($openPresses.ContainsKey($virtualKey)) {
            $openPress = $openPresses[$virtualKey]
            $openPress.heldMilliseconds = ($eventTime - $RoundStart) - $openPress.downAfterMilliseconds
            $openPresses.Remove($virtualKey)
        }
    }
    return , $presses
}

function Find-DoubleTaps {
    <# Two presses of one modifier in a row, with no other modifier pressed
       between and each released within the hold limit: the time from the
       first press to the second, and the gap between release and press. #>
    param([object[]]$Presses, [int]$VirtualKey)
    $doubleTaps = @()
    for ($pressIndex = 1; $pressIndex -lt $Presses.Count; $pressIndex++) {
        $firstPress = $Presses[$pressIndex - 1]
        $secondPress = $Presses[$pressIndex]
        if ($firstPress.virtualKey -ne $VirtualKey -or $secondPress.virtualKey -ne $VirtualKey) { continue }
        if ($null -eq $firstPress.heldMilliseconds -or $null -eq $secondPress.heldMilliseconds) { continue }
        if ($firstPress.heldMilliseconds -gt $doubleTapHoldLimitMilliseconds -or $secondPress.heldMilliseconds -gt $doubleTapHoldLimitMilliseconds) { continue }
        $doubleTaps += , [ordered]@{
            pressToPressMilliseconds = $secondPress.downAfterMilliseconds - $firstPress.downAfterMilliseconds
            releaseToPressMilliseconds = $secondPress.downAfterMilliseconds - ($firstPress.downAfterMilliseconds + $firstPress.heldMilliseconds)
            firstHeldMilliseconds = $firstPress.heldMilliseconds
            secondHeldMilliseconds = $secondPress.heldMilliseconds
        }
    }
    return , $doubleTaps
}

function Get-RoundAnalysis {
    <# One round's presses and double taps, and whether a double tap would
       have been detected at each interval limit. #>
    param([object[]]$ModifierEvents, [long]$RoundStart, [long]$RoundEnd, [int]$VirtualKey)
    $presses = Get-ModifierPresses -ModifierEvents $ModifierEvents -RoundStart $RoundStart -RoundEnd $RoundEnd
    # Every modifier's presses are needed to see another modifier between
    # two taps, but only the round's own are kept, with a count of the rest.
    $doubleTaps = Find-DoubleTaps -Presses $presses -VirtualKey $VirtualKey
    $ownPresses = @($presses | Where-Object { $_.virtualKey -eq $VirtualKey })
    $detection = [ordered]@{}
    foreach ($intervalLimit in $doubleTapIntervalLimits) {
        $detection[('within' + $intervalLimit + 'Milliseconds')] = @($doubleTaps | Where-Object { $_.pressToPressMilliseconds -le $intervalLimit }).Count -gt 0
    }
    return [ordered]@{
        roundMilliseconds = $RoundEnd - $RoundStart
        presses = $ownPresses
        otherModifierPressCount = $presses.Count - $ownPresses.Count
        doubleTaps = $doubleTaps
        doubleTapDetected = $detection
    }
}

function Invoke-DoubleTapRound {
    <# One round: the author double taps a modifier over an application, then
       says which application was in front and what, if anything, acted. #>
    param([hashtable]$Experiment, [hashtable]$ModifierKey, [string]$RoundKind, [string]$InstructionText)
    $roundStart = Get-UnixMilliseconds
    $finished = Wait-ForAuthor -Experiment $Experiment -StepIdentifier ('double tap round: ' + $RoundKind + ', ' + $ModifierKey.Name) -InstructionText $InstructionText
    $roundEnd = Get-UnixMilliseconds
    $roundFacts = [ordered]@{
        roundKind = $RoundKind
        modifier = $ModifierKey.Name
        virtualKey = $ModifierKey.VirtualKey
        finishedWithinTimeLimit = $finished
        roundStart = $roundStart
        roundEnd = $roundEnd
    }
    $roundFacts.applicationInFront = Read-AuthorAnswer -Experiment $Experiment -QuestionIdentifier ('application in front: ' + $RoundKind + ', ' + $ModifierKey.Name) `
        -QuestionText 'Which application was in front when you double tapped? Type skipped if you did not (for example, if your keyboard has no such key).'
    $roundFacts.whatActed = Read-AuthorAnswer -Experiment $Experiment -QuestionIdentifier ('what acted: ' + $RoundKind + ', ' + $ModifierKey.Name) `
        -QuestionText 'Did anything happen when you double tapped, in that application or in Windows (a menu, a search box, the Start menu, a language switch)? Describe it, or type nothing.'
    return $roundFacts
}

function Get-DoubleTapInstruction {
    param([string]$ModifierName, [string]$WhereText)
    return ('Round: ' + $ModifierName + '. Click into ' + $WhereText + ', double tap ' + $ModifierName + ' there (two quick taps, no other key), ' +
        'then come back by clicking this window''s title bar and press Enter. If your keyboard has no ' + $ModifierName + ', just press Enter.')
}

function Invoke-ModifierRounds {
    <# Experiment 12's rounds: each modifier, extra rounds, an elevated
       application, the lock screen and a comfortable pace. #>
    param([hashtable]$Experiment)
    $rounds = @()
    foreach ($modifierKey in $modifierKeys) {
        $rounds += , (Invoke-DoubleTapRound -Experiment $Experiment -ModifierKey $modifierKey -RoundKind 'each modifier' `
                -InstructionText (Get-DoubleTapInstruction -ModifierName $modifierKey.Name -WhereText 'an application of your choice (a different one each round if you can: the IDE, the browser, the terminal, Outlook, Teams)'))
    }
    for ($extraRound = 1; $extraRound -le $extraRoundLimit; $extraRound++) {
        $moreRounds = Read-YesNoAnswer -Experiment $Experiment -QuestionIdentifier ('another round ' + $extraRound) -DefaultAnswer $false `
            -Explanation 'Another round lets you try a modifier over another application, to fill in the clash table.' -QuestionText 'Another round?'
        if (-not $moreRounds) { break }
        for ($modifierIndex = 0; $modifierIndex -lt $modifierKeys.Count; $modifierIndex++) { Write-Host ('  ' + ($modifierIndex + 1) + '. ' + $modifierKeys[$modifierIndex].Name) }
        $chosenText = Read-AuthorAnswer -Experiment $Experiment -QuestionIdentifier ('modifier for round ' + $extraRound) -QuestionText 'Which modifier (number)?'
        $chosenNumber = 0
        if (-not ([int]::TryParse($chosenText.Trim(), [ref]$chosenNumber) -and $chosenNumber -ge 1 -and $chosenNumber -le $modifierKeys.Count)) { continue }
        $chosenKey = $modifierKeys[$chosenNumber - 1]
        $rounds += , (Invoke-DoubleTapRound -Experiment $Experiment -ModifierKey $chosenKey -RoundKind 'extra' `
                -InstructionText (Get-DoubleTapInstruction -ModifierName $chosenKey.Name -WhereText 'another application'))
    }
    if (Read-YesNoAnswer -Experiment $Experiment -QuestionIdentifier 'opt in: elevated round' -DefaultAnswer $false `
            -Explanation 'If an application is running as administrator, a round over it shows whether the hook sees keys sent to it.' -QuestionText 'Try a round over an elevated application?') {
        $rounds += , (Invoke-DoubleTapRound -Experiment $Experiment -ModifierKey $modifierKeys[0] -RoundKind 'elevated application' `
                -InstructionText (Get-DoubleTapInstruction -ModifierName $modifierKeys[0].Name -WhereText 'the application running as administrator'))
    }
    if (Read-YesNoAnswer -Experiment $Experiment -QuestionIdentifier 'opt in: lock screen round' -DefaultAnswer $false `
            -Explanation ('A lock screen round: press Win+L, double tap Left Control on the lock screen, then sign in again (with a PIN or Windows Hello if you can), ' +
                'come back here and press Enter. For this round only whether a Left Control event arrived and whether the double tap was seen are recorded, nothing else.') `
            -QuestionText 'Try the lock screen round?') {
        $rounds += , (Invoke-DoubleTapRound -Experiment $Experiment -ModifierKey $modifierKeys[0] -RoundKind 'lock screen' `
                -InstructionText 'Press Win+L now. On the lock screen, double tap Left Control. Then sign in, come back to this window and press Enter.')
    }
    $rounds += , (Invoke-DoubleTapRound -Experiment $Experiment -ModifierKey $modifierKeys[0] -RoundKind 'comfortable pace' `
            -InstructionText ('Last round, for the interval: over any application, double tap Left Control five times at the pace that feels natural, ' +
                'with a second or so between double taps. Then come back and press Enter.'))
    return , $rounds
}

function Invoke-HookPart {
    <# The low level hook, the double tap rounds the given script block
       runs (experiment 12's own by default) and their analysis. #>
    param([hashtable]$Experiment, [scriptblock]$RoundsScript = { param([hashtable]$RoundsExperiment) Invoke-ModifierRounds -Experiment $RoundsExperiment })
    $hookFacts = [ordered]@{ doubleTapHoldLimitMilliseconds = $doubleTapHoldLimitMilliseconds }
    $hookProbe = Start-ProbeProcess -Experiment $Experiment -ProbeArguments @('keyboard-hook', ('seconds=' + $hookTimeLimitSeconds))
    if (-not $hookProbe.Started) {
        $hookFacts.started = $false
        $hookFacts.startProblem = $hookProbe.StartProblem
        return $hookFacts
    }
    $rounds = @()
    try {
        $hookRecord = Wait-ProbeRecord -RunningProgram $hookProbe -RecordKind 'hook' -TimeLimitSeconds 20
        if ($null -eq $hookRecord -or -not $hookRecord.installed) {
            $hookFacts.installed = $false
            if ($null -ne $hookRecord) {
                $hookFacts.installError = $hookRecord.errorCode
                $hookFacts.installErrorMessage = Protect-ExternalName -ExternalName $hookRecord.errorText
            }
        }
        else {
            $hookFacts.installed = $true
            $hookFacts.probeIntegrityLevel = $hookRecord.probeIntegrityText
            Write-Host ''
            Write-Host 'The hook is installed. It keeps only the modifier keys; nothing else you type reaches it beyond being passed on.' -ForegroundColor Green
            $rounds = & $RoundsScript $Experiment
        }
    }
    finally {
        $hookRun = Complete-RedirectedProgram -Experiment $Experiment -RunningProgram $hookProbe -TimeLimitSeconds 30 -StepName 'keyboard hook' -SendStop
    }
    $hookFacts.probeOutcome = $hookRun.Outcome
    $summaryRecords = Select-ProbeRecords -ProbeRecords $hookRun.Records -RecordKind 'hookSummary'
    if ($summaryRecords.Count -gt 0) {
        $hookFacts.storedModifierEvents = $summaryRecords[0].stored
        $hookFacts.overflowedModifierEvents = $summaryRecords[0].overflow
        $hookFacts.skippedAltGrControlEvents = $summaryRecords[0].altGrControlSkipped
    }
    $modifierEvents = Select-ProbeRecords -ProbeRecords $hookRun.Records -RecordKind 'modifier'
    $analysedRounds = @()
    foreach ($roundFacts in $rounds) {
        $roundAnalysis = Get-RoundAnalysis -ModifierEvents $modifierEvents -RoundStart $roundFacts.roundStart -RoundEnd $roundFacts.roundEnd -VirtualKey $roundFacts.virtualKey
        $roundFacts.Remove('roundStart')
        $roundFacts.Remove('roundEnd')
        if ($roundFacts.roundKind -eq 'lock screen') {
            # Win+L and signing in press other modifiers too, so only the
            # round's own modifier is looked at.
            $roundFacts.requestedModifierEventArrived = $roundAnalysis.presses.Count -gt 0
            $roundFacts.doubleTapSeen = $roundAnalysis.doubleTaps.Count -gt 0
        }
        else {
            $roundFacts.analysis = $roundAnalysis
        }
        $analysedRounds += , $roundFacts
    }
    $hookFacts.rounds = $analysedRounds
    return $hookFacts
}

function Test-HeldChord {
    <# One probe registers a chord and holds it; a second probe then tries to
       register the same chord. Shows what registration reports for a chord
       another program holds, apart from what the shell holds. #>
    param([hashtable]$Experiment)
    $heldChord = $candidateChords[0]
    $chordArgument = 'chord=' + $heldChord.Identifier + ':' + $heldChord.Modifiers + ':' + $heldChord.VirtualKey
    $heldFacts = [ordered]@{ chord = $heldChord.Name }
    $holderProbe = Start-ProbeProcess -Experiment $Experiment -ProbeArguments @('hot-keys', 'seconds=60', $chordArgument)
    $heldFacts.holderStarted = $holderProbe.Started
    if (-not $holderProbe.Started) { return $heldFacts }
    try {
        $holderReady = Wait-ProbeRecord -RunningProgram $holderProbe -RecordKind 'ready' -TimeLimitSeconds 20
        $heldFacts.holderRegistered = ($null -ne $holderReady) -and ($holderReady.registeredCount -eq 1)
        if ($heldFacts.holderRegistered) {
            $secondRun = Invoke-ProbeOnce -Experiment $Experiment -ProbeArguments @('hot-keys', 'seconds=1', $chordArgument) -TimeLimitSeconds 30
            $secondRecords = Select-ProbeRecords -ProbeRecords $secondRun.Records -RecordKind 'registration'
            if ($secondRecords.Count -gt 0) {
                $heldFacts.secondRegistered = $secondRecords[0].registered
                $heldFacts.secondErrorCode = $secondRecords[0].errorCode
                $heldFacts.secondErrorMessage = Protect-ExternalName -ExternalName $secondRecords[0].errorText
            }
        }
    }
    finally {
        $holderRun = Complete-RedirectedProgram -Experiment $Experiment -RunningProgram $holderProbe -TimeLimitSeconds 15 -StepName 'chord holder' -SendStop
        $heldFacts.holderProbeOutcome = $holderRun.Outcome
    }
    return $heldFacts
}

function Invoke-HotKeyPart {
    <# Registers the candidate chords, lets the author press the registered
       ones, and records what registration reported and what arrived. #>
    param([hashtable]$Experiment)
    $hotKeyFacts = [ordered]@{}
    $chordArguments = @('hot-keys', ('seconds=' + ($hotKeyPressSeconds + 600)))
    foreach ($candidateChord in $candidateChords) { $chordArguments += ('chord=' + $candidateChord.Identifier + ':' + $candidateChord.Modifiers + ':' + $candidateChord.VirtualKey) }
    $hotKeyProbe = Start-ProbeProcess -Experiment $Experiment -ProbeArguments $chordArguments
    if (-not $hotKeyProbe.Started) {
        $hotKeyFacts.started = $false
        $hotKeyFacts.startProblem = $hotKeyProbe.StartProblem
        return $hotKeyFacts
    }
    try {
        $readyRecord = Wait-ProbeRecord -RunningProgram $hotKeyProbe -RecordKind 'ready' -TimeLimitSeconds 20
        if ($null -ne $readyRecord) {
            $registeredNames = @()
            foreach ($registrationRecord in (Select-ProbeRecords -ProbeRecords @($hotKeyProbe.Lines | ForEach-Object { ConvertFrom-ProbeLine -ProbeLine $_ }) -RecordKind 'registration')) {
                if ($registrationRecord.registered) {
                    $registeredNames += @($candidateChords | Where-Object { $_.Identifier -eq $registrationRecord.chordId } | ForEach-Object { $_.Name })
                }
            }
            Write-Host ''
            Write-Host 'These chords were registered by the probe:' -ForegroundColor Green
            foreach ($registeredName in $registeredNames) { Write-Host ('  ' + $registeredName) }
            Write-Host ('For the next ' + $hotKeyPressSeconds + ' seconds, press each of them once, over an application of your choice, a few seconds apart, in the order shown. ' +
                'Skip any you would rather not press. If the security screen appears, press Esc to leave it.')
            Show-TimedInstructions -TotalSeconds $hotKeyPressSeconds -TimedInstructions @(@{ AtSecond = 0; Text = 'Press the registered chords now.' }, @{ AtSecond = ($hotKeyPressSeconds - 15); Text = 'Fifteen seconds left.' })
        }
    }
    finally {
        $hotKeyRun = Complete-RedirectedProgram -Experiment $Experiment -RunningProgram $hotKeyProbe -TimeLimitSeconds 30 -StepName 'hot key registration' -SendStop
    }
    $hotKeyFacts.probeOutcome = $hotKeyRun.Outcome
    $deliveries = Select-ProbeRecords -ProbeRecords $hotKeyRun.Records -RecordKind 'delivery'
    $chordFindings = @()
    foreach ($candidateChord in $candidateChords) {
        $chordFinding = [ordered]@{ chord = $candidateChord.Name; modifiers = $candidateChord.Modifiers; virtualKey = $candidateChord.VirtualKey }
        foreach ($registrationRecord in (Select-ProbeRecords -ProbeRecords $hotKeyRun.Records -RecordKind 'registration')) {
            if ($registrationRecord.chordId -ne $candidateChord.Identifier) { continue }
            $chordFinding.registered = $registrationRecord.registered
            $chordFinding.errorCode = $registrationRecord.errorCode
            $chordFinding.errorMessage = Protect-ExternalName -ExternalName $registrationRecord.errorText
        }
        $chordFinding.timesDelivered = @($deliveries | Where-Object { $_.chordId -eq $candidateChord.Identifier }).Count
        $chordFindings += , $chordFinding
    }
    $hotKeyFacts.chords = $chordFindings
    $hotKeyFacts.chordHeldByAnotherProbe = Test-HeldChord -Experiment $Experiment
    $hotKeyFacts.alsoActedOnByAuthor = Read-AuthorAnswer -Experiment $Experiment -QuestionIdentifier 'chords also acted on' `
        -QuestionText 'For the chords you pressed: did the application in front, or Windows, also act on any of them? Name the chord and what happened, or type none.'
    return $hotKeyFacts
}

function Invoke-KeyboardTriggerExperiment {
    param([hashtable]$Experiment)
    $results = [ordered]@{}
    $results.keyboardLayout = (Get-Culture).KeyboardLayoutId
    $results.hook = Invoke-RecordedStep -Experiment $Experiment -StepName 'low level keyboard hook and double taps' -StepScript { Invoke-HookPart -Experiment $Experiment }
    $results.hotKeys = Invoke-RecordedStep -Experiment $Experiment -StepName 'hot key registration' -StepScript { Invoke-HotKeyPart -Experiment $Experiment }
    $results.preferredTriggerByAuthor = Read-AuthorAnswer -Experiment $Experiment -QuestionIdentifier 'preferred trigger' `
        -QuestionText 'Which double tap or chord would you choose as the default, and did any interval feel too quick or too slow?'
    return $results
}

# Dot sourced (by its rerun, which reuses its functions), the script only
# defines its functions; run, it runs the experiment.
if ($MyInvocation.InvocationName -ne '.') {
    Invoke-ProbeExperiment -ExperimentSession $ExperimentSession -ExperimentNumber '12' -ScriptName 'Invoke-Experiment12KeyboardTriggers.ps1' `
        -ResultFileName 'experiment-12-keyboard-triggers.json' `
        -IntroductionLines @(
            'the summon trigger: a modifier double tap and key chords',
            'A small windowless program watches the modifier keys only, while you double tap each one, then registers key chords and sees which arrive.',
            'It takes about 15 minutes.') `
        -ConfirmationExplanation ('This experiment installs a low level keyboard hook in a program compiled on this machine, which endpoint security may flag. ' +
            'The hook keeps only the modifier keys (Control, Shift, Alt, Windows) and passes everything else on unseen. ' +
            'Please tell IT before running it. A yes means you have, and want to go on.') `
        -ExperimentBody { param([hashtable]$Experiment) Invoke-KeyboardTriggerExperiment -Experiment $Experiment }
}
