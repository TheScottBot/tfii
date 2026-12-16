<#
Step 2 of the tfii Windows test build (T25): a guided try of tfii by hand,
once .\Start-TestBuild.ps1 has started the daemon and the window provider.

What it does:
  - asks you to set up three windows: Notepad, left as it is; an Explorer
    window, minimised; and a browser window, moved to another virtual
    desktop if you use them;
  - runs tfii providers and tfii list, and shows what they found on this
    screen;
  - for each of the three windows, asks you for a few words that should
    find it and runs tfii search with them; when they find exactly that one
    window, runs tfii focus --only-match with them and asks whether the
    window came to the front (restored, for the minimised one; with Windows
    moving to its desktop, for the one on another desktop). Words that find
    none or several are asked for again without using up one of the three
    tries each window has.

Every command is recorded with its exit code and its output, in a file in
this start's folder under attempts, with titles, context lines and other
window text kept only as their length and the kinds of characters in them.
Program names are kept only for public software, as in the experiment kit.
The words you type are kept only as their length, unless you choose to keep
them, and so is what tfii says on standard error about a search or focus
whose words are not kept, since it can repeat part of them. Names, the machine's name and paths become placeholders.

What it changes: nothing. The windows you set up are yours; tfii brings
them to the front, which is what is being tried.
#>

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version 2.0
. (Join-Path $PSScriptRoot 'TestBuildCommon.ps1')

$kitFolderPath = $script:TestBuildKitFolderPath
$kitPaths = Get-TestBuildPaths -KitFolderPath $kitFolderPath
$focusAttemptLimit = 3
$processRecordFile = Read-ProcessRecordFile -KitFolderPath $kitFolderPath
if ($null -eq $processRecordFile) {
    Write-Host 'Nothing from this kit is running. Run .\Start-TestBuild.ps1 first.' -ForegroundColor Yellow
    exit 1
}
$attempt = Get-TestBuildAttempt -KitFolderPath $kitFolderPath -AttemptName ([string]$processRecordFile['attempt'])
$attemptSession = New-TestBuildFolderSession -FolderPath $attempt.FolderPath
$experiment = Start-ExperimentRecord -ExperimentSession $attemptSession -ScriptName 'Invoke-TestBuildTry.ps1' -ResultFileName ('try-' + (Get-Date).ToString('yyyyMMdd-HHmmss') + '.json')
$sensitiveTexts = New-Object System.Collections.Generic.List[string]
$commandRecords = @()

function Invoke-RecordedTfiiCommand {
    <# Runs one tfii command, records it, and returns its result. #>
    param([string[]]$CommandArguments, [string]$QueryText, [bool]$KeepQueryText)
    $commandResult = Invoke-TfiiCommand -Experiment $experiment -KitPaths $kitPaths -CommandArguments $CommandArguments
    $script:commandRecords += , (ConvertTo-TfiiCommandRecord -CommandArguments $CommandArguments -QueryText $QueryText -KeepQueryText $KeepQueryText `
        -CommandResult $commandResult -ExperimentSession $attemptSession -SensitiveTexts $sensitiveTexts)
    if (-not $commandResult.Started) {
        Write-Host ('  tfii could not be started: ' + $commandResult.StartProblem) -ForegroundColor Yellow
    }
    elseif ($commandResult.TimedOut) {
        Write-Host ('  tfii did not end within ' + $script:CommandTimeLimitSeconds + ' seconds and was stopped.') -ForegroundColor Yellow
    }
    else {
        Write-Host ('  tfii ended with exit code ' + $commandResult.ExitCode + '.')
    }
    foreach ($errorLine in $commandResult.ErrorLines) { Write-Host ('  tfii said: ' + $errorLine) }
    return $commandResult
}

function Show-FoundThings {
    <# Lists on this screen only the Things in the CLI's machine output,
       Things and search results both, numbered, as title and application. #>
    param([string[]]$OutputLines)
    $thingNumber = 0
    foreach ($outputLine in @($OutputLines)) {
        try { $outputValue = ConvertTo-OrderedValue -ReadValue (ConvertFrom-Json -InputObject $outputLine) }
        catch { continue }
        if ($outputValue -isnot [System.Collections.IDictionary]) { continue }
        $thing = $outputValue
        if ($outputValue.Contains('thing')) { $thing = $outputValue['thing'] }
        if ($thing -isnot [System.Collections.IDictionary] -or -not $thing.Contains('details')) { continue }
        $thingNumber += 1
        $details = $thing['details']
        Write-Host ('  ' + $thingNumber + '. ' + [string]$details['title'] + '  (' + [string]$details['application']['display_name'] + ')')
    }
    if ($thingNumber -eq 0) { Write-Host '  Nothing found.' }
    return $thingNumber
}

function Read-QueryWords {
    <# Asks for the words that should find one window. They are not
       recorded here; the command's record keeps their description. #>
    param([string]$WindowLabel)
    for ($askNumber = 1; $askNumber -le $script:YesNoAttemptLimit; $askNumber += 1) {
        Write-Host ''
        Write-Host ('Type a few words that should find ' + $WindowLabel + ' and nothing else, such as a word from its title or its application''s name, or press Enter to skip it.') -ForegroundColor Cyan
        $typedLine = Read-TimedLine -Experiment $experiment -PromptText 'Words, then Enter:' -TimeLimitSeconds $script:AnswerWaitLimitSeconds
        $queryText = $typedLine.Text.Trim()
        if (-not $typedLine.Answered -or $queryText -eq '') { return '' }
        $queryRefusal = Get-QueryTextRefusal -QueryText $queryText
        if ($null -ne $queryRefusal) {
            Write-Host ('  ' + $queryRefusal)
            continue
        }
        return $queryText
    }
    return ''
}

Write-Host ''
Write-Host 'The tfii test build try' -ForegroundColor Cyan
Write-Host 'When you come back to this window to answer, click its title bar: a click inside it starts a selection, which pauses until you press a key.'
Wait-ForAuthor -Experiment $experiment -StepIdentifier 'set up the windows' -InstructionText (
    'Please set up three windows:' + [Environment]::NewLine +
    '  1. Notepad, open and not minimised, on this desktop.' + [Environment]::NewLine +
    '  2. An Explorer window (File Explorer), minimised.' + [Environment]::NewLine +
    '  3. A browser window. If you use virtual desktops, move it to another desktop: press Win+Tab, drag the window onto New desktop, then come back to this desktop with Win+Ctrl+Left. If you do not, leave it on this desktop.' + [Environment]::NewLine +
    'Then come back to this window.') | Out-Null
$browserOnOtherDesktop = Read-YesNoAnswer -Experiment $experiment -QuestionIdentifier 'browser window on another virtual desktop' -Explanation '' `
    -QuestionText 'Is the browser window on another virtual desktop?' -DefaultAnswer $false

Write-Host ''
Write-Host 'tfii providers'
$providersResult = Invoke-RecordedTfiiCommand -CommandArguments @($script:MachineOutputFlag, 'providers') -QueryText '' -KeepQueryText $false
$providerSummary = Get-ProviderSessionSummary -OutputLines $providersResult.OutputLines
$recordedProviderIds = @(@($processRecordFile['processes']) | Where-Object { $_['role'] -eq 'window provider' } | ForEach-Object { $_['processId'] })
$sessionNamesRecordedProvider = $false
foreach ($sessionProcessId in @($providerSummary.ProcessIds)) { if ($recordedProviderIds -contains $sessionProcessId) { $sessionNamesRecordedProvider = $true } }
Write-Host ('  The window provider has ' + $providerSummary.SessionCount + ' live session; it names the process start recorded: ' + $sessionNamesRecordedProvider + '.')

Write-Host ''
Write-Host 'tfii list'
$listResult = Invoke-RecordedTfiiCommand -CommandArguments @($script:MachineOutputFlag, 'list') -QueryText '' -KeepQueryText $false
$listedCount = Show-FoundThings -OutputLines $listResult.OutputLines
$listHoldsAllThree = Read-YesNoAnswer -Experiment $experiment -QuestionIdentifier 'the list holds the three windows' -Explanation '' `
    -QuestionText 'Are the Notepad, Explorer and browser windows all in that list?' -DefaultAnswer $false

$browserLabel = 'the browser window'
$browserQuestion = 'Did the browser window come to the front?'
if ($browserOnOtherDesktop) {
    $browserLabel = 'the browser window on the other desktop'
    $browserQuestion = 'Did Windows move to the other desktop, with the browser window in front?'
}
$focusTargets = @(
    @{ Key = 'ordinary'; Label = 'the Notepad window'; Question = 'Did the Notepad window come to the front?' },
    @{ Key = 'minimised'; Label = 'the minimised Explorer window'; Question = 'Did the Explorer window come to the front, restored and no longer minimised?' },
    @{ Key = 'browser'; Label = $browserLabel; Question = $browserQuestion }
)
$targetRecords = @()
foreach ($focusTarget in $focusTargets) {
    $targetRecord = [ordered]@{ target = $focusTarget.Key; tries = @() }
    # Only a run of focus counts as a try: words that find no window or
    # several are searched again without using one up, within a bound on
    # how often words are asked for.
    $focusCount = 0
    $askCount = 0
    while ($focusCount -lt $focusAttemptLimit -and $askCount -lt $script:QueryWordsAskLimit) {
        $askCount += 1
        $queryText = Read-QueryWords -WindowLabel $focusTarget.Label
        if ($queryText -eq '') {
            $targetRecord.tries += , ([ordered]@{ skipped = $true })
            break
        }
        $keepQueryText = Read-YesNoAnswer -Experiment $experiment -QuestionIdentifier ($focusTarget.Key + ': keep the words in the results') `
            -Explanation 'The words are kept only as their length unless you say yes; say yes only if they name nothing private.' `
            -QuestionText 'Keep these words in the results?' -DefaultAnswer $false
        Write-Host ''
        Write-Host 'tfii search'
        $searchResult = Invoke-RecordedTfiiCommand -CommandArguments @($script:MachineOutputFlag, 'search', $queryText) -QueryText $queryText -KeepQueryText $keepQueryText
        Show-FoundThings -OutputLines $searchResult.OutputLines | Out-Null
        $foundCount = Get-FoundThingCount -OutputLines $searchResult.OutputLines
        if ($foundCount -ne 1) {
            Write-Host ('Those words found ' + $foundCount + ' windows; tfii focus --only-match needs exactly one. Please try other words; this does not use up a try.') -ForegroundColor Yellow
            $targetRecord.tries += , ([ordered]@{ skipped = $false; focusRan = $false; searchExitCode = $searchResult.ExitCode; searchFoundCount = $foundCount })
            continue
        }
        Wait-ForAuthor -Experiment $experiment -StepIdentifier ($focusTarget.Key + ': ready to focus') -InstructionText (
            'Next, tfii focus --only-match with the same words, as soon as you press Enter. Leave this window in front; then watch ' + $focusTarget.Label + '.') | Out-Null
        $focusResult = Invoke-RecordedTfiiCommand -CommandArguments @($script:MachineOutputFlag, 'focus', $script:OnlyMatchFlag, $queryText) -QueryText $queryText -KeepQueryText $keepQueryText
        $focusCount += 1
        $cameForward = Read-YesNoAnswer -Experiment $experiment -QuestionIdentifier ($focusTarget.Key + ': came to the front') -Explanation '' `
            -QuestionText $focusTarget.Question -DefaultAnswer $false
        $targetRecord.tries += , ([ordered]@{
            skipped = $false
            focusRan = $true
            searchExitCode = $searchResult.ExitCode
            searchFoundCount = $foundCount
            focusExitCode = $focusResult.ExitCode
            cameToTheFront = $cameForward
        })
        if ($focusCount -lt $focusAttemptLimit) {
            $tryAgain = Read-YesNoAnswer -Experiment $experiment -QuestionIdentifier ($focusTarget.Key + ': try again with other words') -Explanation '' `
                -QuestionText ('Try ' + $focusTarget.Label + ' again with other words?') -DefaultAnswer $false
            if (-not $tryAgain) { break }
        }
    }
    $targetRecords += , $targetRecord
}

Read-AuthorAnswer -Experiment $experiment -QuestionIdentifier 'anything else seen' `
    -QuestionText 'Did you see anything else worth noting (a flashing taskbar button, a wrong window, a delay, a security warning)? Describe it in general terms, or press Enter.' | Out-Null

$stillRunning = [ordered]@{}
foreach ($processRecord in @($processRecordFile['processes'])) {
    $stillRunning[[string]$processRecord['role']] = ((Get-RecordedProcess -ProcessRecord $processRecord).State -eq 'running')
}

$tryFindings = [ordered]@{
    testBuildKitVersion = $script:TestBuildKitVersion
    providerSessionCount = $providerSummary.SessionCount
    providerSessionNamesRecordedProcess = $sessionNamesRecordedProvider
    listedThingCount = $listedCount
    listHoldsTheThreeWindows = $listHoldsAllThree
    browserOnOtherDesktop = $browserOnOtherDesktop
    targets = $targetRecords
    commands = $commandRecords
    stillRunningAtTheEnd = $stillRunning
}
Save-ExperimentRecord -Experiment $experiment -Findings $tryFindings
Write-Host ''
Write-Host 'The try is recorded. You can try again with .\Invoke-TestBuildTry.ps1; each try is kept.'
Write-Host 'When you have finished: .\Stop-TestBuild.ps1, then .\Save-TestBuildBundle.ps1.'
