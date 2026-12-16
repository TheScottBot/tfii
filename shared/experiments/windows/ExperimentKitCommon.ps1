<#
Shared functions for the tfii Windows experiment kit, dot sourced by every
script in this folder. Nothing here changes a policy, a registry value, a
setting or a browser profile. The only things written are the results folder,
the JSON files in it and the zip made from it, and, for experiments 9 to 13,
the probe that Get-ExperimentProbe compiles into the results folder's
probe-build folder, which Complete-ExperimentSession deletes.

Written for Windows PowerShell 5.1 with nothing to install. Every function
works in ConstrainedLanguage mode, or records why it could not, because a
managed machine may put this kit in that mode, and that is itself a finding.
The file is plain ASCII because Windows PowerShell 5.1 reads a script without
a byte order mark in the system code page.
#>

$script:ExperimentKitVersion = '1.1.0'

# Every wait for the author has a limit, so an unattended run still ends.
$script:SetupWaitLimitSeconds = 900
$script:AnswerWaitLimitSeconds = 300
$script:YesNoAttemptLimit = 3
$script:TypedAheadKeyLimit = 1000
$script:CimOperationTimeoutSeconds = 30
# How deep a recorded value is walked when placeholders are put in; deeper
# than any result this kit writes.
$script:ProtectionDepthLimit = 32
# Filled the first time an external name is redacted, then reused.
$script:IdentifyingValuesForNames = $null

# Hosts kept in recorded addresses, because they are the browser vendors' own
# and identify nobody. Every other host is replaced by a placeholder.
$script:PublicHostSuffixes = @(
    'google.com', 'googleapis.com', 'gvt1.com', 'gstatic.com',
    'microsoft.com', 'microsoftedge.com', 'msedge.net', 'live.com', 'windowsupdate.com',
    'mozilla.org', 'mozilla.net', 'mozilla.com', 'firefox.com'
)

# Dotted identifiers under these prefixes belong to the browser and system
# vendors: native messaging hosts such as com.microsoft.browsercore, and
# PowerShell module names such as Microsoft.PowerShell.Utility. They are
# never treated as the organisation's domains.
$script:VendorIdentifierPrefixes = @(
    'com.microsoft.', 'com.google.', 'org.chromium.', 'org.mozilla.', 'com.mozilla.',
    'microsoft.powershell.', 'microsoft.wsman.', 'microsoft.windows.', 'microsoft.management.'
)

# The kit's own file names, kept exactly: README.md would otherwise read as
# a domain under Moldova's top level domain.
$script:KitFileNames = @(
    'README.md', 'ExperimentKitCommon.ps1', 'Invoke-WindowsExperiments.ps1',
    'Invoke-Experiment09WindowEnumeration.ps1', 'Invoke-Experiment10BackgroundFocus.ps1', 'Invoke-Experiment11NamedPipe.ps1',
    'Invoke-Experiment12KeyboardTriggers.ps1', 'Invoke-Experiment13ScheduledTask.ps1',
    'Invoke-Experiment15Policies.ps1', 'Invoke-Experiment17BrowserTabs.ps1',
    'Invoke-Rerun09WindowEnumeration.ps1', 'Invoke-Rerun10ConsumerFocus.ps1', 'Invoke-Rerun12KeyboardTriggers.ps1',
    'Invoke-Rerun13ScheduledTaskRepetition.ps1',
    'ProbeProgram.cs', 'NativeMethods.cs', 'WindowSurvey.cs', 'WindowEventWatch.cs', 'ForegroundProbe.cs',
    'PipeProbe.cs', 'KeyboardProbe.cs', 'HeartbeatProbe.cs', 'PublishingRule.cs', 'SummonProbe.cs', 'tfii-experiment-probe.exe'
)

# The probe experiments 9 to 13 compile, with the .NET Framework compiler
# that ships with Windows, into the results folder; nothing is downloaded.
$script:ProbeCompilerPath = Join-Path $env:WINDIR 'Microsoft.NET\Framework64\v4.0.30319\csc.exe'
$script:ProbeExecutableName = 'tfii-experiment-probe.exe'
$script:ProbeBuildFolderName = 'probe-build'
$script:ProbeCompileTimeLimitSeconds = 180
$script:ProbeOutputLineLimit = 60

# Program file names recorded as they are, because they name public
# software, not the organisation. Any other program is recorded as
# <other program N> unless the author chooses to keep its name.
$script:WellKnownProgramNames = @(
    'explorer.exe', 'applicationframehost.exe', 'shellexperiencehost.exe', 'startmenuexperiencehost.exe', 'searchhost.exe', 'searchapp.exe',
    'textinputhost.exe', 'lockapp.exe', 'systemsettings.exe', 'dwm.exe', 'sihost.exe', 'ctfmon.exe', 'taskmgr.exe', 'mmc.exe', 'regedit.exe',
    'snippingtool.exe', 'screenclippinghost.exe', 'calculatorapp.exe', 'calculator.exe', 'notepad.exe', 'mspaint.exe', 'wordpad.exe', 'photos.exe',
    'microsoft.photos.exe', 'windowsterminal.exe', 'openconsole.exe', 'conhost.exe', 'cmd.exe', 'powershell.exe', 'powershell_ise.exe', 'pwsh.exe',
    'msedge.exe', 'msedgewebview2.exe', 'chrome.exe', 'firefox.exe', 'brave.exe', 'opera.exe', 'vivaldi.exe',
    'idea64.exe', 'idea.exe', 'pycharm64.exe', 'webstorm64.exe', 'rider64.exe', 'clion64.exe', 'goland64.exe', 'phpstorm64.exe', 'rubymine64.exe',
    'datagrip64.exe', 'studio64.exe', 'jetbrains-toolbox.exe', 'code.exe', 'cursor.exe', 'devenv.exe', 'notepad++.exe', 'sublime_text.exe',
    'outlook.exe', 'olk.exe', 'winword.exe', 'excel.exe', 'powerpnt.exe', 'onenote.exe', 'msaccess.exe', 'mspub.exe', 'visio.exe', 'teams.exe',
    'ms-teams.exe', 'slack.exe', 'zoom.exe', 'webexmta.exe', 'spotify.exe', 'onedrive.exe', 'acrobat.exe', 'acrord32.exe', 'mstsc.exe',
    'gitkraken.exe', 'githubdesktop.exe', 'sourcetree.exe', 'postman.exe', 'docker desktop.exe', 'obsidian.exe', 'putty.exe', 'winscp.exe',
    'keepassxc.exe', '1password.exe', 'tfii-experiment-probe.exe'
)


# Dotted names from the kit's own vocabulary, each anchored to its whole
# shape and matched case sensitively, so a domain such as valuepattern.com,
# system.io or ControlType.contoso.com is still redacted. UI Automation:
# ControlType.TabItem, AutomationElementIdentifiers.NameProperty,
# SelectionItemPatternIdentifiers.ElementSelectedEvent, the pattern methods
# the kit calls and the classes it names. .NET: a type name in a namespace
# the kit uses, System.Object and the like, and any exception name. Window
# classes: the dotted class names Windows gives its own windows, such as a
# Store application's Windows.UI.Core.CoreWindow, each label capitalised.
$script:KitVocabularyPatterns = @(
    '^(Windows\.UI|Windows\.Internal|Microsoft\.UI)(\.[A-Z][A-Za-z0-9]*[a-z][A-Za-z0-9]*)+$',
    '^ControlType\.[A-Z][A-Za-z]+$',
    '^(AutomationElementIdentifiers|[A-Z][A-Za-z]+PatternIdentifiers)\.[A-Z][A-Za-z]+(Property|Event|Pattern)$',
    '^(SelectionItemPattern\.Select|InvokePattern\.Invoke)$',
    '^(TreeScope|TreeWalker|Automation)\.[A-Z][A-Za-z]+$',
    '^System\.(Object|String|Array|Exception)$',
    '^(System\.(Management\.Automation(\.[A-Z][A-Za-z]+)*|IO|Runtime(\.InteropServices)?|Security(\.[A-Z][A-Za-z]+)*|ComponentModel|Windows\.Automation|Collections(\.Generic|\.Concurrent|\.Specialized)?|Linq\.Expressions|Net|Reflection|Text)|Microsoft\.(Win32|Security\.ApplicationId(\.[A-Z][A-Za-z]+)*|Management\.Infrastructure))\.[A-Z][A-Za-z0-9]+$',
    '^System(\.[A-Z][A-Za-z0-9]*)*\.[A-Z][A-Za-z0-9]*[a-z0-9]Exception$'
)

function New-ExperimentSession {
    <# Chooses where results go, creates the timestamped results folder and
       returns the session that every script adds its records to. #>
    $sessionStart = Get-Date
    $folderName = 'tfii-experiments-' + $sessionStart.ToString('yyyyMMdd-HHmmss')
    $session = @{
        KitVersion = $script:ExperimentKitVersion
        StartedAt = $sessionStart
        FolderName = $folderName
        OutputBasePath = $null
        OutputLocationKind = $null
        OutputLocationReason = $null
        ResultsFolderPath = $null
        ScriptRecords = @()
        Problems = @()
        WrittenFileNames = @()
        ExperimentChoices = @()
        ProbeBuild = $null
        ProbeBuildFolderPath = $null
        ProbeExecutablePath = $null
        ProbeBuildFolderRemoved = $null
        OtherProgramNames = @()
        KeptProgramNames = @()
        Rerun = $false
    }
    $candidateLocations = Get-OutputLocationCandidates -ExperimentSession $session
    foreach ($candidateLocation in $candidateLocations) {
        $candidateFolderPath = Join-Path $candidateLocation.BasePath $folderName
        try {
            New-Item -ItemType Directory -Path $candidateFolderPath -ErrorAction Stop | Out-Null
            $session.OutputBasePath = $candidateLocation.BasePath
            $session.OutputLocationKind = $candidateLocation.Kind
            $session.OutputLocationReason = $candidateLocation.Reason
            $session.ResultsFolderPath = $candidateFolderPath
            break
        }
        catch {
            $caughtError = $_
            Add-SessionProblem -ExperimentSession $session -StepName ('create the results folder in the ' + $candidateLocation.Kind) -CaughtError $caughtError
        }
    }
    if (-not $session.ResultsFolderPath) {
        throw 'The results folder could not be created on the Desktop or in the user profile; see the messages above.'
    }
    Write-Host ''
    Write-Host ('Results are being written to a new folder in your ' + $session.OutputLocationKind + ': ' + $folderName)
    return $session
}

function Get-OutputLocationCandidates {
    <# The Desktop when it is the ordinary folder in the user profile, then the
       user profile itself. A Desktop redirected to OneDrive or a network share
       is not used, so results stay on this machine until the author sends them. #>
    param([hashtable]$ExperimentSession)
    $profilePath = $env:USERPROFILE
    $ordinaryDesktopPath = Join-Path $profilePath 'Desktop'
    $candidates = @()
    $desktopPath = $null
    try {
        # The registry provider expands the stored %USERPROFILE% for us.
        $desktopPath = Get-ItemPropertyValue -Path 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Explorer\User Shell Folders' -Name 'Desktop' -ErrorAction Stop
    }
    catch {
        $caughtError = $_
        Add-SessionProblem -ExperimentSession $ExperimentSession -StepName 'read where the Desktop folder is' -CaughtError $caughtError
    }
    if ($desktopPath -and ($desktopPath.TrimEnd('\') -ieq $ordinaryDesktopPath) -and (Test-Path -LiteralPath $ordinaryDesktopPath)) {
        $candidates += @{ BasePath = $ordinaryDesktopPath; Kind = 'Desktop'; Reason = 'the Desktop is the ordinary folder in the user profile' }
        $profileReason = 'the Desktop could not be written to'
    }
    elseif ($desktopPath) {
        $profileReason = 'the Desktop is redirected away from the user profile'
    }
    else {
        $profileReason = 'the Desktop folder could not be found'
    }
    $candidates += @{ BasePath = $profilePath; Kind = 'user profile folder'; Reason = $profileReason }
    return $candidates
}

function Add-SessionProblem {
    <# Records a caught error against the session, for the manifest. #>
    param([hashtable]$ExperimentSession, [string]$StepName, $CaughtError)
    $ExperimentSession.Problems += (ConvertTo-ProblemRecord -StepName $StepName -CaughtError $CaughtError)
    Write-Host ('  Recorded a problem: ' + $StepName) -ForegroundColor Yellow
}

function ConvertTo-ProblemRecord {
    param([string]$StepName, $CaughtError)
    $problemRecord = [ordered]@{
        step = $StepName
        time = (Get-Date).ToString('o')
    }
    if ($null -ne $CaughtError -and (Test-MemberPresent -SourceObject $CaughtError -MemberName 'FullyQualifiedErrorId')) {
        $problemRecord.errorIdentifier = [string]$CaughtError.FullyQualifiedErrorId
        $problemRecord.category = [string]$CaughtError.CategoryInfo.Category
        $problemRecord.message = Protect-ExternalName -ExternalName ([string]$CaughtError.Exception.Message)
    }
    else {
        $problemRecord.message = Protect-ExternalName -ExternalName ([string]$CaughtError)
    }
    return $problemRecord
}

function Start-ExperimentRecord {
    <# Begins one script's record within the session. #>
    param([hashtable]$ExperimentSession, [string]$ScriptName, [string]$ResultFileName)
    return @{
        Session = $ExperimentSession
        ScriptName = $ScriptName
        ResultFileName = $ResultFileName
        StartedAt = Get-Date
        Problems = @()
        Answers = @()
        ConsolePollingUnavailable = $false
    }
}

function Add-ExperimentProblem {
    <# Records a caught error or a described problem in the experiment's
       results, so no failure is silent, and shows it to the author. #>
    param([hashtable]$Experiment, [string]$StepName, $CaughtError)
    $Experiment.Problems += (ConvertTo-ProblemRecord -StepName $StepName -CaughtError $CaughtError)
    Write-Host ('  Recorded as a finding, carrying on: ' + $StepName) -ForegroundColor Yellow
}

function Invoke-RecordedStep {
    <# Runs one step. A step that fails is recorded with its error and
       returns a record saying so, and the experiment carries on. #>
    param([hashtable]$Experiment, [string]$StepName, [scriptblock]$StepScript)
    Write-Host ('- ' + $StepName)
    try {
        $stepResult = & $StepScript
        return , $stepResult
    }
    catch {
        $caughtError = $_
        Add-ExperimentProblem -Experiment $Experiment -StepName $StepName -CaughtError $caughtError
        return [ordered]@{
            stepFailed = $true
            problem = (ConvertTo-ProblemRecord -StepName $StepName -CaughtError $caughtError)
        }
    }
}

function Read-TimedLine {
    <# Reads one line from the author, giving up after the time limit. Where
       the console cannot be polled (ConstrainedLanguage mode, the ISE), it
       falls back to Read-Host, which cannot be time limited, and records that. #>
    param([hashtable]$Experiment, [string]$PromptText, [int]$TimeLimitSeconds)
    if ($Experiment.ConsolePollingUnavailable) {
        return @{ Answered = $true; Text = (Read-Host -Prompt $PromptText) }
    }
    Write-Host -NoNewline ($PromptText + ' ')
    $typedText = ''
    try {
        # Keys pressed before the question appeared (an extra Enter, say)
        # would otherwise answer it; they are discarded, up to a bound.
        $discardedKeyCount = 0
        while ([Console]::KeyAvailable -and $discardedKeyCount -lt $script:TypedAheadKeyLimit) {
            [Console]::ReadKey($true) | Out-Null
            $discardedKeyCount += 1
        }
        $deadline = (Get-Date).AddSeconds($TimeLimitSeconds)
        while ((Get-Date) -lt $deadline) {
            if ([Console]::KeyAvailable) {
                $pressedKey = [Console]::ReadKey($true)
                if ($pressedKey.Key -eq 'Enter') {
                    Write-Host ''
                    return @{ Answered = $true; Text = $typedText }
                }
                if ($pressedKey.Key -eq 'Backspace') {
                    if ($typedText.Length -gt 0) {
                        $typedText = $typedText.Substring(0, $typedText.Length - 1)
                        Write-Host -NoNewline "`b `b"
                    }
                    continue
                }
                if (-not [char]::IsControl($pressedKey.KeyChar)) {
                    $typedText += $pressedKey.KeyChar
                    Write-Host -NoNewline $pressedKey.KeyChar
                }
            }
            else {
                Start-Sleep -Milliseconds 50
            }
        }
        Write-Host ''
        Write-Host ('  No answer within ' + $TimeLimitSeconds + ' seconds; carrying on.') -ForegroundColor Yellow
        return @{ Answered = $false; Text = $typedText }
    }
    catch {
        $caughtError = $_
        Add-ExperimentProblem -Experiment $Experiment -StepName 'poll the console for a timed answer; from here Read-Host is used instead, without a time limit' -CaughtError $caughtError
        $Experiment.ConsolePollingUnavailable = $true
        Write-Host ''
        $hostAnswer = Read-Host -Prompt $PromptText
        return @{ Answered = $true; Text = $typedText + $hostAnswer }
    }
}

function Read-AuthorAnswer {
    <# Asks a question that takes a free text answer and records it. #>
    param([hashtable]$Experiment, [string]$QuestionIdentifier, [string]$QuestionText)
    Write-Host ''
    Write-Host $QuestionText -ForegroundColor Cyan
    Write-Host 'Please do not type names, machine names or other identifying details.'
    $timedLine = Read-TimedLine -Experiment $Experiment -PromptText 'Answer, then Enter:' -TimeLimitSeconds $script:AnswerWaitLimitSeconds
    $Experiment.Answers += [ordered]@{
        question = $QuestionIdentifier
        answer = $timedLine.Text
        answeredWithinTimeLimit = $timedLine.Answered
        time = (Get-Date).ToString('o')
    }
    return $timedLine.Text
}

function Read-YesNoAnswer {
    <# Asks a yes or no question, explaining what a yes does. An empty answer,
       no answer in time, or no clear answer takes the stated default. #>
    param(
        [hashtable]$Experiment,
        [string]$QuestionIdentifier,
        [string]$Explanation,
        [string]$QuestionText,
        [bool]$DefaultAnswer
    )
    Write-Host ''
    if ($Explanation) {
        Write-Host $Explanation
    }
    if ($DefaultAnswer) { $choiceText = '[Y/n]' } else { $choiceText = '[y/N]' }
    $chosenAnswer = $DefaultAnswer
    $answerSource = 'default'
    for ($attemptNumber = 1; $attemptNumber -le $script:YesNoAttemptLimit; $attemptNumber++) {
        $timedLine = Read-TimedLine -Experiment $Experiment -PromptText ($QuestionText + ' ' + $choiceText) -TimeLimitSeconds $script:AnswerWaitLimitSeconds
        if (-not $timedLine.Answered) {
            $answerSource = 'default, no answer within the time limit'
            break
        }
        $trimmedAnswer = $timedLine.Text.Trim().ToLowerInvariant()
        if ($trimmedAnswer -eq '') {
            $answerSource = 'default, empty answer'
            break
        }
        if ($trimmedAnswer -eq 'y' -or $trimmedAnswer -eq 'yes') {
            $chosenAnswer = $true
            $answerSource = 'author'
            break
        }
        if ($trimmedAnswer -eq 'n' -or $trimmedAnswer -eq 'no') {
            $chosenAnswer = $false
            $answerSource = 'author'
            break
        }
        Write-Host '  Please type y or n.'
        $answerSource = 'default, no clear answer after ' + $script:YesNoAttemptLimit + ' attempts'
    }
    $Experiment.Answers += [ordered]@{
        question = $QuestionIdentifier
        answer = $chosenAnswer
        answerSource = $answerSource
        time = (Get-Date).ToString('o')
    }
    return $chosenAnswer
}

function Wait-ForAuthor {
    <# Shows an instruction and waits, within the setup limit, for Enter. #>
    param([hashtable]$Experiment, [string]$StepIdentifier, [string]$InstructionText)
    Write-Host ''
    Write-Host $InstructionText -ForegroundColor Cyan
    $timedLine = Read-TimedLine -Experiment $Experiment -PromptText 'Press Enter when ready.' -TimeLimitSeconds $script:SetupWaitLimitSeconds
    $Experiment.Answers += [ordered]@{
        question = $StepIdentifier
        answer = 'continued'
        answeredWithinTimeLimit = $timedLine.Answered
        time = (Get-Date).ToString('o')
    }
    return $timedLine.Answered
}

function Protect-ExternalName {
    <# A name read from outside the kit (a registry value or subkey name, a
       policy name, an add-on ID) or an error message gets the same
       redaction as a value, and then any absolute path left in it, one
       outside the profile, loses its folders (Protect-AbsolutePathText). #>
    param([string]$ExternalName)
    if ($null -eq $script:IdentifyingValuesForNames) { $script:IdentifyingValuesForNames = @(Get-IdentifyingValueList) }
    $protectedName = Protect-IdentifyingString -Text (Protect-ExternalText -Text $ExternalName) -IdentifyingValues $script:IdentifyingValuesForNames
    return Protect-AbsolutePathText -Text $protectedName
}

function Protect-AbsolutePathText {
    <# Replaces the folders of every drive rooted path (D:\Projects\x\tool.exe)
       and every network path (\\server\share\x) in a text, since a folder
       name outside the profile can name a person, a project or the
       organisation. A drive rooted path keeps its last part only when that
       is a file name with one of a few extensions, which says which program
       or file was meant; a network path is replaced whole. A pipe name
       (\\.\pipe\x) is not a network path and stays. Written as plain
       replacements, with no script block, so it works in ConstrainedLanguage
       mode. #>
    param([string]$Text)
    if ([string]::IsNullOrEmpty($Text)) { return $Text }
    $folderPart = '(?:[^\\/:*?"<>|\r\n]+\\)*'
    $protectedText = $Text -replace ('(?<![A-Za-z0-9])[A-Za-z]:\\' + $folderPart + '([A-Za-z0-9_.-]+\.(?:exe|dll|ps1|psm1|json|log|txt|msi|cs))(?![A-Za-z0-9_.-])'), '<path>\$1'
    $protectedText = $protectedText -replace ('(?<![A-Za-z0-9<])[A-Za-z]:\\' + $folderPart + '[^\\/:*?"<>|\s]*'), '<path>'
    $protectedText = $protectedText -replace ('(?<!\\)\\\\(?:[A-Za-z0-9<][^\\/:*?"|\s]*)\\' + $folderPart + '[^\\/:*?"<>|\s]*'), '<network path>'
    return $protectedText
}

function Add-ProtectedDictionaryEntry {
    <# Adds a value under a redacted external name. Two names that redact
       alike get a counter, so neither entry is lost. #>
    param([System.Collections.IDictionary]$Dictionary, [string]$ExternalName, $EntryValue)
    $protectedName = Protect-ExternalName -ExternalName $ExternalName
    $entryName = $protectedName
    $collisionCount = 1
    while ($Dictionary.Contains($entryName)) {
        $collisionCount += 1
        $entryName = $protectedName + ' (' + $collisionCount + ')'
    }
    $Dictionary[$entryName] = $EntryValue
}

function Get-RegistryKeyRecord {
    <# Reads one registry key's values, and optionally its subkeys whose names
       match a pattern, to a bounded depth. Reading only. #>
    param(
        [hashtable]$Experiment,
        [string]$KeyPath,
        [string]$ValueNamePattern = '.*',
        [string]$SubkeyNamePattern = $null,
        [int]$DepthLimit = 3,
        # The path as recorded, with every subkey name below the kit's own
        # starting key redacted; the real path is used only to read.
        [string]$RecordedPath = $null
    )
    if (-not $RecordedPath) { $RecordedPath = $KeyPath }
    $keyRecord = [ordered]@{ path = $RecordedPath; exists = $false }
    try {
        if (-not (Test-Path -LiteralPath $KeyPath)) {
            return $keyRecord
        }
        $keyRecord.exists = $true
        $registryKey = Get-Item -LiteralPath $KeyPath -ErrorAction Stop
        $valueNames = @($registryKey.Property)
        $recordedValueNames = @()
        foreach ($valueName in $valueNames) { $recordedValueNames += (Protect-ExternalName -ExternalName $valueName) }
        $keyRecord.valueNames = $recordedValueNames
        $recordedValues = [ordered]@{}
        foreach ($valueName in $valueNames) {
            if ($valueName -match $ValueNamePattern) {
                Add-ProtectedDictionaryEntry -Dictionary $recordedValues -ExternalName $valueName -EntryValue (ConvertTo-RecordableValue (Get-ItemPropertyValue -LiteralPath $KeyPath -Name $valueName -ErrorAction Stop))
            }
        }
        $keyRecord.values = $recordedValues
        if ($SubkeyNamePattern -and $DepthLimit -gt 0) {
            $subkeyRecords = @()
            foreach ($subkey in @(Get-ChildItem -LiteralPath $KeyPath -ErrorAction Stop)) {
                if ($subkey.PSChildName -match $SubkeyNamePattern) {
                    # Inside a matching subkey every value and subkey is relevant.
                    $subkeyRecords += Get-RegistryKeyRecord -Experiment $Experiment -KeyPath ($KeyPath + '\' + $subkey.PSChildName) -SubkeyNamePattern '.*' -DepthLimit ($DepthLimit - 1) -RecordedPath ($RecordedPath + '\' + (Protect-ExternalName -ExternalName $subkey.PSChildName))
                }
            }
            $keyRecord.subkeys = $subkeyRecords
        }
    }
    catch {
        $caughtError = $_
        Add-ExperimentProblem -Experiment $Experiment -StepName ('read the registry key ' + $RecordedPath) -CaughtError $caughtError
        $keyRecord.readFailed = $true
    }
    return $keyRecord
}

function ConvertTo-RecordableValue {
    <# Long values (a JSON policy, say) are kept up to a bound and marked as
       cut, so a result file stays readable and its size stays bounded. #>
    param($RegistryValue)
    $valueLengthLimit = 20000
    if ($RegistryValue -is [byte[]]) {
        return [ordered]@{ binaryLength = $RegistryValue.Length }
    }
    if ($RegistryValue -is [string[]]) {
        $protectedStrings = @()
        foreach ($registryString in $RegistryValue) { $protectedStrings += (Protect-ExternalText -Text $registryString) }
        return , $protectedStrings
    }
    if ($RegistryValue -is [string]) {
        $protectedValue = Protect-ExternalText -Text $RegistryValue
        if ($protectedValue.Length -gt $valueLengthLimit) {
            return [ordered]@{
                cutAtCharacters = $valueLengthLimit
                fullLength = $protectedValue.Length
                value = $protectedValue.Substring(0, $valueLengthLimit)
            }
        }
        return $protectedValue
    }
    return $RegistryValue
}

function Get-PropertyIfPresent {
    <# Reads a property that may not exist on this Windows version, without
       strict mode stopping the whole step. #>
    param($SourceObject, [string]$PropertyName)
    if ($null -eq $SourceObject) { return $null }
    if (-not (Test-MemberPresent -SourceObject $SourceObject -MemberName $PropertyName)) { return '(not present on this machine)' }
    $propertyValue = $SourceObject.$PropertyName
    if ($propertyValue -is [System.Enum]) { return [string]$propertyValue }
    return $propertyValue
}

function Test-MemberPresent {
    <# Whether an object has a property, asked through Get-Member so strict
       mode does not stop the step when it is missing. #>
    param($SourceObject, [string]$MemberName)
    return @(Get-Member -InputObject $SourceObject -Name $MemberName).Count -gt 0
}

function Get-IdentifyingValueList {
    <# The values that would identify the author, the machine or the
       organisation, longest first, so a profile path is replaced before the
       user name inside it. #>
    $identifyingValues = @()
    foreach ($pathVariable in @('OneDriveCommercial', 'OneDriveConsumer', 'OneDrive', 'USERPROFILE')) {
        $pathValue = $null
        if (Test-Path -LiteralPath ('Env:' + $pathVariable)) {
            $pathValue = (Get-Item -LiteralPath ('Env:' + $pathVariable)).Value
        }
        if ($pathValue -and $pathValue.Length -ge 4) {
            $identifyingValues += [pscustomobject]@{ Text = $pathValue; TextLength = $pathValue.Length; Placeholder = '<' + $pathVariable + ' folder>'; IsPath = $true }
        }
    }
    $logonServer = $env:LOGONSERVER
    if ($logonServer) { $logonServer = $logonServer.TrimStart('\') }
    $wordValues = @(
        @{ Text = $env:USERDOMAIN; Placeholder = '<domain>' },
        @{ Text = $env:USERDOMAIN_ROAMINGPROFILE; Placeholder = '<domain>' },
        @{ Text = $env:COMPUTERNAME; Placeholder = '<machine name>' },
        @{ Text = $logonServer; Placeholder = '<server>' },
        @{ Text = $env:USERNAME; Placeholder = '<user name>' }
    )
    $wordValues += Get-DnsDomainWordValues -DnsDomain $env:USERDNSDOMAIN
    foreach ($wordValue in $wordValues) {
        if ($wordValue.Text -and $wordValue.Text.Length -ge 2) {
            $identifyingValues += [pscustomobject]@{ Text = $wordValue.Text; TextLength = $wordValue.Text.Length; Placeholder = $wordValue.Placeholder; IsPath = $false }
        }
    }
    return @($identifyingValues | Sort-Object -Property TextLength -Descending)
}

function Get-DnsDomainWordValues {
    <# Every suffix of the DNS domain with two or more labels, so corp.org.co.uk
       also hides org.co.uk wherever it appears, and every label of four or
       more characters, which may be the organisation's name. Labels that name
       no one, such as local, are kept. #>
    param([string]$DnsDomain)
    $wordValues = @()
    if (-not $DnsDomain) { return $wordValues }
    # Words common enough that replacing them everywhere would damage the
    # results more than keeping them could identify anyone.
    $genericLabels = @(
        'local', 'corp', 'corporate', 'internal', 'intranet', 'extranet', 'home', 'office', 'group', 'global', 'cloud', 'domain',
        'company', 'enterprise', 'network', 'prod', 'production', 'staging', 'test', 'main', 'root', 'user', 'users', 'admin',
        'service', 'services', 'central', 'north', 'south', 'east', 'west', 'europe', 'emea', 'americas', 'apac', 'asia',
        'windows', 'microsoft', 'azure', 'online', 'mail', 'remote', 'public', 'private', 'secure', 'server', 'servers',
        'desktop', 'world', 'international', 'campus', 'site', 'sites', 'region', 'zone', 'hosted', 'host', 'core', 'team',
        'teams', 'shared', 'management', 'directory', 'active', 'policy', 'security', 'system', 'systems', 'device', 'devices'
    )
    $domainLabels = $DnsDomain.ToLowerInvariant().Split('.')
    for ($firstLabelIndex = 0; $firstLabelIndex -le $domainLabels.Length - 2; $firstLabelIndex++) {
        $wordValues += @{ Text = ($domainLabels[$firstLabelIndex..($domainLabels.Length - 1)] -join '.'); Placeholder = '<domain>' }
    }
    foreach ($domainLabel in $domainLabels) {
        if ($domainLabel.Length -ge 4 -and $genericLabels -notcontains $domainLabel) {
            $wordValues += @{ Text = $domainLabel; Placeholder = '<domain label>' }
        }
    }
    return $wordValues
}

function Protect-IdentifyingString {
    <# Replaces names, paths, account identifiers, short 8.3 names and
       network servers in one string with placeholders. Email addresses are
       replaced earlier, by Protect-ExternalText, which every route runs
       first. #>
    param([string]$Text, [object[]]$IdentifyingValues)
    $protectedText = $Text
    foreach ($identifyingValue in $IdentifyingValues) {
        if ($identifyingValue.IsPath) {
            $protectedText = $protectedText -ireplace [regex]::Escape($identifyingValue.Text), $identifyingValue.Placeholder
        }
        else {
            # An underscore is a boundary, so adm_jdoe and jdoe_adm are caught.
            $wordPattern = '(?<![A-Za-z0-9])' + [regex]::Escape($identifyingValue.Text) + '(?![A-Za-z0-9])'
            $protectedText = $protectedText -ireplace $wordPattern, $identifyingValue.Placeholder
        }
    }
    # A OneDrive for Business folder carries the organisation's name.
    $protectedText = $protectedText -replace 'OneDrive - [^\\"/]+', 'OneDrive - <organisation>'
    # Domain and local account identifiers; well known ones such as S-1-1-0 stay.
    $protectedText = $protectedText -replace 'S-1-5-21-\d+-\d+-\d+(-\d+)?', '<account SID>'
    # Entra ID accounts and groups; their four numbers encode the object's identifier.
    $protectedText = $protectedText -replace 'S-1-12-1-\d+-\d+-\d+-\d+', '<account SID>'
    # A short 8.3 name (JDOE-K~1) is the start of a long one, often the user's
    # folder or the organisation's, so every one is replaced.
    $protectedText = $protectedText -replace '(?<![A-Za-z0-9_~-])[A-Za-z0-9_-]{1,6}~\d{1,6}(?![0-9])', '<short name>'
    # A network server, also when its backslashes are escaped once or more,
    # as in JSON text held as a value: \\pkgsrv01\x or \\\\pkgsrv01\\x.
    $protectedText = $protectedText -replace '(?<!\\)((?:\\\\)+)[A-Za-z0-9][A-Za-z0-9._-]*', '$1<server>'
    return $protectedText
}

function Protect-RecordedValue {
    <# The last pass before a result is written, on top of the redaction each
       reading already did: every string in the record, keys and values both,
       goes through Protect-ExternalText and then the identifying patterns,
       so a route not yet found still cannot carry a name out. Placeholders
       pass through unchanged, and the kit's own keys and vocabulary have no
       domain like token, so they stay; numbers are not touched. Two keys
       that redact alike get a counter, so no entry is lost. #>
    param($RecordedValue, [object[]]$IdentifyingValues, [int]$RemainingDepth)
    if ($null -eq $RecordedValue) { return $null }
    if ($RemainingDepth -le 0) { return '<deeper values left out>' }
    if ($RecordedValue -is [string]) {
        return Protect-IdentifyingString -Text (Protect-ExternalText -Text $RecordedValue) -IdentifyingValues $IdentifyingValues
    }
    if ($RecordedValue -is [System.Collections.IDictionary]) {
        $protectedDictionary = [ordered]@{}
        # get_Keys() rather than .Keys, which a stored key named Keys hides.
        foreach ($entryKey in @($RecordedValue.get_Keys())) {
            $protectedKey = Protect-IdentifyingString -Text (Protect-ExternalText -Text ([string]$entryKey)) -IdentifyingValues $IdentifyingValues
            $entryName = $protectedKey
            $collisionCount = 1
            while ($protectedDictionary.Contains($entryName)) {
                $collisionCount += 1
                $entryName = $protectedKey + ' (' + $collisionCount + ')'
            }
            $protectedDictionary[$entryName] = Protect-RecordedValue -RecordedValue $RecordedValue[$entryKey] -IdentifyingValues $IdentifyingValues -RemainingDepth ($RemainingDepth - 1)
        }
        return $protectedDictionary
    }
    if ($RecordedValue -is [System.Collections.IEnumerable]) {
        $protectedElements = @()
        foreach ($recordedElement in $RecordedValue) {
            $protectedElements += , (Protect-RecordedValue -RecordedValue $recordedElement -IdentifyingValues $IdentifyingValues -RemainingDepth ($RemainingDepth - 1))
        }
        return , $protectedElements
    }
    return $RecordedValue
}

function Protect-ExternalText {
    <# For text read from policies and the registry, which the organisation
       wrote: every domain like token not under a browser or system vendor's
       domain is replaced, with or without a scheme or wildcard, and every
       message field is dropped, since messages are free text. File names
       such as msedge.exe are not domains and stay. #>
    param([string]$Text)
    if ([string]::IsNullOrEmpty($Text)) { return $Text }
    $protectedText = $Text -replace '(?i)"([A-Za-z_]*message[A-Za-z_]*)"\s*:\s*"(?:[^"\\]|\\.)*"', '"$1":"<message removed>"'
    # Email addresses first, whole: the domain pass below would otherwise
    # replace only the domain and leave the local part, a person's name.
    $protectedText = $protectedText -replace '[A-Za-z0-9._%+-]+@[A-Za-z0-9.-]+\.[A-Za-z]{2,}', '<email address>'
    $domainPattern = '(?i)(?<![A-Za-z0-9-])((?:[a-z0-9](?:[a-z0-9-]{0,61}[a-z0-9])?\.)+[a-z]{2,63})(?![A-Za-z0-9-])'
    $fileExtensions = @('exe', 'dll', 'json', 'ps1', 'psm1', 'psd1', 'cmd', 'bat', 'msi', 'msix', 'appx', 'txt', 'xml', 'p7b', 'cip', 'lnk', 'sys', 'js', 'html', 'htm', 'crx', 'xpi', 'cer', 'pem', 'ini', 'log', 'dat', 'inf', 'ico', 'png', 'svg', 'vbs', 'hta', 'jar', 'cpl', 'scr', 'ocx', 'mui')
    $tokensToReplace = @()
    foreach ($domainMatch in [regex]::Matches($protectedText, $domainPattern)) {
        $domainToken = $domainMatch.Groups[1].Value.ToLowerInvariant()
        $lastLabel = $domainToken.Substring($domainToken.LastIndexOf('.') + 1)
        if ($fileExtensions -contains $lastLabel) { continue }
        if (Test-VendorIdentifier -Identifier $domainToken) { continue }
        if (Test-KitVocabulary -Token $domainMatch.Groups[1].Value) { continue }
        $isVendorDomain = $false
        foreach ($publicSuffix in $script:PublicHostSuffixes) {
            if ($domainToken -eq $publicSuffix -or $domainToken.EndsWith('.' + $publicSuffix)) { $isVendorDomain = $true }
        }
        if (-not $isVendorDomain -and $tokensToReplace -notcontains $domainToken) { $tokensToReplace += $domainToken }
    }
    foreach ($domainToken in $tokensToReplace) {
        $protectedText = $protectedText -ireplace ('(?<![A-Za-z0-9-])' + [regex]::Escape($domainToken) + '(?![A-Za-z0-9-])'), '<domain>'
    }
    # A host with no dot, or an address, after a scheme names a server too:
    # pkgsrv01 in http://pkgsrv01/ext.xpi, or 10.1.2.3. Only localhost, a
    # wildcard, what was already replaced, and the browsers' own schemes
    # (an extension identifier after chrome-extension:// is public) stay.
    $browserSchemes = @('chrome-extension', 'moz-extension', 'extension', 'edge', 'chrome', 'about', 'view-source')
    $hostsToReplace = @()
    foreach ($hostMatch in [regex]::Matches($protectedText, '(?i)(?<![A-Za-z0-9+.*-])(\*|[a-z][a-z0-9+.-]*)://(\[[0-9a-f:.]+\]|[^/\s"\\:?#<>]+)')) {
        $schemeText = $hostMatch.Groups[1].Value.ToLowerInvariant()
        $hostText = $hostMatch.Groups[2].Value
        if ($browserSchemes -contains $schemeText) { continue }
        if ($hostText -ieq 'localhost' -or $hostText -match '^[*.]+$' -or $hostText.StartsWith('*.')) { continue }
        $isVendorHost = $false
        foreach ($publicSuffix in $script:PublicHostSuffixes) {
            if ($hostText -ieq $publicSuffix -or $hostText.ToLowerInvariant().EndsWith('.' + $publicSuffix)) { $isVendorHost = $true }
        }
        if (-not $isVendorHost) {
            $hostEntry = $schemeText + '://' + $hostText
            if ($hostsToReplace -notcontains $hostEntry) { $hostsToReplace += $hostEntry }
        }
    }
    foreach ($hostEntry in $hostsToReplace) {
        $schemeEnd = $hostEntry.IndexOf('://')
        $protectedText = $protectedText -ireplace ('(?<![A-Za-z0-9+.-])' + [regex]::Escape($hostEntry) + '(?=[/:"\s\\?#]|$)'), ($hostEntry.Substring(0, $schemeEnd) + '://<host>')
    }
    return $protectedText
}

function Test-VendorIdentifier {
    <# Whether a dotted token is a vendor's own identifier, not a domain. #>
    param([string]$Identifier)
    # The dot is added so Microsoft.PowerShell, matched without its
    # trailing dot, still meets the prefix microsoft.powershell.
    $lowerIdentifier = $Identifier.ToLowerInvariant() + '.'
    foreach ($vendorPrefix in $script:VendorIdentifierPrefixes) {
        if ($lowerIdentifier.StartsWith($vendorPrefix)) { return $true }
    }
    return $false
}

function Test-KitVocabulary {
    <# Whether a dotted token is one of the kit's own file names or a whole
       name from its UI Automation or .NET vocabulary. Used only by the
       domain pass; the native messaging check uses the vendor prefixes. #>
    param([string]$Token)
    foreach ($kitFileName in $script:KitFileNames) {
        if ($Token -ieq $kitFileName) { return $true }
    }
    foreach ($vocabularyPattern in $script:KitVocabularyPatterns) {
        if ($Token -cmatch $vocabularyPattern) { return $true }
    }
    return $false
}

function Protect-JsonTextWhole {
    <# The fallback when a result cannot be walked value by value (for
       example in ConstrainedLanguage mode): placeholders over the JSON text,
       including the escaped form of each path. #>
    param([string]$JsonText, [object[]]$IdentifyingValues)
    # Domains and hosts first, as the value by value pass does; over JSON
    # text this also drops every message field.
    $protectedText = Protect-ExternalText -Text $JsonText
    foreach ($identifyingValue in $IdentifyingValues) {
        if ($identifyingValue.IsPath) {
            $protectedText = $protectedText -ireplace [regex]::Escape($identifyingValue.Text.Replace('\', '\\')), $identifyingValue.Placeholder
        }
    }
    return Protect-IdentifyingString -Text $protectedText -IdentifyingValues $IdentifyingValues
}

function Write-ResultFile {
    <# Writes one object as readable JSON, with identifying text replaced,
       into the results folder, and notes the file for the zip. UTF-8 without
       a byte order mark where the language mode allows it. #>
    param([hashtable]$ExperimentSession, [string]$FileName, $ResultObject)
    $identifyingValues = @(Get-IdentifyingValueList)
    $protectedByValue = $true
    try {
        $protectedObject = Protect-RecordedValue -RecordedValue $ResultObject -IdentifyingValues $identifyingValues -RemainingDepth $script:ProtectionDepthLimit
        $jsonText = $protectedObject | ConvertTo-Json -Depth 16
    }
    catch {
        $caughtError = $_
        Add-SessionProblem -ExperimentSession $ExperimentSession -StepName ('put placeholders into ' + $FileName + ' value by value; done over the whole text instead') -CaughtError $caughtError
        $protectedByValue = $false
        $jsonText = $ResultObject | ConvertTo-Json -Depth 16
    }
    # Windows PowerShell 5.1 escapes these four characters; they are safe in
    # JSON strings and easier to read plainly.
    $jsonText = $jsonText -replace '(?<!\\)\\u003c', '<' -replace '(?<!\\)\\u003e', '>' -replace '(?<!\\)\\u0027', "'" -replace '(?<!\\)\\u0026', '&'
    if (-not $protectedByValue) {
        $jsonText = Protect-JsonTextWhole -JsonText $jsonText -IdentifyingValues $identifyingValues
    }
    $resultFilePath = Join-Path $ExperimentSession.ResultsFolderPath $FileName
    try {
        $encodingWithoutMark = New-Object System.Text.UTF8Encoding($false)
        [System.IO.File]::WriteAllText($resultFilePath, $jsonText, $encodingWithoutMark)
    }
    catch {
        $caughtError = $_
        Add-SessionProblem -ExperimentSession $ExperimentSession -StepName ('write ' + $FileName + ' without a byte order mark; written with one instead') -CaughtError $caughtError
        Set-Content -LiteralPath $resultFilePath -Value $jsonText -Encoding UTF8
    }
    if ($ExperimentSession.WrittenFileNames -notcontains $FileName) {
        $ExperimentSession.WrittenFileNames += $FileName
    }
    return $resultFilePath
}

function Save-ExperimentRecord {
    <# Writes the experiment's findings with its problems and answers, and
       adds the script to the session's manifest. #>
    param([hashtable]$Experiment, $Findings)
    $finishedAt = Get-Date
    $resultObject = [ordered]@{
        script = $Experiment.ScriptName
        kitVersion = $script:ExperimentKitVersion
        startTime = $Experiment.StartedAt.ToString('o')
        endTime = $finishedAt.ToString('o')
        findings = $Findings
        authorAnswers = $Experiment.Answers
        recordedProblems = $Experiment.Problems
    }
    Write-ResultFile -ExperimentSession $Experiment.Session -FileName $Experiment.ResultFileName -ResultObject $resultObject | Out-Null
    $Experiment.Session.ScriptRecords += [ordered]@{
        scriptName = $Experiment.ScriptName
        resultFile = $Experiment.ResultFileName
        startTime = $Experiment.StartedAt.ToString('o')
        endTime = $finishedAt.ToString('o')
        recordedProblemCount = @($Experiment.Problems).Count
    }
    Write-Host ''
    Write-Host ('Saved ' + $Experiment.ResultFileName + ' with ' + @($Experiment.Problems).Count + ' recorded problems.')
}

function Complete-ExperimentSession {
    <# Writes the manifest, compresses the results folder into one zip beside
       it, and prints the command that sends the zip to the Mac. #>
    param([hashtable]$ExperimentSession)
    Remove-ExperimentProbe -ExperimentSession $ExperimentSession
    $finishedAt = Get-Date
    $manifest = [ordered]@{
        kit = 'tfii Windows experiment kit'
        kitVersion = $ExperimentSession.KitVersion
        sessionStartTime = $ExperimentSession.StartedAt.ToString('o')
        sessionEndTime = $finishedAt.ToString('o')
        powerShellVersion = [string]$PSVersionTable.PSVersion
        powerShellEdition = [string]$PSVersionTable['PSEdition']
        languageMode = [string]$ExecutionContext.SessionState.LanguageMode
        outputLocation = $ExperimentSession.OutputLocationKind
        outputLocationReason = $ExperimentSession.OutputLocationReason
        rerun = [bool]$ExperimentSession.Rerun
        experimentChoices = $ExperimentSession.ExperimentChoices
        probeBuild = $ExperimentSession.ProbeBuild
        probeBuildFolderRemoved = $ExperimentSession.ProbeBuildFolderRemoved
        scripts = $ExperimentSession.ScriptRecords
        resultFiles = @($ExperimentSession.WrittenFileNames) + @('manifest.json')
        sessionProblems = $ExperimentSession.Problems
    }
    Write-ResultFile -ExperimentSession $ExperimentSession -FileName 'manifest.json' -ResultObject $manifest | Out-Null
    # Only the JSON files the kit wrote go into the zip, so anything else
    # left in the folder (a probe file that could not be removed) stays out.
    $archivedFilePaths = @()
    foreach ($writtenFileName in $ExperimentSession.WrittenFileNames) {
        $archivedFilePaths += (Join-Path $ExperimentSession.ResultsFolderPath $writtenFileName)
    }

    $archivePath = $null
    $archiveBases = @($ExperimentSession.OutputBasePath)
    if ($ExperimentSession.OutputBasePath -ne $env:USERPROFILE) { $archiveBases += $env:USERPROFILE }
    foreach ($archiveBase in $archiveBases) {
        $candidateArchivePath = Join-Path $archiveBase ($ExperimentSession.FolderName + '.zip')
        try {
            Compress-Archive -LiteralPath $archivedFilePaths -DestinationPath $candidateArchivePath -CompressionLevel Optimal -ErrorAction Stop
            $archivePath = $candidateArchivePath
            break
        }
        catch {
            $caughtError = $_
            Write-Host ('Could not make the zip in ' + $archiveBase + ': ' + $caughtError.Exception.Message) -ForegroundColor Yellow
        }
    }
    Write-Host ''
    if (-not $archivePath) {
        Write-Host 'The zip could not be made. The results are the .json files in this folder:' -ForegroundColor Yellow
        Write-Host $ExperimentSession.ResultsFolderPath
        Write-Host 'Delete any file in it that is not a .json file, then send the folder itself with:'
        Write-Host ('wormhole send "{0}"' -f $ExperimentSession.ResultsFolderPath)
        return
    }
    Write-Host 'Finished. You can read every result file in this folder before sending anything:'
    Write-Host ('  ' + $ExperimentSession.ResultsFolderPath)
    Write-Host 'To send the results to the Mac, run this line and read the code it shows to the Mac:'
    Write-Host ('wormhole send "{0}"' -f $archivePath)
}

function Get-CharacterScriptCategory {
    <# A coarse category for one UTF-16 unit, enough to tell which scripts a
       title uses without recording the title. #>
    param([char]$Character)
    if ([char]::IsLowSurrogate($Character)) { return $null }
    if ([char]::IsHighSurrogate($Character)) { return 'outside the basic plane (emoji, rarer scripts)' }
    if ([char]::IsWhiteSpace($Character)) { return 'space' }
    if ([char]::IsDigit($Character)) { return 'digit' }
    if ([char]::IsPunctuation($Character) -or [char]::IsSymbol($Character)) { return 'punctuation or symbol' }
    if ([char]::IsControl($Character)) { return 'control' }
    $codePoint = [int]$Character
    $scriptRanges = @(
        @{ First = 0x0041; Last = 0x024F; Name = 'Latin' },
        @{ First = 0x1E00; Last = 0x1EFF; Name = 'Latin' },
        @{ First = 0x0370; Last = 0x03FF; Name = 'Greek' },
        @{ First = 0x0400; Last = 0x052F; Name = 'Cyrillic' },
        @{ First = 0x0590; Last = 0x05FF; Name = 'Hebrew' },
        @{ First = 0x0600; Last = 0x06FF; Name = 'Arabic' },
        @{ First = 0x0900; Last = 0x097F; Name = 'Devanagari' },
        @{ First = 0x0E00; Last = 0x0E7F; Name = 'Thai' },
        @{ First = 0x3040; Last = 0x30FF; Name = 'Japanese kana' },
        @{ First = 0x3400; Last = 0x4DBF; Name = 'CJK ideographs' },
        @{ First = 0x4E00; Last = 0x9FFF; Name = 'CJK ideographs' },
        @{ First = 0xAC00; Last = 0xD7AF; Name = 'Hangul' },
        @{ First = 0xFF00; Last = 0xFFEF; Name = 'full width forms' }
    )
    foreach ($scriptRange in $scriptRanges) {
        if ($codePoint -ge $scriptRange.First -and $codePoint -le $scriptRange.Last) { return $scriptRange.Name }
    }
    return 'other letters or marks'
}

function Get-TextDescription {
    <# A text as its length and the count of each character category; the
       text itself only when the author chose to include it. #>
    param([string]$Text, [switch]$IncludeText)
    $categoryCounts = [ordered]@{}
    if ($null -eq $Text) { $Text = '' }
    for ($characterIndex = 0; $characterIndex -lt $Text.Length; $characterIndex++) {
        $categoryName = Get-CharacterScriptCategory -Character $Text[$characterIndex]
        if ($null -eq $categoryName) { continue }
        if ($null -eq $categoryCounts[$categoryName]) { $categoryCounts[$categoryName] = 1 } else { $categoryCounts[$categoryName] += 1 }
    }
    $textDescription = [ordered]@{ length = $Text.Length; characterCategories = $categoryCounts }
    if ($IncludeText) { $textDescription.text = $Text }
    return $textDescription
}

function Get-UnixMilliseconds {
    <# Milliseconds since 1970 in UTC, the clock the probe writes, so the
       script's prompts and the probe's records line up; of now, or of the
       time given. #>
    param([datetime]$PointInTime = (Get-Date))
    return [long](($PointInTime.ToUniversalTime() - [datetime]'1970-01-01T00:00:00').TotalMilliseconds)
}

function Show-TimedInstructions {
    <# Shows each instruction at its second while a probe watches, and
       returns when the time is up. #>
    param([int]$TotalSeconds, [object[]]$TimedInstructions)
    $startedAt = Get-Date
    $shownCount = 0
    while ($true) {
        $elapsedSeconds = ((Get-Date) - $startedAt).TotalSeconds
        if ($elapsedSeconds -ge $TotalSeconds) { break }
        while ($shownCount -lt @($TimedInstructions).Count -and $TimedInstructions[$shownCount].AtSecond -le $elapsedSeconds) {
            Write-Host ('  [' + [int]$elapsedSeconds + ' of ' + $TotalSeconds + ' s] ' + $TimedInstructions[$shownCount].Text) -ForegroundColor Cyan
            $shownCount += 1
        }
        Start-Sleep -Milliseconds 250
    }
    Write-Host '  Time is up.'
}

function Select-ValuesToKeep {
    <# Lists values on this screen only, numbered, and asks which to keep in
       the results. The recorded answer is the numbers alone. Returns the
       zero based indexes kept. #>
    param([hashtable]$Experiment, [string]$QuestionIdentifier, [string]$IntroductionText, [string[]]$ScreenLabels)
    $keptIndexes = @()
    if ($null -eq $ScreenLabels -or $ScreenLabels.Count -eq 0) { return , $keptIndexes }
    Write-Host ''
    Write-Host $IntroductionText
    for ($labelIndex = 0; $labelIndex -lt $ScreenLabels.Count; $labelIndex++) {
        Write-Host ('  ' + ($labelIndex + 1) + '. ' + $ScreenLabels[$labelIndex])
    }
    $answerText = Read-AuthorAnswer -Experiment $Experiment -QuestionIdentifier $QuestionIdentifier `
        -QuestionText 'Type the numbers to keep, separated by commas (for example 2, 5), or press Enter to keep none.'
    foreach ($numberText in @($answerText -split '[,\s]+')) {
        $chosenNumber = 0
        if ([int]::TryParse($numberText, [ref]$chosenNumber) -and $chosenNumber -ge 1 -and $chosenNumber -le $ScreenLabels.Count -and $keptIndexes -notcontains ($chosenNumber - 1)) {
            $keptIndexes += ($chosenNumber - 1)
        }
    }
    return , $keptIndexes
}

function ConvertTo-RecordedProgramName {
    <# A program's file name as recorded: public software by name, any other
       as <other program N>, numbered for the whole session, unless the
       author chose to keep its name. #>
    param([hashtable]$ExperimentSession, [string]$ProgramName)
    if ([string]::IsNullOrEmpty($ProgramName)) { return '<unreadable>' }
    $lowerName = $ProgramName.ToLowerInvariant()
    if (($script:WellKnownProgramNames -contains $lowerName) -or ($ExperimentSession.KeptProgramNames -contains $lowerName)) { return $lowerName }
    if ($ExperimentSession.OtherProgramNames -notcontains $lowerName) { $ExperimentSession.OtherProgramNames += $lowerName }
    $otherIndex = [array]::IndexOf([object[]]$ExperimentSession.OtherProgramNames, $lowerName)
    return '<other program ' + ($otherIndex + 1) + '>'
}

function Select-ProgramNamesToKeep {
    <# Offers the author the program names that are not public software, on
       this screen only, and keeps the chosen ones for the rest of the session. #>
    param([hashtable]$Experiment, [string[]]$ProgramNames)
    $otherNames = @()
    foreach ($programName in $ProgramNames) {
        if ([string]::IsNullOrEmpty($programName)) { continue }
        $lowerName = $programName.ToLowerInvariant()
        if (($script:WellKnownProgramNames -notcontains $lowerName) -and ($Experiment.Session.KeptProgramNames -notcontains $lowerName) -and ($otherNames -notcontains $lowerName)) {
            $otherNames += $lowerName
        }
    }
    $keptIndexes = Select-ValuesToKeep -Experiment $Experiment -QuestionIdentifier 'program names to keep' `
        -IntroductionText ('These programs are not on the kit''s list of public software, so they will be recorded as <other program N>. ' +
            'Keep a name only if it does not identify your employer or anything private.') -ScreenLabels $otherNames
    foreach ($keptIndex in @($keptIndexes)) { $Experiment.Session.KeptProgramNames += $otherNames[$keptIndex] }
}

function Get-PublishingRuleReasons {
    <# The reasons a publishing rule could give for leaving one window from
       the probe's survey out of the results; none means it would publish
       the window. A window on another virtual desktop is cloaked by the
       shell but is a real window, so that alone is not a reason. #>
    param([System.Collections.IDictionary]$WindowRecord)
    $reasons = @()
    if (-not $WindowRecord.visible) { $reasons += 'not visible' }
    if ($WindowRecord.child) { $reasons += 'child style' }
    if ($WindowRecord.toolWindow -and -not $WindowRecord.appWindow) { $reasons += 'tool window' }
    if ($WindowRecord.hasOwner -and -not $WindowRecord.appWindow) { $reasons += 'owned by another window' }
    if ($WindowRecord.noActivate -and -not $WindowRecord.appWindow) { $reasons += 'never activated' }
    if ([string]::IsNullOrEmpty([string]$WindowRecord.titleText)) { $reasons += 'no title' }
    if (-not $WindowRecord.minimised -and ($WindowRecord.width -le 0 -or $WindowRecord.height -le 0)) { $reasons += 'zero size' }
    if ($WindowRecord.cloakedValue -gt 0 -and -not (Test-OnOtherVirtualDesktop -WindowRecord $WindowRecord)) {
        $reasons += ('cloaked, not on another virtual desktop (cloaked value ' + $WindowRecord.cloakedValue + ')')
    }
    return , $reasons
}

function Get-WindowScreenLabel {
    <# How a window from the probe's survey is shown to the author on this
       screen: its program, its state and its title, cut to a length. It is
       never recorded. #>
    param([System.Collections.IDictionary]$WindowRecord, [int]$TitleLength)
    $titleText = [string]$WindowRecord.titleText
    if ($titleText.Length -gt $TitleLength) { $titleText = $titleText.Substring(0, $TitleLength) + '...' }
    $stateNotes = @()
    if ($WindowRecord.minimised) { $stateNotes += 'minimised' }
    if (Test-OnOtherVirtualDesktop -WindowRecord $WindowRecord) { $stateNotes += 'other desktop' }
    if ($WindowRecord.integrityText -eq 'high' -or $WindowRecord.tokenReadError -eq 5) { $stateNotes += 'elevated or unreadable' }
    $noteText = ''
    if ($stateNotes.Count -gt 0) { $noteText = ' [' + ($stateNotes -join ', ') + ']' }
    return ([string]$WindowRecord.programText + $noteText + ': ' + $titleText)
}

function Test-OnOtherVirtualDesktop {
    param([System.Collections.IDictionary]$WindowRecord)
    return ($WindowRecord.onCurrentDesktop -eq 0) -and ($WindowRecord.desktopNumber -gt 0)
}

function Test-ScheduledTaskPresent {
    <# True or false for one of the kit's probe tasks; any error other than
       not found is recorded and treated as present, so nothing unknown is
       touched. #>
    param([hashtable]$Experiment, [string]$TaskName)
    try {
        Get-ScheduledTask -TaskName $TaskName -TaskPath '\' -ErrorAction Stop | Out-Null
        return $true
    }
    catch {
        $caughtError = $_
        if ([string]$caughtError.FullyQualifiedErrorId -like 'CmdletizationQuery_NotFound*') { return $false }
        Add-ExperimentProblem -Experiment $Experiment -StepName ('look for the task ' + $TaskName) -CaughtError $caughtError
        return $true
    }
}

function Remove-KitScheduledTask {
    <# Removes one of the kit's probe tasks, checks it is gone, and records
       both in the task's facts; if it stays, tells the author how to remove it. #>
    param([hashtable]$Experiment, [string]$TaskName, [System.Collections.IDictionary]$TaskFacts)
    try {
        Unregister-ScheduledTask -TaskName $TaskName -TaskPath '\' -Confirm:$false
        $TaskFacts.removed = $true
    }
    catch {
        $caughtError = $_
        Add-ExperimentProblem -Experiment $Experiment -StepName ('remove the task ' + $TaskName) -CaughtError $caughtError
    }
    $TaskFacts.verifiedGone = -not (Test-ScheduledTaskPresent -Experiment $Experiment -TaskName $TaskName)
    if (-not $TaskFacts.verifiedGone) {
        Write-Host ('The task "' + $TaskName + '" could not be removed. Please delete it in Task Scheduler (Task Scheduler Library).') -ForegroundColor Red
    }
}

function Get-ExperimentProbe {
    <# Builds the kit's probe from the C# files in the probe folder, once per
       session, with the .NET Framework compiler that ships with Windows,
       into the results folder's probe-build folder. A file made on this
       machine carries no mark of the web. If the compiler is missing, or the
       build fails, that is recorded and the probe experiments stop cleanly.
       Returns the build's facts; the session holds the executable's path. #>
    param([hashtable]$Experiment)
    $experimentSession = $Experiment.Session
    if ($null -ne $experimentSession.ProbeBuild) { return $experimentSession.ProbeBuild }
    $buildFacts = [ordered]@{ compilerFound = $false; built = $false }
    $experimentSession.ProbeBuild = $buildFacts
    $buildFacts.compilerFound = Test-Path -LiteralPath $script:ProbeCompilerPath
    if (-not $buildFacts.compilerFound) {
        $buildFacts.reason = 'csc.exe was not found in the .NET Framework 4 folder (Framework64\v4.0.30319), so no probe could be built.'
        Write-Host ('  ' + $buildFacts.reason) -ForegroundColor Yellow
        return $buildFacts
    }
    $buildFacts.compilerVersion = [string](Get-Item -LiteralPath $script:ProbeCompilerPath).VersionInfo.FileVersion
    $sourceFiles = @(Get-ChildItem -LiteralPath (Join-Path $PSScriptRoot 'probe') -Filter '*.cs' | Sort-Object -Property Name)
    $buildFacts.sourceFiles = @($sourceFiles | ForEach-Object { $_.Name })
    $buildFolderPath = Join-Path $experimentSession.ResultsFolderPath $script:ProbeBuildFolderName
    New-Item -ItemType Directory -Path $buildFolderPath -Force | Out-Null
    $experimentSession.ProbeBuildFolderPath = $buildFolderPath
    $executablePath = Join-Path $buildFolderPath $script:ProbeExecutableName
    $argumentText = '/nologo /target:winexe /optimize+ /utf8output /out:"' + $executablePath + '"'
    foreach ($sourceFile in $sourceFiles) { $argumentText += ' "' + $sourceFile.FullName + '"' }
    Write-Host '  Building the probe with the .NET Framework compiler; this takes a few seconds.'
    $compileStartedAt = Get-Date
    $compilerRun = Start-RedirectedProgram -Experiment $Experiment -ProgramPath $script:ProbeCompilerPath -ArgumentText $argumentText -WorkingFolderPath $buildFolderPath -StepName 'start the C# compiler'
    if (-not $compilerRun.Started) {
        $buildFacts.reason = 'The compiler could not be started; see recordedProblems.'
        return $buildFacts
    }
    $compilerOutcome = Complete-RedirectedProgram -Experiment $Experiment -RunningProgram $compilerRun -TimeLimitSeconds $script:ProbeCompileTimeLimitSeconds -StepName 'compile the probe'
    $buildFacts.compileSeconds = [math]::Round(((Get-Date) - $compileStartedAt).TotalSeconds, 1)
    $buildFacts.compilerExitCode = $compilerOutcome.Outcome.exitCode
    # File names only: a source path holds the folder the kit was copied to.
    $buildFacts.compilerOutput = @($compilerOutcome.Lines | Select-Object -First $script:ProbeOutputLineLimit | ForEach-Object { $_ -replace '(?i)(?<![A-Z])[A-Z]:\\(?:[^\\\r\n:''"]*\\)*', '' })
    $buildFacts.built = ($compilerOutcome.Outcome.exitCode -eq 0) -and (Test-Path -LiteralPath $executablePath)
    if ($buildFacts.built) {
        $experimentSession.ProbeExecutablePath = $executablePath
        $buildFacts.markOfTheWeb = $null -ne (Get-Item -LiteralPath $executablePath -Stream 'Zone.Identifier' -ErrorAction SilentlyContinue)
    }
    else {
        $buildFacts.reason = 'The compiler did not produce the probe; see compilerOutput.'
        Write-Host ('  ' + $buildFacts.reason) -ForegroundColor Yellow
    }
    return $buildFacts
}

function Remove-ExperimentProbe {
    <# Deletes the probe-build folder, so no compiled program is left behind. #>
    param([hashtable]$ExperimentSession)
    $buildFolderPath = $ExperimentSession.ProbeBuildFolderPath
    if (-not $buildFolderPath) { return }
    try {
        if (Test-Path -LiteralPath $buildFolderPath) { Remove-Item -LiteralPath $buildFolderPath -Recurse -Force -ErrorAction Stop }
    }
    catch {
        $caughtError = $_
        Add-SessionProblem -ExperimentSession $ExperimentSession -StepName 'delete the probe-build folder' -CaughtError $caughtError
    }
    $ExperimentSession.ProbeBuildFolderRemoved = -not (Test-Path -LiteralPath $buildFolderPath)
    if (-not $ExperimentSession.ProbeBuildFolderRemoved) {
        Write-Host ('Please delete the folder ' + $buildFolderPath + ' yourself; it holds the compiled probe. It is never put in the zip.') -ForegroundColor Yellow
    }
}

function Start-RedirectedProgram {
    <# Starts a program with no window and its standard streams redirected,
       so its output stays in memory and nothing it prints is written to
       disk. Records a refusal to start (application control, say). #>
    param([hashtable]$Experiment, [string]$ProgramPath, [string]$ArgumentText, [string]$WorkingFolderPath, [string]$StepName, [switch]$ShareConsole)
    $startInfo = New-Object System.Diagnostics.ProcessStartInfo
    $startInfo.FileName = $ProgramPath
    $startInfo.Arguments = $ArgumentText
    $startInfo.WorkingDirectory = $WorkingFolderPath
    $startInfo.UseShellExecute = $false
    # With -ShareConsole the program shares this console, as a command typed
    # at this prompt would, which matters to what Windows lets it do with
    # the foreground (the test build kit's tfii.exe).
    $startInfo.CreateNoWindow = -not $ShareConsole
    $startInfo.RedirectStandardInput = $true
    $startInfo.RedirectStandardOutput = $true
    $startInfo.RedirectStandardError = $true
    $startInfo.StandardOutputEncoding = New-Object System.Text.UTF8Encoding($false)
    $startInfo.StandardErrorEncoding = New-Object System.Text.UTF8Encoding($false)
    $runningProgram = @{ Started = $false; Process = $null; PendingRead = $null; ErrorRead = $null; Lines = New-Object System.Collections.Generic.List[string]; StartProblem = $null }
    try {
        $runningProgram.Process = [System.Diagnostics.Process]::Start($startInfo)
        $runningProgram.Started = $true
        $runningProgram.ErrorRead = $runningProgram.Process.StandardError.ReadToEndAsync()
    }
    catch {
        $caughtError = $_
        Add-ExperimentProblem -Experiment $Experiment -StepName $StepName -CaughtError $caughtError
        $runningProgram.StartProblem = Protect-ExternalName -ExternalName $caughtError.Exception.Message
    }
    return $runningProgram
}

function Start-ProbeProcess {
    <# Starts the probe in one mode, with name=value arguments. #>
    param([hashtable]$Experiment, [string[]]$ProbeArguments)
    $argumentText = ''
    foreach ($probeArgument in $ProbeArguments) { $argumentText += ' "' + $probeArgument + '"' }
    return Start-RedirectedProgram -Experiment $Experiment -ProgramPath $Experiment.Session.ProbeExecutablePath -ArgumentText $argumentText.Trim() `
        -WorkingFolderPath $Experiment.Session.ProbeBuildFolderPath -StepName ('start the probe in mode ' + $ProbeArguments[0])
}

function Read-ProbeLine {
    <# Reads one line of a running program's output within a time limit,
       keeping an unfinished read for the next call. #>
    param([hashtable]$RunningProgram, [int]$TimeLimitMilliseconds)
    if ($null -eq $RunningProgram.PendingRead) { $RunningProgram.PendingRead = $RunningProgram.Process.StandardOutput.ReadLineAsync() }
    if (-not $RunningProgram.PendingRead.Wait([math]::Max(0, $TimeLimitMilliseconds))) { return @{ TimedOut = $true; EndOfOutput = $false; Line = $null } }
    $readLine = $RunningProgram.PendingRead.Result
    $RunningProgram.PendingRead = $null
    if ($null -eq $readLine) { return @{ TimedOut = $false; EndOfOutput = $true; Line = $null } }
    $RunningProgram.Lines.Add($readLine)
    return @{ TimedOut = $false; EndOfOutput = $false; Line = $readLine }
}

function Wait-ProbeRecord {
    <# Waits for the probe to write a record of one kind (ready, say), within
       a time limit. Returns that record, or $null. #>
    param([hashtable]$RunningProgram, [string]$RecordKind, [int]$TimeLimitSeconds)
    $deadline = (Get-Date).AddSeconds($TimeLimitSeconds)
    while ((Get-Date) -lt $deadline) {
        $lineRead = Read-ProbeLine -RunningProgram $RunningProgram -TimeLimitMilliseconds ([int]($deadline - (Get-Date)).TotalMilliseconds)
        if ($lineRead.TimedOut -or $lineRead.EndOfOutput) { return $null }
        $probeRecord = ConvertFrom-ProbeLine -ProbeLine $lineRead.Line
        if ($probeRecord.recordKind -eq $RecordKind) { return $probeRecord }
    }
    return $null
}

function Complete-RedirectedProgram {
    <# Optionally tells the program to stop (the line stop on its input, then
       closing it), reads the rest of its output within the time limit,
       stops it if it is still running then, and returns its outcome, its
       output lines and the probe records parsed from them. #>
    param([hashtable]$Experiment, [hashtable]$RunningProgram, [int]$TimeLimitSeconds, [string]$StepName, [switch]$SendStop)
    $programProcess = $RunningProgram.Process
    try {
        if ($SendStop) { $programProcess.StandardInput.WriteLine('stop') }
        $programProcess.StandardInput.Close()
    }
    catch {
        $caughtError = $_
        Add-ExperimentProblem -Experiment $Experiment -StepName ($StepName + ': close the program''s input') -CaughtError $caughtError
    }
    $deadline = (Get-Date).AddSeconds($TimeLimitSeconds)
    while ((Get-Date) -lt $deadline) {
        $lineRead = Read-ProbeLine -RunningProgram $RunningProgram -TimeLimitMilliseconds ([int]($deadline - (Get-Date)).TotalMilliseconds)
        if ($lineRead.TimedOut -or $lineRead.EndOfOutput) { break }
    }
    $outcome = [ordered]@{ exitCode = $null; stoppedAtTimeLimit = $false; standardError = @() }
    if (-not $programProcess.WaitForExit(2000)) {
        try {
            $programProcess.Kill()
            $outcome.stoppedAtTimeLimit = $true
            $programProcess.WaitForExit(5000) | Out-Null
        }
        catch {
            $caughtError = $_
            Add-ExperimentProblem -Experiment $Experiment -StepName ($StepName + ': stop the program after the time limit') -CaughtError $caughtError
        }
    }
    if ($programProcess.HasExited) { $outcome.exitCode = $programProcess.ExitCode }
    if ($RunningProgram.ErrorRead.Wait(2000)) {
        $outcome.standardError = @(($RunningProgram.ErrorRead.Result -split "`r?`n") | Where-Object { $_ } | Select-Object -First 20)
    }
    $probeRecords = @()
    foreach ($outputLine in $RunningProgram.Lines) { $probeRecords += , (ConvertFrom-ProbeLine -ProbeLine $outputLine) }
    foreach ($errorRecord in @($probeRecords | Where-Object { $_.recordKind -eq 'error' })) {
        Add-ExperimentProblem -Experiment $Experiment -StepName ($StepName + ': the probe reported ' + $errorRecord.step) -CaughtError ([string]$errorRecord.messageText)
    }
    return @{ Outcome = $outcome; Lines = @($RunningProgram.Lines); Records = $probeRecords }
}

function Invoke-ProbeOnce {
    <# Runs the probe in one mode that ends by itself, within a time limit,
       and returns its outcome and records; a probe that cannot start gives
       an outcome saying so and no records. #>
    param([hashtable]$Experiment, [string[]]$ProbeArguments, [int]$TimeLimitSeconds)
    $runningProbe = Start-ProbeProcess -Experiment $Experiment -ProbeArguments $ProbeArguments
    if (-not $runningProbe.Started) {
        return @{ Outcome = [ordered]@{ started = $false; startProblem = $runningProbe.StartProblem }; Lines = @(); Records = @() }
    }
    $probeRun = Complete-RedirectedProgram -Experiment $Experiment -RunningProgram $runningProbe -TimeLimitSeconds $TimeLimitSeconds -StepName ('probe mode ' + $ProbeArguments[0])
    $probeRun.Outcome.started = $true
    return $probeRun
}

function ConvertFrom-ProbeLine {
    <# One line of the probe's output as an ordered record: recordKind, then
       each field. A field whose name ends in Text stays a string; any other
       becomes a boolean or a whole number where it reads as one. #>
    param([string]$ProbeLine)
    $lineFields = $ProbeLine.Split("`t")
    $probeRecord = [ordered]@{ recordKind = ConvertFrom-ProbeEscapedText -EscapedText $lineFields[0] }
    for ($fieldIndex = 1; $fieldIndex -lt $lineFields.Length; $fieldIndex++) {
        $separatorIndex = $lineFields[$fieldIndex].IndexOf('=')
        if ($separatorIndex -lt 1) { continue }
        $fieldName = $lineFields[$fieldIndex].Substring(0, $separatorIndex)
        $fieldText = ConvertFrom-ProbeEscapedText -EscapedText $lineFields[$fieldIndex].Substring($separatorIndex + 1)
        if ($fieldName -clike '*Text') { $probeRecord[$fieldName] = $fieldText }
        elseif ($fieldText -ceq 'true') { $probeRecord[$fieldName] = $true }
        elseif ($fieldText -ceq 'false') { $probeRecord[$fieldName] = $false }
        elseif ($fieldText -match '^-?\d{1,18}$') { $probeRecord[$fieldName] = [long]$fieldText }
        elseif ($fieldText -eq '') { $probeRecord[$fieldName] = $null }
        else { $probeRecord[$fieldName] = $fieldText }
    }
    return $probeRecord
}

function ConvertFrom-ProbeEscapedText {
    <# Undoes the probe's escapes: a backslash before a backslash, t, r or n. #>
    param([string]$EscapedText)
    if ($EscapedText.IndexOf([char]92) -lt 0) { return $EscapedText }
    $unescaped = New-Object System.Text.StringBuilder
    for ($characterIndex = 0; $characterIndex -lt $EscapedText.Length; $characterIndex++) {
        $character = $EscapedText[$characterIndex]
        if ($character -ne [char]92 -or $characterIndex + 1 -ge $EscapedText.Length) {
            [void]$unescaped.Append($character)
            continue
        }
        $characterIndex++
        $escapedCharacter = [string]$EscapedText[$characterIndex]
        if ($escapedCharacter -ceq 't') { [void]$unescaped.Append("`t") }
        elseif ($escapedCharacter -ceq 'r') { [void]$unescaped.Append("`r") }
        elseif ($escapedCharacter -ceq 'n') { [void]$unescaped.Append("`n") }
        else { [void]$unescaped.Append($escapedCharacter) }
    }
    return $unescaped.ToString()
}

function Select-ProbeRecords {
    <# The records of one kind, always as an array. The array comes back as
       one object: assign the result before piping it, or Where-Object sees
       the whole array as a single item. #>
    param([object[]]$ProbeRecords, [string]$RecordKind)
    return , @($ProbeRecords | Where-Object { $_.recordKind -eq $RecordKind })
}

function Copy-ProbeRecord {
    <# A copy of a probe record for the results without its text fields,
       which may hold titles, SIDs or messages; the kit adds back only what
       it has redacted. #>
    param([System.Collections.IDictionary]$ProbeRecord)
    $copiedRecord = [ordered]@{}
    foreach ($fieldName in @($ProbeRecord.get_Keys())) {
        if ($fieldName -clike '*Text' -or $fieldName -eq 'recordKind') { continue }
        $copiedRecord[$fieldName] = $ProbeRecord[$fieldName]
    }
    return $copiedRecord
}

function Invoke-WindowSurvey {
    <# Runs the probe's enumeration of top level windows and returns its
       survey record, its window records, all its records (Store frames
       among them) and its outcome. #>
    param([hashtable]$Experiment)
    $surveyRun = Invoke-ProbeOnce -Experiment $Experiment -ProbeArguments @('windows') -TimeLimitSeconds 60
    $surveyRecords = Select-ProbeRecords -ProbeRecords $surveyRun.Records -RecordKind 'survey'
    return @{
        Outcome = $surveyRun.Outcome
        Records = $surveyRun.Records
        Survey = $(if ($surveyRecords.Count -gt 0) { $surveyRecords[0] } else { $null })
        Windows = (Select-ProbeRecords -ProbeRecords $surveyRun.Records -RecordKind 'window')
    }
}

function Invoke-ProbeExperiment {
    <# The frame every probe experiment shares: its own results record, a
       session of its own when run alone, the language mode check, an
       optional confirmation, the probe build, the experiment itself as one
       recorded step, the endpoint security question, and saving. #>
    param(
        [hashtable]$ExperimentSession,
        [string]$ExperimentNumber,
        [string]$ScriptName,
        [string]$ResultFileName,
        [string[]]$IntroductionLines,
        [string]$ConfirmationExplanation,
        [scriptblock]$ExperimentBody
    )
    Write-Host ''
    Write-Host ('tfii experiment ' + $ExperimentNumber + ': ' + $IntroductionLines[0]) -ForegroundColor Green
    foreach ($introductionLine in @($IntroductionLines | Select-Object -Skip 1)) { Write-Host $introductionLine }
    $isStandalone = $null -eq $ExperimentSession
    if ($isStandalone) {
        $ExperimentSession = New-ExperimentSession
        # A rerun run alone says so in its manifest, as the whole rerun does.
        $ExperimentSession.Rerun = $ExperimentNumber.EndsWith('(rerun)')
    }
    # Ctrl+C still runs the finally, so the compiled probe is never left in
    # probe-build when this experiment made its own session.
    try {
        $experiment = Start-ExperimentRecord -ExperimentSession $ExperimentSession -ScriptName $ScriptName -ResultFileName $ResultFileName
        $findings = [ordered]@{ languageMode = [string]$ExecutionContext.SessionState.LanguageMode }
        $confirmed = $true
        if ($ConfirmationExplanation) {
            $confirmed = Read-YesNoAnswer -Experiment $experiment -QuestionIdentifier ('opt in: experiment ' + $ExperimentNumber) -DefaultAnswer $false `
                -Explanation $ConfirmationExplanation -QuestionText ('Go on with experiment ' + $ExperimentNumber + '?')
        }
        if (-not $confirmed) {
            $findings.skippedReason = 'not chosen'
        }
        elseif ($findings.languageMode -ne 'FullLanguage') {
            # Starting the probe with its output kept in memory needs .NET types
            # that ConstrainedLanguage mode refuses; that is itself a finding.
            $findings.skippedReason = 'PowerShell is in ' + $findings.languageMode + ' mode, so the probe cannot be started from a script; this is a finding for experiment 15 as well.'
        }
        else {
            $findings.probeBuild = Invoke-RecordedStep -Experiment $experiment -StepName 'build the probe' -StepScript { Get-ExperimentProbe -Experiment $experiment }
            if (-not $ExperimentSession.ProbeExecutablePath) {
                $findings.skippedReason = 'The probe could not be built; see probeBuild.'
            }
            else {
                $findings.results = Invoke-RecordedStep -Experiment $experiment -StepName ('experiment ' + $ExperimentNumber) -StepScript { & $ExperimentBody $experiment }
            }
        }
        if ($confirmed) {
            Read-AuthorAnswer -Experiment $experiment -QuestionIdentifier ('endpoint security during experiment ' + $ExperimentNumber) `
                -QuestionText ('Did endpoint security or Windows show any notice, warning or block while experiment ' + $ExperimentNumber + ' ran? If so, say which product and what it said in general terms; otherwise type none.') | Out-Null
        }
        Save-ExperimentRecord -Experiment $experiment -Findings $findings
        if ($isStandalone) { Complete-ExperimentSession -ExperimentSession $ExperimentSession }
    }
    finally {
        if ($isStandalone) { Remove-ExperimentProbe -ExperimentSession $ExperimentSession }
    }
}
