<#
Experiment 9 of the tfii plan (docs/SPECIFICATION.md, section 17): the top
level windows of a dozen applications through Win32 enumeration, and how
reliable the window event hooks are (WD16).

What it does, through the kit's probe (compiled on this machine, windowless):
  - enumerates every top level window: its class, its program's file name
    (never the folder), whether it is visible, minimised or maximised,
    whether it is cloaked (DwmGetWindowAttribute) and on which virtual
    desktop (IVirtualDesktopManager), its owner, its tool window and other
    styles, its size, and its program's integrity level where readable
  - watches window events (SetWinEventHook, out of context) for create,
    destroy, show, hide, name change, foreground, minimise, cloak and
    input desktop switch (lock screen, UAC) for a timed period while the author works, and checks
    them against a poll of every window once a second: counts, rates,
    delivery delays, the longest quiet gap, and changes the poll saw with
    no matching event
  - works out, for every window, the reasons a publishing rule could give
    for leaving it out, and counts the watch's changes again for the
    windows that rule would publish only

Titles are shown on this screen only. They are recorded as a length, the
kinds of characters in them and any invisible characters, unless the author
picks a title to keep in full. Program names that are not public software
are recorded as <other program N> unless the author keeps them.

What it changes: nothing. It writes only its own results file and the probe,
which the kit deletes at the end.

Run it alone with .\Invoke-Experiment09WindowEnumeration.ps1, or through
.\Invoke-WindowsExperiments.ps1.
#>
param([hashtable]$ExperimentSession)

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version 2.0
. (Join-Path $PSScriptRoot 'ExperimentKitCommon.ps1')

$eventWatchSeconds = 150
$windowRecordLimit = 400
$titleChoiceLimit = 60
$screenTitleLength = 90

$eventWatchInstructions = @(
    @{ AtSecond = 0; Text = 'Open a new window in any application (Ctrl+N in a browser or in File Explorer).' },
    @{ AtSecond = 15; Text = 'Close that window again.' },
    @{ AtSecond = 30; Text = 'Minimise a window, then restore it from the taskbar.' },
    @{ AtSecond = 45; Text = 'Switch between three applications, with the mouse and with Alt+Tab.' },
    @{ AtSecond = 60; Text = 'Change a title: switch tabs in the browser, or open another file in the IDE.' },
    @{ AtSecond = 75; Text = 'If you use virtual desktops: Win+Ctrl+Right to another desktop, wait, then Win+Ctrl+Left back.' },
    @{ AtSecond = 95; Text = 'Open a dialog and close it, for example File, Open in Notepad, then Cancel.' },
    @{ AtSecond = 110; Text = 'Open a Store application (Calculator or Settings), then close it.' },
    @{ AtSecond = 130; Text = 'Do anything else you like with windows until the time is up.' }
)

function Get-InvisibleCharacterFacts {
    <# The characters in a title that show nothing: format characters (zero
       width spaces and joiners, direction marks), controls, and spaces other
       than the plain space, by code point, and where in the title they sit. #>
    param([string]$Text)
    $codePointCounts = [ordered]@{}
    $placesFound = @()
    if ($null -eq $Text) { $Text = '' }
    for ($characterIndex = 0; $characterIndex -lt $Text.Length; $characterIndex++) {
        $character = $Text[$characterIndex]
        $characterCategory = [System.Globalization.CharUnicodeInfo]::GetUnicodeCategory($character)
        $isInvisible = ($characterCategory -eq 'Format') -or ($characterCategory -eq 'Control') -or (($characterCategory -eq 'SpaceSeparator') -and ($character -ne ' '))
        if (-not $isInvisible) { continue }
        $codePointText = 'U+' + ([int]$character).ToString('X4')
        if ($null -eq $codePointCounts[$codePointText]) { $codePointCounts[$codePointText] = 1 } else { $codePointCounts[$codePointText] += 1 }
        if ($characterIndex -eq 0) { $placeName = 'start' } elseif ($characterIndex -eq $Text.Length - 1) { $placeName = 'end' } else { $placeName = 'middle' }
        if ($placesFound -notcontains $placeName) { $placesFound += $placeName }
    }
    return [ordered]@{ codePoints = $codePointCounts; places = $placesFound }
}

function Get-CloakedMeaning {
    param($CloakedValue)
    if ($null -eq $CloakedValue -or $CloakedValue -lt 0) { return 'unreadable' }
    if ($CloakedValue -eq 0) { return 'not cloaked' }
    $meanings = @()
    if ($CloakedValue -band 1) { $meanings += 'by the application' }
    if ($CloakedValue -band 2) { $meanings += 'by the shell' }
    if ($CloakedValue -band 4) { $meanings += 'inherited from its owner' }
    return 'cloaked ' + ($meanings -join ' and ')
}

function ConvertTo-WindowFinding {
    <# One window as recorded: the probe's facts without its text, the
       program and class through the session's naming, and the title as a
       description, or in full when the author kept it. #>
    param([hashtable]$Experiment, [System.Collections.IDictionary]$WindowRecord, [int]$WindowNumber, [string[]]$Reasons, [bool]$KeepTitle)
    $windowFinding = [ordered]@{ windowNumber = $WindowNumber }
    $probeFacts = Copy-ProbeRecord -ProbeRecord $WindowRecord
    $probeFacts.Remove('windowHandle')
    $probeFacts.Remove('processId')
    $recordedProgram = ConvertTo-RecordedProgramName -ExperimentSession $Experiment.Session -ProgramName $WindowRecord.programText
    $windowFinding.program = $recordedProgram
    # A class name can carry the program's own name (HwndWrapper[name.exe;...]),
    # so it is kept only for public software.
    if ($recordedProgram.StartsWith('<')) { $windowFinding.className = '<class of ' + $recordedProgram.Trim('<', '>') + '>' }
    else { $windowFinding.className = [string]$WindowRecord.classText }
    $windowFinding.integrityLevel = $WindowRecord.integrityText
    $windowFinding.cloaked = Get-CloakedMeaning -CloakedValue $WindowRecord.cloakedValue
    $windowFinding.onOtherVirtualDesktop = Test-OnOtherVirtualDesktop -WindowRecord $WindowRecord
    $windowFinding.title = Get-TextDescription -Text $WindowRecord.titleText -IncludeText:$KeepTitle
    $windowFinding.title.invisibleCharacters = Get-InvisibleCharacterFacts -Text $WindowRecord.titleText
    $windowFinding.probeFacts = $probeFacts
    $windowFinding.publishingRuleReasons = $Reasons
    $windowFinding.wouldBePublished = $Reasons.Count -eq 0
    return $windowFinding
}

function Add-Count {
    param([System.Collections.IDictionary]$Counts, [string]$CountName)
    if ($null -eq $Counts[$CountName]) { $Counts[$CountName] = 1 } else { $Counts[$CountName] += 1 }
}

function Get-SurveySummary {
    <# What the publishing rule must filter, as counts over every window. #>
    param([hashtable]$Experiment, [object[]]$WindowRecords, [object[]]$ReasonLists)
    $reasonCounts = [ordered]@{}
    $publishedByProgram = [ordered]@{}
    $summary = [ordered]@{
        windowsEnumerated = $WindowRecords.Count
        wouldBePublished = 0
        publishedMinimised = 0
        publishedOnOtherVirtualDesktops = 0
        publishedWithInvisibleCharactersInTitle = 0
        storeApplicationFrames = 0
        storeApplicationFramesPublished = 0
        windowsWithUnreadableProgram = 0
        windowsWithUnreadableToken = 0
        elevatedWindowsPublished = 0
        desktopQueryFailures = 0
    }
    for ($windowIndex = 0; $windowIndex -lt $WindowRecords.Count; $windowIndex++) {
        $windowRecord = $WindowRecords[$windowIndex]
        $reasons = $ReasonLists[$windowIndex]
        foreach ($reason in $reasons) { Add-Count -Counts $reasonCounts -CountName $reason }
        if ($windowRecord.programReadError -ne 0) { $summary.windowsWithUnreadableProgram += 1 }
        if ($windowRecord.tokenReadError -ne 0) { $summary.windowsWithUnreadableToken += 1 }
        if ($windowRecord.desktopQueryResult -ne 0) { $summary.desktopQueryFailures += 1 }
        $isStoreFrame = $windowRecord.classText -eq 'ApplicationFrameWindow'
        if ($isStoreFrame) { $summary.storeApplicationFrames += 1 }
        if ($reasons.Count -gt 0) { continue }
        $summary.wouldBePublished += 1
        Add-Count -Counts $publishedByProgram -CountName (ConvertTo-RecordedProgramName -ExperimentSession $Experiment.Session -ProgramName $windowRecord.programText)
        if ($windowRecord.minimised) { $summary.publishedMinimised += 1 }
        if (Test-OnOtherVirtualDesktop -WindowRecord $windowRecord) { $summary.publishedOnOtherVirtualDesktops += 1 }
        if (@((Get-InvisibleCharacterFacts -Text $windowRecord.titleText).places).Count -gt 0) { $summary.publishedWithInvisibleCharactersInTitle += 1 }
        if ($isStoreFrame) { $summary.storeApplicationFramesPublished += 1 }
        if ($windowRecord.integrityText -eq 'high') { $summary.elevatedWindowsPublished += 1 }
    }
    $summary.exclusionReasonCounts = $reasonCounts
    $summary.publishedWindowsByProgram = $publishedByProgram
    return $summary
}

function Get-PollChangeFindings {
    <# The poll's changes of one record kind, each with the share that no
       event matched. #>
    param([object[]]$ProbeRecords, [string]$RecordKind)
    $pollChanges = @()
    foreach ($changeRecord in (Select-ProbeRecords -ProbeRecords $ProbeRecords -RecordKind $RecordKind)) {
        $changeFinding = Copy-ProbeRecord -ProbeRecord $changeRecord
        # Read by index: the key is named count, like a dictionary's own property.
        if ($changeFinding['count'] -gt 0) { $changeFinding.missedShare = [math]::Round(1 - ($changeFinding['withMatchingEvent'] / $changeFinding['count']), 3) }
        $pollChanges += , $changeFinding
    }
    return , $pollChanges
}

function Invoke-EventWatch {
    <# Starts the probe's event watch, shows the author what to do while it
       runs, then stops it and returns its counts, with program names
       through the session's naming. #>
    param([hashtable]$Experiment)
    $watchFacts = [ordered]@{ watchSeconds = $eventWatchSeconds }
    $runningProbe = Start-ProbeProcess -Experiment $Experiment -ProbeArguments @('window-events', ('seconds=' + ($eventWatchSeconds + 60)), 'poll=1000')
    if (-not $runningProbe.Started) {
        $watchFacts.started = $false
        $watchFacts.startProblem = $runningProbe.StartProblem
        return $watchFacts
    }
    $watchFacts.started = $true
    Write-Host ('The watch runs for ' + $eventWatchSeconds + ' seconds. Follow the instructions as they appear; this window does not need to be in front.')
    Show-TimedInstructions -TotalSeconds $eventWatchSeconds -TimedInstructions $eventWatchInstructions
    $watchRun = Complete-RedirectedProgram -Experiment $Experiment -RunningProgram $runningProbe -TimeLimitSeconds 60 -StepName 'window event watch' -SendStop
    $watchFacts.probeOutcome = $watchRun.Outcome
    $watchRecords = Select-ProbeRecords -ProbeRecords $watchRun.Records -RecordKind 'watch'
    if ($watchRecords.Count -gt 0) { $watchFacts.watch = Copy-ProbeRecord -ProbeRecord $watchRecords[0] }
    $eventKinds = @()
    foreach ($kindRecord in (Select-ProbeRecords -ProbeRecords $watchRun.Records -RecordKind 'eventKind')) { $eventKinds += , (Copy-ProbeRecord -ProbeRecord $kindRecord) }
    $watchFacts.eventKinds = $eventKinds
    $watchFacts.changesSeenByPolling = Get-PollChangeFindings -ProbeRecords $watchRun.Records -RecordKind 'pollChange'
    # The same changes for the windows the publishing rule would publish
    # only, as the provider follows them.
    $watchFacts.publishableChangesSeenByPolling = Get-PollChangeFindings -ProbeRecords $watchRun.Records -RecordKind 'publishableChange'
    $nameChanges = [ordered]@{}
    foreach ($nameChangeRecord in (Select-ProbeRecords -ProbeRecords $watchRun.Records -RecordKind 'nameChanges')) {
        Add-ProtectedDictionaryEntry -Dictionary $nameChanges -ExternalName (ConvertTo-RecordedProgramName -ExperimentSession $Experiment.Session -ProgramName $nameChangeRecord.programText) -EntryValue $nameChangeRecord['count']
    }
    $watchFacts.titleChangeEventsByProgram = $nameChanges
    return $watchFacts
}

function Invoke-WindowEnumerationExperiment {
    param([hashtable]$Experiment)
    $results = [ordered]@{}
    Wait-ForAuthor -Experiment $Experiment -StepIdentifier 'application setup' -InstructionText (
        'Before the survey, open about a dozen applications you use, for example:' + "`n" +
        '  - a JetBrains IDE, Edge (and Chrome or Firefox if you use them), Windows Terminal or another terminal' + "`n" +
        '  - a Store application such as Calculator or Settings, Outlook or Teams, File Explorer, Notepad' + "`n" +
        '  - an application running as administrator, if you have one (most people on a managed machine do not)' + "`n" +
        'Then minimise two windows, and if you use virtual desktops put one or two windows on another desktop' + "`n" +
        '(Win+Tab, New desktop, drag a window onto it) and come back to this desktop.') | Out-Null
    $results.openedApplicationsByAuthor = Read-AuthorAnswer -Experiment $Experiment -QuestionIdentifier 'applications opened' `
        -QuestionText 'Which applications did you open? List them by product (for example: IntelliJ IDEA, Edge, Windows Terminal, Calculator, Outlook).'

    $windowSurvey = Invoke-WindowSurvey -Experiment $Experiment
    $results.surveyOutcome = $windowSurvey.Outcome
    if ($null -eq $windowSurvey.Survey) {
        $results.skippedReason = 'The probe gave no survey; see surveyOutcome and recordedProblems.'
        return $results
    }
    $results.survey = Copy-ProbeRecord -ProbeRecord $windowSurvey.Survey
    $results.virtualDesktopManagerProblem = $windowSurvey.Survey.virtualDesktopManagerProblemText
    $windowRecords = @($windowSurvey.Windows)
    $reasonLists = @()
    $programNames = @()
    foreach ($windowRecord in $windowRecords) {
        $reasonLists += , (Get-PublishingRuleReasons -WindowRecord $windowRecord)
        $programNames += [string]$windowRecord.programText
    }
    Select-ProgramNamesToKeep -Experiment $Experiment -ProgramNames $programNames

    # The author checks the kit's view of the published windows, which are
    # shown on this screen only.
    $publishedIndexes = @()
    for ($windowIndex = 0; $windowIndex -lt $windowRecords.Count; $windowIndex++) {
        if ($reasonLists[$windowIndex].Count -eq 0) { $publishedIndexes += $windowIndex }
    }
    Write-Host ''
    Write-Host ('The kit would publish these ' + $publishedIndexes.Count + ' windows:')
    $screenLabels = @()
    foreach ($publishedIndex in $publishedIndexes) { $screenLabels += (Get-WindowScreenLabel -WindowRecord $windowRecords[$publishedIndex] -TitleLength $screenTitleLength) }
    for ($labelIndex = 0; $labelIndex -lt $screenLabels.Count; $labelIndex++) { Write-Host ('  ' + ($labelIndex + 1) + '. ' + $screenLabels[$labelIndex]) }
    $results.authorCheckOfPublishedWindows = Read-AuthorAnswer -Experiment $Experiment -QuestionIdentifier 'published windows check' `
        -QuestionText ('Is anything missing from that list (a window you can see or switch to with Alt+Tab), or anything there that is not a real window? ' +
            'Are the windows marked minimised and other desktop right? Describe by number and program, or type all right.')
    $results.elevatedApplicationOpenByAuthor = Read-YesNoAnswer -Experiment $Experiment -QuestionIdentifier 'elevated application open' -DefaultAnswer $false `
        -Explanation 'An elevated application is one started with Run as administrator.' -QuestionText 'Is an elevated application open now?'

    $keptTitleIndexes = @()
    $keepAnyTitle = Read-YesNoAnswer -Experiment $Experiment -QuestionIdentifier 'opt in: keep some titles in full' -DefaultAnswer $false `
        -Explanation ('Titles are recorded only as their length and the kinds of characters in them. A yes lets you pick, from the list above, titles to keep in full, ' +
            'which helps show what the publishing rule meets. Pick only titles that hold nothing private.') -QuestionText 'Keep any titles in full?'
    if ($keepAnyTitle) {
        $choiceLabels = @($screenLabels | Select-Object -First $titleChoiceLimit)
        $chosenIndexes = Select-ValuesToKeep -Experiment $Experiment -QuestionIdentifier 'titles to keep' -IntroductionText 'Titles you may keep in full:' -ScreenLabels $choiceLabels
        foreach ($chosenIndex in $chosenIndexes) {
            $keptTitleIndexes += $publishedIndexes[$chosenIndex]
        }
    }

    $results.summary = Get-SurveySummary -Experiment $Experiment -WindowRecords $windowRecords -ReasonLists $reasonLists
    $windowFindings = @()
    $windowNumber = 0
    for ($windowIndex = 0; $windowIndex -lt $windowRecords.Count; $windowIndex++) {
        $windowRecord = $windowRecords[$windowIndex]
        $windowNumber += 1
        # Invisible windows without a title are only counted; they are
        # hundreds of helper windows that no rule would publish.
        if (-not $windowRecord.visible -and [string]::IsNullOrEmpty([string]$windowRecord.titleText) -and $windowRecord.cloakedValue -le 0) { continue }
        if ($windowFindings.Count -ge $windowRecordLimit) { break }
        $windowFindings += , (ConvertTo-WindowFinding -Experiment $Experiment -WindowRecord $windowRecord -WindowNumber $windowNumber -Reasons $reasonLists[$windowIndex] -KeepTitle ($keptTitleIndexes -contains $windowIndex))
    }
    $results.windowsRecorded = $windowFindings.Count
    $results.titlesKeptInFull = $keptTitleIndexes.Count
    $results.windowRecordLimit = $windowRecordLimit
    $results.windows = $windowFindings

    $runWatch = Read-YesNoAnswer -Experiment $Experiment -QuestionIdentifier 'opt in: event watch' -DefaultAnswer $true `
        -Explanation ('Next the kit watches window events for ' + $eventWatchSeconds + ' seconds while you open, close, minimise and switch windows as it asks. ' +
            'Only counts and times are recorded, never titles.') -QuestionText 'Start the event watch now?'
    if ($runWatch) {
        $results.eventWatch = Invoke-RecordedStep -Experiment $Experiment -StepName 'window event watch' -StepScript { Invoke-EventWatch -Experiment $Experiment }
        $results.eventWatchNotesByAuthor = Read-AuthorAnswer -Experiment $Experiment -QuestionIdentifier 'event watch notes' `
            -QuestionText 'Did you skip any instruction during the watch, or do anything else? Describe briefly, or type none.'
    }
    else {
        $results.eventWatch = [ordered]@{ watched = $false; reason = 'not chosen' }
    }
    return $results
}

# Dot sourced (by its rerun, which reuses its functions), the script only
# defines its functions; run, it runs the experiment.
if ($MyInvocation.InvocationName -ne '.') {
    Invoke-ProbeExperiment -ExperimentSession $ExperimentSession -ExperimentNumber '9' -ScriptName 'Invoke-Experiment09WindowEnumeration.ps1' `
        -ResultFileName 'experiment-09-window-enumeration.json' `
        -IntroductionLines @(
            'top level windows and window events through Win32',
            'This lists the windows of the applications you open and watches window events while you work. It changes nothing.',
            'It takes about 10 minutes, most of it opening applications.') `
        -ExperimentBody { param([hashtable]$Experiment) Invoke-WindowEnumerationExperiment -Experiment $Experiment }
}
