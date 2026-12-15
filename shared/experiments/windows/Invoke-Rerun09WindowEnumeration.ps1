<#
The rerun of experiment 9 of the tfii plan (docs/SPECIFICATION.md, section
17), with further questions (WD16, section 9's publishing rule):

  - a window on another virtual desktop: the author picks a window from the
    list, moves it to another desktop when asked, and the kit surveys again,
    recording the same window before and after the move (cloaked value,
    desktop query and its result, whether the rule would publish it)
  - a visible Store application, such as Calculator: its frame window, and
    the program of the core window the frame hosts, which is the
    application a published window must name
  - event reliability for the windows the publishing rule would publish
    only: the watch's poll counts which of those windows appeared, went,
    or became or stopped being publishable, and whether a create or destroy
    event, or another event a provider would act on, matched each. The
    probe's matching of appeared and disappeared windows is fixed: an
    event is kept for its window before the top level test, and a destroy
    counts when either of the last two polls knew the window.

It also counts the windows where the probe's own copy of the publishing
rule, which the watch uses, disagrees with the kit's.

Titles are shown on this screen only and recorded as descriptions; program
names that are not public software are recorded as <other program N>
unless the author keeps them, as in experiment 9.

What it changes: nothing; the author moves one window to another desktop
and may move it back. It writes only its own results file and the probe,
which the kit deletes at the end.

Run it with .\Invoke-WindowsExperiments.ps1 -Rerun, or alone with
.\Invoke-Rerun09WindowEnumeration.ps1.
#>
param([hashtable]$ExperimentSession)

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version 2.0
# Experiment 9's functions: window findings, the survey summary and the
# event watch, which reads the two settings below when it runs.
. (Join-Path $PSScriptRoot 'Invoke-Experiment09WindowEnumeration.ps1') -ExperimentSession $ExperimentSession

$eventWatchSeconds = 120
$eventWatchInstructions = @(
    @{ AtSecond = 0; Text = 'Open a new window in any application (Ctrl+N in a browser or in File Explorer).' },
    @{ AtSecond = 15; Text = 'Close that window again.' },
    @{ AtSecond = 30; Text = 'Open Calculator (or another Store application) from the Start menu, then close it.' },
    @{ AtSecond = 50; Text = 'Open a dialog and close it, for example File, Open in Notepad, then Cancel.' },
    @{ AtSecond = 65; Text = 'Win+Ctrl+Right to the other desktop, wait two seconds, then Win+Ctrl+Left back.' },
    @{ AtSecond = 80; Text = 'Open two new windows and close them both, quickly.' },
    @{ AtSecond = 100; Text = 'Do anything else you like with windows until the time is up.' }
)

function Get-SurveyWindowByHandle {
    param([object[]]$WindowRecords, [long]$WindowHandle)
    foreach ($windowRecord in $WindowRecords) {
        if ($windowRecord.windowHandle -eq $WindowHandle) { return $windowRecord }
    }
    return $null
}

function Read-ChosenWindowNumber {
    <# A window number from the list on the screen, or $null for none. #>
    param([hashtable]$Experiment, [string]$QuestionIdentifier, [string]$QuestionText, [int]$ListLength)
    $answerText = Read-AuthorAnswer -Experiment $Experiment -QuestionIdentifier $QuestionIdentifier -QuestionText $QuestionText
    $chosenNumber = 0
    if ([int]::TryParse($answerText.Trim(), [ref]$chosenNumber) -and $chosenNumber -ge 1 -and $chosenNumber -le $ListLength) { return $chosenNumber }
    return $null
}

function Show-PublishedWindows {
    <# Lists the windows the rule would publish on this screen only, and
       returns them in the order shown. #>
    param([object[]]$WindowRecords, [string]$IntroductionText)
    $publishedWindows = @()
    foreach ($windowRecord in $WindowRecords) {
        $windowReasons = Get-PublishingRuleReasons -WindowRecord $windowRecord
        if ($windowReasons.Count -eq 0) { $publishedWindows += , $windowRecord }
    }
    Write-Host ''
    Write-Host $IntroductionText
    for ($windowIndex = 0; $windowIndex -lt $publishedWindows.Count; $windowIndex++) {
        Write-Host ('  ' + ($windowIndex + 1) + '. ' + (Get-WindowScreenLabel -WindowRecord $publishedWindows[$windowIndex] -TitleLength $screenTitleLength))
    }
    return , $publishedWindows
}

function Get-RuleAgreement {
    <# How often the probe's copy of the publishing rule agrees with the
       kit's, over one survey. #>
    param([object[]]$WindowRecords)
    $agreement = [ordered]@{ windowsCompared = 0; disagreements = 0; probePublishesKitDoesNot = 0; kitPublishesProbeDoesNot = 0 }
    foreach ($windowRecord in $WindowRecords) {
        if ($null -eq $windowRecord['probePublishes']) { continue }
        $agreement.windowsCompared += 1
        $kitPublishes = (Get-PublishingRuleReasons -WindowRecord $windowRecord).Count -eq 0
        if ($kitPublishes -eq [bool]$windowRecord['probePublishes']) { continue }
        $agreement.disagreements += 1
        if ($kitPublishes) { $agreement.kitPublishesProbeDoesNot += 1 } else { $agreement.probePublishesKitDoesNot += 1 }
    }
    return $agreement
}

function Get-VirtualDesktopFacts {
    <# What the rule meets on other desktops: windows the desktop query
       placed there, published or not, and cloaked windows the query could
       not place, which the rule treats as not on another desktop. #>
    param([hashtable]$Experiment, [object[]]$WindowRecords)
    $desktopFacts = [ordered]@{
        windowsOnOtherDesktops = 0
        publishedOnOtherDesktops = 0
        cloakedValuesOnOtherDesktops = [ordered]@{}
        visibleWindowsWithFailedDesktopQuery = 0
        visibleShellCloakedWithFailedDesktopQuery = 0
        desktopQueryResults = [ordered]@{}
    }
    foreach ($windowRecord in $WindowRecords) {
        if (-not $windowRecord.visible) { continue }
        # As the unsigned HRESULT, read the way Microsoft documents it.
        Add-Count -Counts $desktopFacts.desktopQueryResults -CountName ('0x' + ([int64]$windowRecord.desktopQueryResult -band 4294967295).ToString('X8'))
        if ($windowRecord.desktopQueryResult -ne 0) {
            $desktopFacts.visibleWindowsWithFailedDesktopQuery += 1
            if ($windowRecord.cloakedValue -eq 2) { $desktopFacts.visibleShellCloakedWithFailedDesktopQuery += 1 }
        }
        if (-not (Test-OnOtherVirtualDesktop -WindowRecord $windowRecord)) { continue }
        $desktopFacts.windowsOnOtherDesktops += 1
        Add-Count -Counts $desktopFacts.cloakedValuesOnOtherDesktops -CountName (Get-CloakedMeaning -CloakedValue $windowRecord.cloakedValue)
        if ((Get-PublishingRuleReasons -WindowRecord $windowRecord).Count -eq 0) { $desktopFacts.publishedOnOtherDesktops += 1 }
    }
    return $desktopFacts
}

function Get-StoreFrameFindings {
    <# Each Store application frame: whether the rule would publish it, and
       the program of the core window it hosts. #>
    param([hashtable]$Experiment, [object[]]$WindowRecords, [object[]]$StoreFrameRecords, $ChosenStoreWindow)
    $frameFindings = @()
    foreach ($frameRecord in $StoreFrameRecords) {
        $frameWindow = Get-SurveyWindowByHandle -WindowRecords $WindowRecords -WindowHandle $frameRecord.windowHandle
        if ($null -eq $frameWindow) { continue }
        $frameReasons = Get-PublishingRuleReasons -WindowRecord $frameWindow
        $frameFindings += , [ordered]@{
            chosenByAuthor = ($null -ne $ChosenStoreWindow) -and ($ChosenStoreWindow.windowHandle -eq $frameRecord.windowHandle)
            wouldBePublished = $frameReasons.Count -eq 0
            publishingRuleReasons = $frameReasons
            cloaked = Get-CloakedMeaning -CloakedValue $frameWindow.cloakedValue
            visible = $frameWindow.visible
            minimised = $frameWindow.minimised
            title = Get-TextDescription -Text $frameWindow.titleText
            coreWindowFound = $frameRecord.coreWindowFound
            hostedProgram = ConvertTo-RecordedProgramName -ExperimentSession $Experiment.Session -ProgramName $frameRecord.hostedProgramText
            hostedIntegrityLevel = $frameRecord.hostedIntegrityText
        }
    }
    return , $frameFindings
}

function Get-MovedWindowFindings {
    <# The window the author moved, as each survey saw it. #>
    param([hashtable]$Experiment, $WindowBefore, $WindowAfter)
    $movedFindings = [ordered]@{ chosen = $null -ne $WindowBefore }
    if ($null -eq $WindowBefore) { return $movedFindings }
    $movedFindings.before = ConvertTo-WindowFinding -Experiment $Experiment -WindowRecord $WindowBefore -WindowNumber 1 `
        -Reasons (Get-PublishingRuleReasons -WindowRecord $WindowBefore) -KeepTitle $false
    $movedFindings.listedAfterTheMove = $null -ne $WindowAfter
    if ($null -ne $WindowAfter) {
        $movedFindings.after = ConvertTo-WindowFinding -Experiment $Experiment -WindowRecord $WindowAfter -WindowNumber 1 `
            -Reasons (Get-PublishingRuleReasons -WindowRecord $WindowAfter) -KeepTitle $false
    }
    return $movedFindings
}

function Invoke-WindowEnumerationRerun {
    param([hashtable]$Experiment)
    $results = [ordered]@{}
    Wait-ForAuthor -Experiment $Experiment -StepIdentifier 'rerun setup' -InstructionText (
        'Before the first survey, on this desktop:' + "`n" +
        '  - open a Store application, such as Calculator, from the Start menu, and leave it open and not minimised' + "`n" +
        '  - open an ordinary window you can move to another virtual desktop in a moment, such as Notepad' + "`n" +
        'Leave everything else as it is.') | Out-Null

    $surveyBefore = Invoke-WindowSurvey -Experiment $Experiment
    $results.surveyBeforeOutcome = $surveyBefore.Outcome
    if ($null -eq $surveyBefore.Survey) {
        $results.skippedReason = 'The probe gave no survey; see surveyBeforeOutcome and recordedProblems.'
        return $results
    }
    $windowsBefore = @($surveyBefore.Windows)
    $publishedBefore = Show-PublishedWindows -WindowRecords $windowsBefore -IntroductionText 'The kit would publish these windows now (shown here only, never recorded):'
    $movedNumber = Read-ChosenWindowNumber -Experiment $Experiment -QuestionIdentifier 'window to move' -ListLength $publishedBefore.Count `
        -QuestionText 'Which number will you move to another virtual desktop (not this PowerShell window)? Press Enter if you cannot use virtual desktops.'
    $storeNumber = Read-ChosenWindowNumber -Experiment $Experiment -QuestionIdentifier 'Store application window' -ListLength $publishedBefore.Count `
        -QuestionText 'Which number is the Store application? Press Enter if it is not in the list.'
    $movedWindowBefore = $null
    if ($null -ne $movedNumber) {
        $movedWindowBefore = $publishedBefore[$movedNumber - 1]
        Wait-ForAuthor -Experiment $Experiment -StepIdentifier 'window moved to another desktop' -InstructionText (
            'Now move window ' + $movedNumber + ' to another virtual desktop: press Win+Tab, drag that window onto New desktop (or onto another desktop you have),' + "`n" +
            'then come back here: press Win+Ctrl+Left (or Win+Tab and click this desktop in the row of desktops). Leave the Store application open on this desktop.') | Out-Null
    }
    $chosenStoreWindow = $null
    if ($null -ne $storeNumber) { $chosenStoreWindow = $publishedBefore[$storeNumber - 1] }

    $surveyAfter = Invoke-WindowSurvey -Experiment $Experiment
    $results.surveyAfterOutcome = $surveyAfter.Outcome
    if ($null -eq $surveyAfter.Survey) {
        $results.skippedReason = 'The probe gave no second survey; see surveyAfterOutcome and recordedProblems.'
        return $results
    }
    $windowsAfter = @($surveyAfter.Windows)
    $programNames = @()
    foreach ($windowRecord in ($windowsBefore + $windowsAfter)) { $programNames += [string]$windowRecord.programText }
    $storeFrameRecords = Select-ProbeRecords -ProbeRecords $surveyAfter.Records -RecordKind 'storeFrame'
    foreach ($frameRecord in $storeFrameRecords) { $programNames += [string]$frameRecord.hostedProgramText }
    Select-ProgramNamesToKeep -Experiment $Experiment -ProgramNames $programNames

    $movedWindowAfter = $null
    if ($null -ne $movedWindowBefore) { $movedWindowAfter = Get-SurveyWindowByHandle -WindowRecords $windowsAfter -WindowHandle $movedWindowBefore.windowHandle }
    $results.movedWindow = Get-MovedWindowFindings -Experiment $Experiment -WindowBefore $movedWindowBefore -WindowAfter $movedWindowAfter
    $results.virtualDesktopManagerProblem = $surveyAfter.Survey.virtualDesktopManagerProblemText
    $results.virtualDesktops = Get-VirtualDesktopFacts -Experiment $Experiment -WindowRecords $windowsAfter
    $results.storeApplicationChosenByAuthor = $null -ne $chosenStoreWindow
    $results.storeApplicationFrames = Get-StoreFrameFindings -Experiment $Experiment -WindowRecords $windowsAfter -StoreFrameRecords $storeFrameRecords -ChosenStoreWindow $chosenStoreWindow
    $results.ruleAgreementBefore = Get-RuleAgreement -WindowRecords $windowsBefore
    $results.ruleAgreementAfter = Get-RuleAgreement -WindowRecords $windowsAfter

    $reasonLists = @()
    foreach ($windowRecord in $windowsAfter) { $reasonLists += , (Get-PublishingRuleReasons -WindowRecord $windowRecord) }
    $results.summary = Get-SurveySummary -Experiment $Experiment -WindowRecords $windowsAfter -ReasonLists $reasonLists
    # Only the windows the questions are about: published ones, those on
    # another desktop, and Store frames and core windows.
    $windowFindings = @()
    for ($windowIndex = 0; $windowIndex -lt $windowsAfter.Count; $windowIndex++) {
        $windowRecord = $windowsAfter[$windowIndex]
        $isStoreWindow = @('ApplicationFrameWindow', 'Windows.UI.Core.CoreWindow') -contains [string]$windowRecord.classText
        $isRecorded = ($reasonLists[$windowIndex].Count -eq 0) -or (Test-OnOtherVirtualDesktop -WindowRecord $windowRecord) -or $isStoreWindow
        if (-not $isRecorded -or $windowFindings.Count -ge $windowRecordLimit) { continue }
        $windowFindings += , (ConvertTo-WindowFinding -Experiment $Experiment -WindowRecord $windowRecord -WindowNumber ($windowIndex + 1) -Reasons $reasonLists[$windowIndex] -KeepTitle $false)
    }
    $results.windows = $windowFindings

    Show-PublishedWindows -WindowRecords $windowsAfter -IntroductionText 'After the move, the kit would publish these windows:' | Out-Null
    $results.authorCheckOfPublishedWindows = Read-AuthorAnswer -Experiment $Experiment -QuestionIdentifier 'published windows check after the move' `
        -QuestionText ('Is the window you moved in that list, marked other desktop? Is the Store application there, and named by its own program rather than ApplicationFrameHost? ' +
            'Is anything missing or extra? Describe by number and program, or type all right.')

    $runWatch = Read-YesNoAnswer -Experiment $Experiment -QuestionIdentifier 'opt in: event watch' -DefaultAnswer $true `
        -Explanation ('Next the kit watches window events for ' + $eventWatchSeconds + ' seconds while you open and close windows as it asks, ' +
            'and counts them again for the windows it would publish. Only counts and times are recorded, never titles.') -QuestionText 'Start the event watch now?'
    if ($runWatch) {
        $results.eventWatch = Invoke-RecordedStep -Experiment $Experiment -StepName 'window event watch' -StepScript { Invoke-EventWatch -Experiment $Experiment }
        $results.eventWatchNotesByAuthor = Read-AuthorAnswer -Experiment $Experiment -QuestionIdentifier 'event watch notes' `
            -QuestionText 'Did you skip any instruction during the watch, or do anything else? Describe briefly, or type none.'
    }
    else {
        $results.eventWatch = [ordered]@{ watched = $false; reason = 'not chosen' }
    }
    Write-Host 'You can move the window back to this desktop now, if you like.'
    return $results
}

# Dot sourced (by a test), the script only defines its functions; run, it
# runs the rerun.
if ($MyInvocation.InvocationName -ne '.') {
    Invoke-ProbeExperiment -ExperimentSession $ExperimentSession -ExperimentNumber '9 (rerun)' -ScriptName 'Invoke-Rerun09WindowEnumeration.ps1' `
        -ResultFileName 'rerun-09-window-enumeration.json' `
        -IntroductionLines @(
            'the rerun: another virtual desktop, a Store application, and events for published windows',
            'This surveys the windows, asks you to move one to another virtual desktop and surveys again, then watches window events while you work. It changes nothing.',
            'It takes about 8 minutes.') `
        -ExperimentBody { param([hashtable]$Experiment) Invoke-WindowEnumerationRerun -Experiment $Experiment }
}
