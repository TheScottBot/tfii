<#
The rerun of experiment 12 of the tfii plan (docs/SPECIFICATION.md, section
17): the summon trigger's gaps (WD18, WF18, WF20, WE12).

What it does, through the kit's probe, with no elevation:
  - experiment 12's low level keyboard hook, which keeps only the eight
    modifier keys, for two Right Shift rounds: double taps at a comfortable
    pace over any application, and, if the author has one, double taps over
    an elevated application: does the hook see Right Shift while an
    elevated window is in front?
  - experiment 12's chords registered with RegisterHotKey; then, chord by
    chord with Ctrl+Alt+Space first, the author presses the chord over an
    application and answers a plain yes or no: did that application, or
    Windows, also act on it? The kit counts the chord's deliveries in that
    round.
  - the summon test: a windowless probe that has just received
    Ctrl+Alt+Space, and separately one that has just seen a Right Shift
    double tap through its own modifiers only hook, creates one small
    window of its own, calls SetForegroundWindow, records half a second
    later whether that window is in front, and closes it two seconds later

What it changes: nothing. The hook, the chords and the small window last
only while the probe runs. It writes only its own results file and the
probe, which the kit deletes at the end. Please tell IT before running it,
as for experiment 12.

Run it with .\Invoke-WindowsExperiments.ps1 -Rerun, or alone with
.\Invoke-Rerun12KeyboardTriggers.ps1.
#>
param([hashtable]$ExperimentSession)

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version 2.0
# Experiment 12's modifiers, chords, rounds and their analysis.
. (Join-Path $PSScriptRoot 'Invoke-Experiment12KeyboardTriggers.ps1') -ExperimentSession $ExperimentSession

$chordProbeSeconds = 3600
$summonProbeSeconds = 1200
$summonWindowTitle = 'tfii experiment probe window'
$rightShiftKey = @($modifierKeys | Where-Object { $_.VirtualKey -eq 0xA1 })[0]
$summonChord = $candidateChords[0]

function Invoke-RightShiftRounds {
    <# The two Right Shift rounds, for Invoke-HookPart. #>
    param([hashtable]$Experiment)
    $rounds = @()
    $rounds += , (Invoke-DoubleTapRound -Experiment $Experiment -ModifierKey $rightShiftKey -RoundKind 'comfortable pace' `
            -InstructionText ('Over any application, double tap Right Shift five times at the pace that feels natural, with a second or so between double taps. ' +
                'Then come back by clicking this window''s title bar and press Enter.'))
    if (Read-YesNoAnswer -Experiment $Experiment -QuestionIdentifier 'opt in: elevated round' -DefaultAnswer $false `
            -Explanation 'If an application is running as administrator, a round over it shows whether the hook sees keys sent to it.' -QuestionText 'Try a round over an elevated application?') {
        $rounds += , (Invoke-DoubleTapRound -Experiment $Experiment -ModifierKey $rightShiftKey -RoundKind 'elevated application' `
                -InstructionText (Get-DoubleTapInstruction -ModifierName $rightShiftKey.Name -WhereText 'the application running as administrator'))
    }
    return , $rounds
}

function Invoke-ChordRounds {
    <# Registers experiment 12's chords and asks, chord by chord, whether the
       front application also acted, counting each chord's deliveries in its
       own round. #>
    param([hashtable]$Experiment)
    $chordFacts = [ordered]@{}
    $chordArguments = @('hot-keys', ('seconds=' + $chordProbeSeconds))
    foreach ($candidateChord in $candidateChords) { $chordArguments += ('chord=' + $candidateChord.Identifier + ':' + $candidateChord.Modifiers + ':' + $candidateChord.VirtualKey) }
    $chordProbe = Start-ProbeProcess -Experiment $Experiment -ProbeArguments $chordArguments
    if (-not $chordProbe.Started) {
        $chordFacts.started = $false
        $chordFacts.startProblem = $chordProbe.StartProblem
        return $chordFacts
    }
    $chordRounds = @()
    try {
        $readyRecord = Wait-ProbeRecord -RunningProgram $chordProbe -RecordKind 'ready' -TimeLimitSeconds 20
        $registrations = @()
        foreach ($probeLine in @($chordProbe.Lines)) {
            $probeRecord = ConvertFrom-ProbeLine -ProbeLine $probeLine
            if ($probeRecord.recordKind -eq 'registration') { $registrations += , $probeRecord }
        }
        # In the kit's order, so Ctrl+Alt+Space, the recommended default, is first.
        foreach ($candidateChord in $candidateChords) {
            if ($null -eq $readyRecord) { break }
            $registration = @($registrations | Where-Object { $_.chordId -eq $candidateChord.Identifier })
            if ($registration.Count -eq 0 -or -not $registration[0].registered) { continue }
            $roundStart = Get-UnixMilliseconds
            Wait-ForAuthor -Experiment $Experiment -StepIdentifier ('chord round: ' + $candidateChord.Name) -InstructionText (
                'Chord: ' + $candidateChord.Name + '. Click into an application of your choice, press ' + $candidateChord.Name + ' once there, ' +
                'then come back by clicking this window''s title bar and press Enter. To skip this chord, just press Enter.') | Out-Null
            $chordRounds += , [ordered]@{
                chord = $candidateChord.Name
                identifier = $candidateChord.Identifier
                roundStart = $roundStart
                roundEnd = Get-UnixMilliseconds
                applicationInFront = Read-AuthorAnswer -Experiment $Experiment -QuestionIdentifier ('application in front: ' + $candidateChord.Name) `
                    -QuestionText 'Which application was in front when you pressed it? Type skipped if you did not press it.'
                alsoActedOn = Read-YesNoAnswer -Experiment $Experiment -QuestionIdentifier ('also acted on: ' + $candidateChord.Name) -DefaultAnswer $false `
                    -Explanation $null -QuestionText ('Did that application, or Windows, also do something when you pressed ' + $candidateChord.Name + '?')
            }
        }
    }
    finally {
        $chordRun = Complete-RedirectedProgram -Experiment $Experiment -RunningProgram $chordProbe -TimeLimitSeconds 30 -StepName 'hot key registration' -SendStop
    }
    $chordFacts.probeOutcome = $chordRun.Outcome
    $chordFacts.registrations = @()
    foreach ($registrationRecord in (Select-ProbeRecords -ProbeRecords $chordRun.Records -RecordKind 'registration')) {
        $registrationFinding = Copy-ProbeRecord -ProbeRecord $registrationRecord
        $registrationFinding.errorMessage = Protect-ExternalName -ExternalName $registrationRecord.errorText
        $chordFacts.registrations += , $registrationFinding
    }
    $deliveries = Select-ProbeRecords -ProbeRecords $chordRun.Records -RecordKind 'delivery'
    foreach ($chordRound in $chordRounds) {
        $chordRound.deliveredInRound = @($deliveries | Where-Object {
                $_.chordId -eq $chordRound.identifier -and $_.unixMilliseconds -ge $chordRound.roundStart -and $_.unixMilliseconds -le $chordRound.roundEnd
            }).Count
        $chordRound.Remove('roundStart')
        $chordRound.Remove('roundEnd')
    }
    $chordFacts.rounds = $chordRounds
    return $chordFacts
}

function Invoke-SummonRound {
    <# One summon round: the probe arms its trigger, the author clicks into
       another application and gives the trigger, and the probe records
       whether its own window came to the front. #>
    param([hashtable]$Experiment, [string]$ProbeMode, [string[]]$TriggerArguments, [string]$TriggerInstruction)
    $summonFacts = [ordered]@{ mode = $ProbeMode }
    $summonProbe = Start-ProbeProcess -Experiment $Experiment -ProbeArguments (@($ProbeMode, ('seconds=' + $summonProbeSeconds)) + $TriggerArguments)
    if (-not $summonProbe.Started) {
        $summonFacts.started = $false
        $summonFacts.startProblem = $summonProbe.StartProblem
        return $summonFacts
    }
    try {
        $readyRecord = Wait-ProbeRecord -RunningProgram $summonProbe -RecordKind 'ready' -TimeLimitSeconds 20
        $summonFacts.armed = ($null -ne $readyRecord) -and [bool]$readyRecord.armed
        if ($null -ne $readyRecord) { $summonFacts.armError = $readyRecord.errorCode }
        if ($summonFacts.armed) {
            Wait-ForAuthor -Experiment $Experiment -StepIdentifier ('summon round: ' + $ProbeMode) -InstructionText (
                'Click into another application, then ' + $TriggerInstruction + ' once. A small window titled "' + $summonWindowTitle + '" should appear for two seconds.' + "`n" +
                'Then come back by clicking this window''s title bar and press Enter.') | Out-Null
            $summonFacts.windowCameToFrontByAuthor = Read-YesNoAnswer -Experiment $Experiment -QuestionIdentifier ('summon window in front: ' + $ProbeMode) -DefaultAnswer $false `
                -Explanation $null -QuestionText 'Did the small window appear in front of the application you had clicked into?'
            $summonFacts.seenByAuthor = Read-AuthorAnswer -Experiment $Experiment -QuestionIdentifier ('summon seen: ' + $ProbeMode) `
                -QuestionText 'What did you see? For example: the window came to the front; it appeared behind; its taskbar button flashed; nothing.'
        }
    }
    finally {
        $summonRun = Complete-RedirectedProgram -Experiment $Experiment -RunningProgram $summonProbe -TimeLimitSeconds 15 -StepName ('summon ' + $ProbeMode) -SendStop
    }
    $summonFacts.probeOutcome = $summonRun.Outcome
    foreach ($recordKind in @('summon', 'activation', 'closed', 'summonSummary')) {
        $kindFindings = @()
        foreach ($probeRecord in (Select-ProbeRecords -ProbeRecords $summonRun.Records -RecordKind $recordKind)) {
            $kindFinding = Copy-ProbeRecord -ProbeRecord $probeRecord
            if ($probeRecord.Contains('foregroundBeforeProgramText')) { $kindFinding.foregroundBeforeProgram = ConvertTo-RecordedProgramName -ExperimentSession $Experiment.Session -ProgramName $probeRecord.foregroundBeforeProgramText }
            if ($probeRecord.Contains('foregroundProgramText')) { $kindFinding.foregroundProgram = ConvertTo-RecordedProgramName -ExperimentSession $Experiment.Session -ProgramName $probeRecord.foregroundProgramText }
            $kindFindings += , $kindFinding
        }
        $summonFacts[$recordKind] = $kindFindings
    }
    return $summonFacts
}

function Invoke-KeyboardTriggerRerun {
    param([hashtable]$Experiment)
    $results = [ordered]@{}
    $results.keyboardLayout = (Get-Culture).KeyboardLayoutId
    $results.hook = Invoke-RecordedStep -Experiment $Experiment -StepName 'Right Shift rounds' -StepScript {
        Invoke-HookPart -Experiment $Experiment -RoundsScript { param([hashtable]$RoundsExperiment) Invoke-RightShiftRounds -Experiment $RoundsExperiment }
    }
    $results.chords = Invoke-RecordedStep -Experiment $Experiment -StepName 'chord rounds' -StepScript { Invoke-ChordRounds -Experiment $Experiment }
    Write-Host ''
    Write-Host ('Next, the summon test: a small window of the probe''s own, titled "' + $summonWindowTitle + '", appears for two seconds after each trigger.') -ForegroundColor Green
    $results.summonAfterHotKey = Invoke-RecordedStep -Experiment $Experiment -StepName 'summon after a hot key' -StepScript {
        Invoke-SummonRound -Experiment $Experiment -ProbeMode 'summon-hot-key' -TriggerArguments @(('modifiers=' + $summonChord.Modifiers), ('key=' + $summonChord.VirtualKey)) `
            -TriggerInstruction ('press ' + $summonChord.Name)
    }
    $results.summonAfterDoubleTap = Invoke-RecordedStep -Experiment $Experiment -StepName 'summon after a Right Shift double tap' -StepScript {
        Invoke-SummonRound -Experiment $Experiment -ProbeMode 'summon-double-tap' -TriggerArguments @() -TriggerInstruction 'double tap Right Shift'
    }
    return $results
}

# Dot sourced (by a test), the script only defines its functions; run, it
# runs the rerun.
if ($MyInvocation.InvocationName -ne '.') {
    Invoke-ProbeExperiment -ExperimentSession $ExperimentSession -ExperimentNumber '12 (rerun)' -ScriptName 'Invoke-Rerun12KeyboardTriggers.ps1' `
        -ResultFileName 'rerun-12-keyboard-triggers.json' `
        -IntroductionLines @(
            'the rerun: Right Shift double taps, what else acts on each chord, and summoning a window',
            'A small windowless program watches the modifier keys only while you double tap Right Shift, registers key chords, and then shows a small window of its own after a chord or a double tap.',
            'It takes about 10 minutes.') `
        -ConfirmationExplanation ('This rerun installs a low level keyboard hook in a program compiled on this machine, which endpoint security may flag, as experiment 12 did. ' +
            'The hook keeps only the modifier keys (Control, Shift, Alt, Windows) and passes everything else on unseen. ' +
            'Please tell IT before running it. A yes means you have, and want to go on.') `
        -ExperimentBody { param([hashtable]$Experiment) Invoke-KeyboardTriggerRerun -Experiment $Experiment }
}
