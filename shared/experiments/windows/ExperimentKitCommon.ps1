<#
Shared functions for the tfii Windows experiment kit, dot sourced by every
script in this folder. Nothing here changes a policy, a registry value, a
setting or a browser profile. The only things written are the results folder,
the JSON files in it and the zip made from it.

Written for Windows PowerShell 5.1 with nothing to install. Every function
works in ConstrainedLanguage mode, or records why it could not, because a
managed machine may put this kit in that mode, and that is itself a finding.
The file is plain ASCII because Windows PowerShell 5.1 reads a script without
a byte order mark in the system code page.
#>

$script:ExperimentKitVersion = '1.0.0'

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
$script:KitFileNames = @('README.md', 'ExperimentKitCommon.ps1', 'Invoke-Experiment15Policies.ps1', 'Invoke-Experiment17BrowserTabs.ps1', 'Invoke-WindowsExperiments.ps1')

# Dotted names from the kit's own vocabulary, each anchored to its whole
# shape and matched case sensitively, so a domain such as valuepattern.com,
# system.io or ControlType.contoso.com is still redacted. UI Automation:
# ControlType.TabItem, AutomationElementIdentifiers.NameProperty,
# SelectionItemPatternIdentifiers.ElementSelectedEvent, the pattern methods
# the kit calls and the classes it names. .NET: a type name in a namespace
# the kit uses, System.Object and the like, and any exception name.
$script:KitVocabularyPatterns = @(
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
       policy name, an add-on ID) gets the same redaction as a value. #>
    param([string]$ExternalName)
    if ($null -eq $script:IdentifyingValuesForNames) { $script:IdentifyingValuesForNames = @(Get-IdentifyingValueList) }
    return Protect-IdentifyingString -Text (Protect-ExternalText -Text $ExternalName) -IdentifyingValues $script:IdentifyingValuesForNames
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
    <# Replaces names, paths, account identifiers, email addresses and
       network servers in one string with placeholders. #>
    param([string]$Text, [object[]]$IdentifyingValues)
    $protectedText = $Text
    foreach ($identifyingValue in $IdentifyingValues) {
        if ($identifyingValue.IsPath) {
            $protectedText = $protectedText -ireplace [regex]::Escape($identifyingValue.Text), $identifyingValue.Placeholder
        }
        else {
            $wordPattern = '(?<![A-Za-z0-9_])' + [regex]::Escape($identifyingValue.Text) + '(?![A-Za-z0-9_])'
            $protectedText = $protectedText -ireplace $wordPattern, $identifyingValue.Placeholder
        }
    }
    # A OneDrive for Business folder carries the organisation's name.
    $protectedText = $protectedText -replace 'OneDrive - [^\\"/]+', 'OneDrive - <organisation>'
    # Domain and local account identifiers; well known ones such as S-1-1-0 stay.
    $protectedText = $protectedText -replace 'S-1-5-21-\d+-\d+-\d+(-\d+)?', '<account SID>'
    # Entra ID accounts and groups; their four numbers encode the object's identifier.
    $protectedText = $protectedText -replace 'S-1-12-1-\d+-\d+-\d+-\d+', '<account SID>'
    $protectedText = $protectedText -replace '[A-Za-z0-9._%+-]+@[A-Za-z0-9.-]+\.[A-Za-z]{2,}', '<email address>'
    $protectedText = $protectedText -replace '(?<!\\)\\\\[A-Za-z0-9][A-Za-z0-9._-]*', '\\<server>'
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
