<#
Shared parts of the tfii Windows test build kit (T25), dot sourced by its
four scripts. It builds on the experiment kit's ExperimentKitCommon.ps1, one
folder up, for the questions with time limits, the redaction, the result
files and the zip, so none of those is written twice (datum 0.7).

The kit's folder is the folder this file is in, with the three executables
beside it. Everything the kit writes stays inside that folder: the record of
the processes it started (processes.json) and one folder per start under
attempts, holding the two programs' standard error and the JSON records of
each step. The bundle alone writes elsewhere, the results folder and zip the
experiment kit makes on the Desktop or in the user profile.

Nothing here changes a policy, a registry value, a setting or a scheduled
task, and nothing needs administrator rights. The daemon takes no
configuration file: its configuration is built in memory until section 15
settles the file's format (products/tfiid/src/lib.rs), so the kit writes
none. The only processes it stops are the ones it recorded starting, and
only while each still has the recorded name and start time.

Written for Windows PowerShell 5.1 with nothing to install. Plain ASCII, as
the experiment kit is, because Windows PowerShell 5.1 reads a script
without a byte order mark in the system code page.
#>

. (Join-Path (Split-Path -Parent $PSScriptRoot) 'ExperimentKitCommon.ps1')

$script:TestBuildKitVersion = '1.0.0'
$script:TestBuildKitFolderPath = $PSScriptRoot

# The executables the workflow puts beside the scripts: the cargo targets'
# binary names, which their Cargo.toml files declare.
$script:DaemonExecutableName = 'tfiid.exe'
$script:ProviderExecutableName = 'tfii-provider-win32-windows.exe'
$script:CommandLineExecutableName = 'tfii.exe'
# The Windows window provider's id on the wire, as the daemon's owned
# provider table names it (products/tfiid/src/lib.rs); the kit reads the
# providers result for it, so it repeats the wire value.
$script:WindowProviderId = 'win32-windows'
$script:MachineOutputFlag = '--json'
$script:OnlyMatchFlag = '--only-match'

$script:ProcessRecordFileName = 'processes.json'
$script:BuildInformationFileName = 'build-info.json'
$script:AttemptsFolderName = 'attempts'
$script:AttemptFolderPrefix = 'attempt-'
$script:DaemonLogFileName = 'tfiid-standard-error.log'
$script:ProviderLogFileName = 'provider-standard-error.log'

# Every wait has a limit, so a program that never answers still lets the
# kit end. The daemon binds its pipe and the provider says hello within a
# second or two on an ordinary machine; the limits allow for a slow one
# and for endpoint security scanning a new executable on its first start.
$script:DaemonWaitLimitSeconds = 30
$script:ProviderSessionWaitLimitSeconds = 30
$script:PollIntervalMilliseconds = 250
# One command line call: the CLI's own timeouts (section 8) end it well
# within this; the limit catches a CLI that hangs regardless.
$script:CommandTimeLimitSeconds = 20
$script:StopWaitLimitMilliseconds = 10000
# A recorded start time and the live one are read through different calls
# and rounded differently, so they are compared within this tolerance.
$script:StartTimeToleranceMilliseconds = 1000
# The newest lines of each log kept in the bundle: far more than a try
# writes, and a bound on what a misbehaving program could fill the zip with.
$script:LogLineLimit = 2000

# Keys in the CLI's machine output whose string values are kept as they
# are: identifiers, kinds, states and the fixed reasons and details the
# daemon and providers send. Every other string, a title, a context line,
# a metadata value or anything not yet known, is kept only as its
# description (length and kinds of characters), so a window's title never
# reaches a result file.
$script:KeptOutputKeys = @(
    'id', 'parent', 'provider', 'provider_id', 'kind', 'state', 'reason', 'detail', 'result', 'role',
    'instance_label', 'continuity', 'source', 'symbol_name', 'method', 'event', 'category'
)
# Metadata entries whose values are kept, as the Windows window provider
# names them (products/provider-win32-windows/src/provider_values.rs):
# whether a window is minimised, a fixed yes or no.
$script:KeptMetadataNames = @('minimised')
# How many times the try asks for words for one window, whether or not the
# search found exactly one, so the try always ends.
$script:QueryWordsAskLimit = 6

function Get-TestBuildPaths {
    <# Every path the kit uses, each inside the kit's folder. #>
    param([string]$KitFolderPath)
    return @{
        KitFolderPath = $KitFolderPath
        ProcessRecordFilePath = Join-Path $KitFolderPath $script:ProcessRecordFileName
        BuildInformationFilePath = Join-Path $KitFolderPath $script:BuildInformationFileName
        AttemptsFolderPath = Join-Path $KitFolderPath $script:AttemptsFolderName
        DaemonExecutablePath = Join-Path $KitFolderPath $script:DaemonExecutableName
        ProviderExecutablePath = Join-Path $KitFolderPath $script:ProviderExecutableName
        CommandLineExecutablePath = Join-Path $KitFolderPath $script:CommandLineExecutableName
        # The real programs take no arguments; a test puts stand ins here.
        DaemonArguments = @()
        ProviderArguments = @()
    }
}

function Test-PathInsideFolder {
    <# Whether a path, once made absolute and its .. parts resolved, lies
       inside a folder, so a write can be refused before it happens. #>
    param([string]$CandidatePath, [string]$FolderPath)
    $separator = [string][System.IO.Path]::DirectorySeparatorChar
    $fullFolderPath = [System.IO.Path]::GetFullPath($FolderPath).TrimEnd('\', '/') + $separator
    $fullCandidatePath = [System.IO.Path]::GetFullPath($CandidatePath)
    return $fullCandidatePath.StartsWith($fullFolderPath, [System.StringComparison]::OrdinalIgnoreCase)
}

function New-TestBuildFolderSession {
    <# A session whose results folder is one of the kit's own folders, so
       Write-ResultFile, with its last redaction pass, writes the kit's
       records too, and Start-ExperimentRecord can ask questions into it. #>
    param([string]$FolderPath)
    return @{
        ResultsFolderPath = $FolderPath
        WrittenFileNames = @()
        Problems = @()
        ScriptRecords = @()
        OtherProgramNames = @()
        KeptProgramNames = @()
    }
}

function Get-TestBuildAttempt {
    <# The paths of one start's folder. #>
    param([string]$KitFolderPath, [string]$AttemptName)
    $attemptFolderPath = Join-Path (Get-TestBuildPaths -KitFolderPath $KitFolderPath).AttemptsFolderPath $AttemptName
    return @{
        Name = $AttemptName
        FolderPath = $attemptFolderPath
        DaemonLogPath = Join-Path $attemptFolderPath $script:DaemonLogFileName
        ProviderLogPath = Join-Path $attemptFolderPath $script:ProviderLogFileName
    }
}

function Get-TestBuildAttemptNames {
    <# The names of every start's folder, oldest first. #>
    param([string]$KitFolderPath)
    $attemptsFolderPath = (Get-TestBuildPaths -KitFolderPath $KitFolderPath).AttemptsFolderPath
    # Callers wrap the result in @(), as none, one or several names come back.
    if (-not (Test-Path -LiteralPath $attemptsFolderPath)) { return }
    $attemptFolders = @(Get-ChildItem -LiteralPath $attemptsFolderPath -Directory | Where-Object { $_.Name.StartsWith($script:AttemptFolderPrefix) } | Sort-Object -Property Name)
    return @($attemptFolders | ForEach-Object { $_.Name })
}

function ConvertTo-OrderedValue {
    <# A value read with ConvertFrom-Json as ordered dictionaries and arrays,
       which the last redaction pass walks; it passes an object of another
       type through untouched, so nothing read back may stay one. #>
    param($ReadValue)
    if ($null -eq $ReadValue) { return $null }
    if ($ReadValue -is [System.Management.Automation.PSCustomObject]) {
        $orderedValue = [ordered]@{}
        foreach ($readProperty in $ReadValue.PSObject.Properties) {
            $orderedValue[$readProperty.Name] = ConvertTo-OrderedValue -ReadValue $readProperty.Value
        }
        return $orderedValue
    }
    if ($ReadValue -is [string]) { return $ReadValue }
    if ($ReadValue -is [System.Collections.IEnumerable]) {
        $orderedElements = @()
        foreach ($readElement in $ReadValue) { $orderedElements += , (ConvertTo-OrderedValue -ReadValue $readElement) }
        return , $orderedElements
    }
    return $ReadValue
}

function Read-TestBuildJsonFile {
    <# One JSON file of the kit's, as ordered values, or $null if absent. #>
    param([string]$JsonFilePath)
    if (-not (Test-Path -LiteralPath $JsonFilePath -PathType Leaf)) { return $null }
    $jsonText = Get-Content -LiteralPath $JsonFilePath -Raw -Encoding UTF8
    return ConvertTo-OrderedValue -ReadValue (ConvertFrom-Json -InputObject $jsonText)
}

function New-ProcessRecord {
    <# What the kit records about a process it started: enough to tell it
       apart later from another process given the same id. #>
    param([string]$Role, [System.Diagnostics.Process]$StartedProgram, [string]$ProgramPath)
    # The name is taken from the file, as Get-Process names it, rather than
    # from the process, which no longer has one if it has already ended.
    return [ordered]@{
        role = $Role
        processId = $StartedProgram.Id
        processName = [System.IO.Path]::GetFileNameWithoutExtension($ProgramPath)
        startTimeUnixMilliseconds = Get-UnixMilliseconds -PointInTime $StartedProgram.StartTime
    }
}

function Write-ProcessRecordFile {
    <# Records the processes started, in the order they were started, in
       processes.json in the kit's folder. #>
    param([string]$KitFolderPath, [string]$AttemptName, [object[]]$ProcessRecords)
    $kitSession = New-TestBuildFolderSession -FolderPath $KitFolderPath
    $recordFile = [ordered]@{
        kit = 'tfii Windows test build'
        testBuildKitVersion = $script:TestBuildKitVersion
        attempt = $AttemptName
        processes = @($ProcessRecords)
    }
    return Write-ResultFile -ExperimentSession $kitSession -FileName $script:ProcessRecordFileName -ResultObject $recordFile
}

function Read-ProcessRecordFile {
    <# The record start wrote, or $null when nothing is recorded. #>
    param([string]$KitFolderPath)
    return Read-TestBuildJsonFile -JsonFilePath (Get-TestBuildPaths -KitFolderPath $KitFolderPath).ProcessRecordFilePath
}

function Get-RecordedProcess {
    <# Whether the process a record names is still running (State
       running, with the process), has ended (ended), or has ended and its
       id has since gone to another program, one with another name or start
       time (foreign), which is never touched. #>
    param([System.Collections.IDictionary]$ProcessRecord)
    $liveProcess = Get-Process -Id ([int]$ProcessRecord['processId']) -ErrorAction SilentlyContinue
    if ($null -eq $liveProcess) { return @{ State = 'ended'; Process = $null } }
    try {
        # A process that has exited can still be listed while another
        # handle to it is open; it has ended all the same.
        if ($liveProcess.HasExited) { return @{ State = 'ended'; Process = $null } }
        $liveStartTime = Get-UnixMilliseconds -PointInTime $liveProcess.StartTime
        $sameName = $liveProcess.ProcessName -ieq [string]$ProcessRecord['processName']
        $sameStart = [math]::Abs($liveStartTime - [long]$ProcessRecord['startTimeUnixMilliseconds']) -le $script:StartTimeToleranceMilliseconds
    }
    catch {
        # Another user's process does not show its start time; it is not ours.
        return @{ State = 'foreign'; Process = $null }
    }
    if ($sameName -and $sameStart) { return @{ State = 'running'; Process = $liveProcess } }
    return @{ State = 'foreign'; Process = $null }
}

# How the kit stops one of its processes. A test passes an action that does
# nothing, to see what stop does with a process that will not end.
$script:StopProgramAction = { param($TargetProcessId) Stop-Process -Id $TargetProcessId -Force -ErrorAction Stop }

function Stop-RecordedProcesses {
    <# Stops exactly the recorded processes that are still the ones the kit
       started, the last started first, waits for each to end, and returns
       what happened to each. Nothing else is stopped. #>
    param([object[]]$ProcessRecords, [scriptblock]$StopAction = $script:StopProgramAction)
    $stopOutcomes = @()
    for ($recordIndex = @($ProcessRecords).Count - 1; $recordIndex -ge 0; $recordIndex -= 1) {
        $processRecord = @($ProcessRecords)[$recordIndex]
        $stopOutcome = [ordered]@{
            role = [string]$processRecord['role']
            processId = $processRecord['processId']
            outcome = $null
            confirmedEnded = $false
            problem = $null
        }
        $recordedProcess = Get-RecordedProcess -ProcessRecord $processRecord
        if ($recordedProcess.State -eq 'ended') {
            $stopOutcome.outcome = 'had already ended'
            $stopOutcome.confirmedEnded = $true
        }
        elseif ($recordedProcess.State -eq 'foreign') {
            $stopOutcome.outcome = 'had already ended; its id now belongs to another program, which was left alone'
            $stopOutcome.confirmedEnded = $true
        }
        else {
            try {
                & $StopAction $recordedProcess.Process.Id
                $recordedProcess.Process.WaitForExit($script:StopWaitLimitMilliseconds) | Out-Null
            }
            catch {
                $stopOutcome.problem = Protect-ExternalName -ExternalName ([string]$_.Exception.Message)
            }
            $stopOutcome.confirmedEnded = ((Get-RecordedProcess -ProcessRecord $processRecord).State -ne 'running')
            if ($stopOutcome.confirmedEnded) { $stopOutcome.outcome = 'stopped' } else { $stopOutcome.outcome = 'still running after the stop' }
        }
        $stopOutcomes += , $stopOutcome
    }
    return , $stopOutcomes
}

function Start-BackgroundProgram {
    <# Starts a program with no window, its standard error going to a log
       file inside the kit's folder, and returns the process. The program
       outlives the script that started it. #>
    param([string]$ProgramPath, [string[]]$ArgumentList, [string]$WorkingFolderPath, [string]$LogPath)
    if (-not (Test-PathInsideFolder -CandidatePath $LogPath -FolderPath $WorkingFolderPath)) {
        throw ('a log must lie inside the kit''s folder: ' + $LogPath)
    }
    # Start-Process refuses an empty argument list, so a program started
    # without arguments takes the second form.
    if ($null -ne $ArgumentList -and $ArgumentList.Count -gt 0) {
        return Start-Process -FilePath $ProgramPath -ArgumentList $ArgumentList -WorkingDirectory $WorkingFolderPath -WindowStyle Hidden -RedirectStandardError $LogPath -PassThru
    }
    return Start-Process -FilePath $ProgramPath -WorkingDirectory $WorkingFolderPath -WindowStyle Hidden -RedirectStandardError $LogPath -PassThru
}

function ConvertTo-QuotedArgument {
    <# One argument quoted as the Microsoft C runtime reads a command line,
       which Rust's standard library follows: backslashes are literal
       except before a quotation mark, where they are doubled. #>
    param([string]$ArgumentText)
    if ($ArgumentText.Length -gt 0 -and $ArgumentText -notmatch '[\s"]') { return $ArgumentText }
    $quotedText = '"'
    $backslashCount = 0
    foreach ($character in $ArgumentText.ToCharArray()) {
        if ($character -eq [char]92) {
            $backslashCount += 1
            continue
        }
        if ($character -eq [char]34) { $quotedText += ('\' * ($backslashCount * 2 + 1)) + '"' }
        else { $quotedText += ('\' * $backslashCount) + $character }
        $backslashCount = 0
    }
    return $quotedText + ('\' * ($backslashCount * 2)) + '"'
}

function Invoke-TfiiCommand {
    <# Runs the command line client once through the experiment kit's
       Start-RedirectedProgram and Complete-RedirectedProgram, within a time
       limit after which it is stopped, sharing this console as a command
       typed here would, and returns its exit code and output lines. The
       step names hold the command's name only, never its query text. #>
    param([hashtable]$Experiment, [hashtable]$KitPaths, [string[]]$CommandArguments)
    $commandName = @(@($CommandArguments) | Where-Object { -not $_.StartsWith('-') } | Select-Object -First 1) -join ''
    $argumentText = (@($CommandArguments) | ForEach-Object { ConvertTo-QuotedArgument -ArgumentText $_ }) -join ' '
    $startedAt = Get-Date
    $runningCommand = Start-RedirectedProgram -Experiment $Experiment -ProgramPath $KitPaths.CommandLineExecutablePath -ArgumentText $argumentText `
        -WorkingFolderPath $KitPaths.KitFolderPath -StepName ('start tfii ' + $commandName) -ShareConsole
    if (-not $runningCommand.Started) {
        return @{ Started = $false; StartProblem = $runningCommand.StartProblem; ProcessId = $null; ExitCode = $null; TimedOut = $false; OutputLines = @(); ErrorLines = @(); DurationMilliseconds = $null }
    }
    $commandProcessId = $runningCommand.Process.Id
    $completedCommand = Complete-RedirectedProgram -Experiment $Experiment -RunningProgram $runningCommand -TimeLimitSeconds $script:CommandTimeLimitSeconds -StepName ('tfii ' + $commandName)
    return @{
        Started = $true
        StartProblem = $null
        ProcessId = $commandProcessId
        ExitCode = $completedCommand.Outcome.exitCode
        TimedOut = [bool]$completedCommand.Outcome.stoppedAtTimeLimit
        OutputLines = @($completedCommand.Lines | Where-Object { $_ })
        ErrorLines = @($completedCommand.Outcome.standardError)
        DurationMilliseconds = [long]((Get-Date) - $startedAt).TotalMilliseconds
    }
}

function Get-ProviderSessionSummary {
    <# From the lines of `tfii --json providers`, the window provider's live
       sessions and the process ids they carry. #>
    param([string[]]$OutputLines)
    $sessionSummary = @{ SessionCount = 0; ProcessIds = @() }
    foreach ($outputLine in @($OutputLines)) {
        try { $providerSummary = ConvertTo-OrderedValue -ReadValue (ConvertFrom-Json -InputObject $outputLine) }
        catch { continue }
        if ($providerSummary -isnot [System.Collections.IDictionary]) { continue }
        if ([string]$providerSummary['provider_id'] -ne $script:WindowProviderId) { continue }
        foreach ($providerSession in @($providerSummary['sessions'])) {
            if ($providerSession -isnot [System.Collections.IDictionary]) { continue }
            $sessionSummary.SessionCount += 1
            if ($providerSession.Contains('process_id')) { $sessionSummary.ProcessIds += $providerSession['process_id'] }
        }
    }
    return $sessionSummary
}

function Get-FoundThingCount {
    <# How many Things or search results the CLI's machine output holds. #>
    param([string[]]$OutputLines)
    $foundCount = 0
    foreach ($outputLine in @($OutputLines)) {
        try { $outputValue = ConvertTo-OrderedValue -ReadValue (ConvertFrom-Json -InputObject $outputLine) }
        catch { continue }
        if ($outputValue -isnot [System.Collections.IDictionary]) { continue }
        if ($outputValue.Contains('details') -or $outputValue.Contains('thing')) { $foundCount += 1 }
    }
    return $foundCount
}

function Get-QueryTextRefusal {
    <# Why words typed for a search cannot be used, or $null. A leading
       hyphen would be read by tfii as a flag, not as query text. #>
    param([string]$QueryText)
    if ($QueryText.StartsWith('-')) { return 'Please start with a letter or a digit: a leading hyphen is read as an option.' }
    return $null
}

function Protect-TfiiOutputValue {
    <# One value of the CLI's machine output as it may be recorded: the
       kept keys' strings as they are, a program's file name as the
       experiment kit records program names, the application's display name
       only beside a public program's file name, a metadata value only for
       the kept metadata names, and every other string, titles and window
       titles in the anchors and context lines among them, as its
       description alone. Each string replaced is added to the list of texts
       to scrub from the CLI's error lines too. #>
    param($OutputValue, [hashtable]$ExperimentSession, [System.Collections.Generic.List[string]]$SensitiveTexts, [string]$KeyName)
    if ($null -eq $OutputValue) { return $null }
    if ($OutputValue -is [System.Collections.IDictionary]) {
        $protectedDictionary = [ordered]@{}
        $recordedProgramName = $null
        if ($OutputValue.Contains('bundle_identifier')) {
            $recordedProgramName = ConvertTo-RecordedProgramName -ExperimentSession $ExperimentSession -ProgramName ([string]$OutputValue['bundle_identifier'])
        }
        $isMetadataEntry = $OutputValue.Contains('name') -and $OutputValue.Contains('value')
        foreach ($entryKey in @($OutputValue.get_Keys())) {
            $entryValue = $OutputValue[$entryKey]
            if ($null -ne $recordedProgramName -and $entryKey -eq 'bundle_identifier') {
                $protectedDictionary[$entryKey] = $recordedProgramName
            }
            elseif ($null -ne $recordedProgramName -and $entryKey -eq 'display_name' -and $recordedProgramName.StartsWith('<')) {
                $protectedDictionary[$entryKey] = $recordedProgramName
                if ($entryValue -is [string]) { $SensitiveTexts.Add($entryValue) }
            }
            elseif ($null -ne $recordedProgramName -and $entryKey -eq 'display_name') {
                $protectedDictionary[$entryKey] = $entryValue
            }
            elseif ($entryKey -eq 'display_name' -and $OutputValue.Contains('provider_id')) {
                # A provider's own name, from the daemon's table.
                $protectedDictionary[$entryKey] = $entryValue
            }
            elseif ($isMetadataEntry -and $entryKey -eq 'name') {
                $protectedDictionary[$entryKey] = $entryValue
            }
            elseif ($isMetadataEntry -and $entryKey -eq 'value' -and $script:KeptMetadataNames -contains [string]$OutputValue['name']) {
                $protectedDictionary[$entryKey] = $entryValue
            }
            else {
                $protectedDictionary[$entryKey] = Protect-TfiiOutputValue -OutputValue $entryValue -ExperimentSession $ExperimentSession -SensitiveTexts $SensitiveTexts -KeyName ([string]$entryKey)
            }
        }
        return $protectedDictionary
    }
    if ($OutputValue -is [string]) {
        if ($script:KeptOutputKeys -contains $KeyName) { return $OutputValue }
        $SensitiveTexts.Add($OutputValue)
        return Get-TextDescription -Text $OutputValue
    }
    if ($OutputValue -is [System.Collections.IEnumerable]) {
        $protectedElements = @()
        foreach ($outputElement in $OutputValue) {
            $protectedElements += , (Protect-TfiiOutputValue -OutputValue $outputElement -ExperimentSession $ExperimentSession -SensitiveTexts $SensitiveTexts -KeyName $KeyName)
        }
        return , $protectedElements
    }
    return $OutputValue
}

function Protect-TfiiOutputLines {
    <# Every output line as a protected value; a line that is not JSON is
       recorded as its description. #>
    param([string[]]$OutputLines, [hashtable]$ExperimentSession, [System.Collections.Generic.List[string]]$SensitiveTexts)
    $protectedLines = @()
    foreach ($outputLine in @($OutputLines)) {
        $parsedLine = $null
        try { $parsedLine = ConvertTo-OrderedValue -ReadValue (ConvertFrom-Json -InputObject $outputLine) }
        catch { $parsedLine = $null }
        if ($null -eq $parsedLine) {
            $SensitiveTexts.Add($outputLine)
            $protectedLines += , (Get-TextDescription -Text $outputLine)
        }
        else {
            $protectedLines += , (Protect-TfiiOutputValue -OutputValue $parsedLine -ExperimentSession $ExperimentSession -SensitiveTexts $SensitiveTexts -KeyName '')
        }
    }
    return , $protectedLines
}

function Protect-CommandErrorLine {
    <# One line of the CLI's standard error, for a command with no unkept
       query text, with every title and other text already replaced in its
       output replaced here as well, longest first, so a shorter text inside
       a longer one is not left. #>
    param([string]$ErrorLine, [System.Collections.Generic.List[string]]$SensitiveTexts)
    $protectedLine = $ErrorLine
    $textsLongestFirst = @($SensitiveTexts | Where-Object { $_ -and $_.Length -ge 3 } | Select-Object -Unique | Sort-Object -Property Length -Descending)
    foreach ($sensitiveText in $textsLongestFirst) {
        $protectedLine = $protectedLine -ireplace [regex]::Escape($sensitiveText), '<text from a window or query>'
    }
    return $protectedLine
}

function ConvertTo-TfiiCommandRecord {
    <# A run of the CLI as it is recorded: the command with its query text
       shown as a placeholder unless the author chose to keep it, the exit
       code, the protected output and the error lines. When a query is not
       kept, its error lines are kept only as descriptions: the daemon
       echoes parts of the query back (the field before a colon, in
       "Budget is not a filter field"), in pieces no scrub can be sure to
       find. #>
    param(
        [string[]]$CommandArguments,
        [string]$QueryText,
        [bool]$KeepQueryText,
        [hashtable]$CommandResult,
        [hashtable]$ExperimentSession,
        [System.Collections.Generic.List[string]]$SensitiveTexts
    )
    $queryHidden = [bool]$QueryText -and -not $KeepQueryText
    if ($queryHidden) { $SensitiveTexts.Add($QueryText) }
    $shownArguments = @()
    foreach ($commandArgument in @($CommandArguments)) {
        if ($queryHidden -and $commandArgument -ceq $QueryText) { $shownArguments += '<query text>' }
        else { $shownArguments += $commandArgument }
    }
    $commandRecord = [ordered]@{
        command = 'tfii ' + ($shownArguments -join ' ')
        started = $CommandResult.Started
        startProblem = $CommandResult.StartProblem
        exitCode = $CommandResult.ExitCode
        timedOut = $CommandResult.TimedOut
        durationMilliseconds = $CommandResult.DurationMilliseconds
    }
    if ($queryHidden) { $commandRecord.queryText = Get-TextDescription -Text $QueryText }
    $commandRecord.output = Protect-TfiiOutputLines -OutputLines $CommandResult.OutputLines -ExperimentSession $ExperimentSession -SensitiveTexts $SensitiveTexts
    $recordedErrorLines = @()
    foreach ($errorLine in @($CommandResult.ErrorLines)) {
        if ($queryHidden) { $recordedErrorLines += , (Get-TextDescription -Text $errorLine) }
        else { $recordedErrorLines += (Protect-CommandErrorLine -ErrorLine $errorLine -SensitiveTexts $SensitiveTexts) }
    }
    $commandRecord.standardError = $recordedErrorLines
    return $commandRecord
}

function Stop-StartedPrograms {
    <# Stops, the last started first, every program this start started, by
       the process objects Start-Process returned, so a failed start leaves
       nothing running, whether or not it was recorded. Then removes
       processes.json if every one has ended. Returns what happened. #>
    param([object[]]$StartedPrograms, [string]$ProcessRecordFilePath)
    $cleanupOutcomes = @()
    for ($programIndex = @($StartedPrograms).Count - 1; $programIndex -ge 0; $programIndex -= 1) {
        $startedProgram = @($StartedPrograms)[$programIndex]
        $cleanupOutcome = [ordered]@{ role = $startedProgram.Role; processId = $startedProgram.Program.Id; outcome = $null; problem = $null }
        try {
            if ($startedProgram.Program.HasExited) { $cleanupOutcome.outcome = 'had already ended' }
            else {
                $startedProgram.Program.Kill()
                $startedProgram.Program.WaitForExit($script:StopWaitLimitMilliseconds) | Out-Null
                if ($startedProgram.Program.HasExited) { $cleanupOutcome.outcome = 'stopped' } else { $cleanupOutcome.outcome = 'still running after the stop' }
            }
        }
        catch {
            $cleanupOutcome.outcome = 'could not be stopped'
            $cleanupOutcome.problem = Protect-ExternalName -ExternalName ([string]$_.Exception.Message)
        }
        $cleanupOutcomes += , $cleanupOutcome
    }
    $allEnded = @($cleanupOutcomes | Where-Object { $_['outcome'] -ne 'stopped' -and $_['outcome'] -ne 'had already ended' }).Count -eq 0
    if ($allEnded -and (Test-Path -LiteralPath $ProcessRecordFilePath -PathType Leaf)) { Remove-Item -LiteralPath $ProcessRecordFilePath }
    return @{ AllEnded = $allEnded; Outcomes = $cleanupOutcomes }
}

function Wait-ForDaemonAnswer {
    <# Asks the daemon for its providers until it answers, it ends, or the
       limit passes; returns how the wait ended and the last answer. #>
    param([hashtable]$Experiment, [hashtable]$KitPaths, [scriptblock]$ProvidersQuery, [System.Diagnostics.Process]$DaemonProgram)
    $waitStartedAt = Get-Date
    $deadline = $waitStartedAt.AddSeconds($script:DaemonWaitLimitSeconds)
    $askCount = 0
    $lastAnswer = $null
    $reason = 'no answer within the limit'
    while ((Get-Date) -lt $deadline) {
        if ($DaemonProgram.HasExited) { $reason = 'tfiid ended'; break }
        $askCount += 1
        $lastAnswer = & $ProvidersQuery $Experiment $KitPaths
        if (-not $lastAnswer.Started) { $reason = 'tfii.exe could not be started'; break }
        if ($lastAnswer.ExitCode -eq 0) { $reason = $null; break }
        Start-Sleep -Milliseconds $script:PollIntervalMilliseconds
    }
    return @{ Answered = ($null -eq $reason); Reason = $reason; AskCount = $askCount; LastAnswer = $lastAnswer; WaitedMilliseconds = [long]((Get-Date) - $waitStartedAt).TotalMilliseconds }
}

function Wait-ForProviderSession {
    <# Reads the providers result until the window provider has a live
       session, the provider ends, or the limit passes. #>
    param([hashtable]$Experiment, [hashtable]$KitPaths, [scriptblock]$ProvidersQuery, [System.Diagnostics.Process]$ProviderProgram)
    $waitStartedAt = Get-Date
    $deadline = $waitStartedAt.AddSeconds($script:ProviderSessionWaitLimitSeconds)
    $lastAnswer = $null
    $sessionSummary = $null
    $reason = 'no session within the limit'
    while ((Get-Date) -lt $deadline) {
        $lastAnswer = & $ProvidersQuery $Experiment $KitPaths
        if (-not $lastAnswer.Started) { $reason = 'tfii.exe could not be started'; break }
        $sessionSummary = Get-ProviderSessionSummary -OutputLines $lastAnswer.OutputLines
        if ($sessionSummary.SessionCount -gt 0) { $reason = $null; break }
        if ($ProviderProgram.HasExited) { $reason = 'the provider ended'; break }
        Start-Sleep -Milliseconds $script:PollIntervalMilliseconds
    }
    return @{ Connected = ($null -eq $reason); Reason = $reason; Summary = $sessionSummary; LastAnswer = $lastAnswer; WaitedMilliseconds = [long]((Get-Date) - $waitStartedAt).TotalMilliseconds }
}

# The providers question start asks, through tfii.exe. A test passes its own.
$script:TfiiProvidersQuery = {
    param($QueryExperiment, $QueryKitPaths)
    Invoke-TfiiCommand -Experiment $QueryExperiment -KitPaths $QueryKitPaths -CommandArguments @($script:MachineOutputFlag, 'providers')
}

function Show-LogTail {
    <# Shows the last lines of a program's standard error on this screen
       only, so a failure to start can be read at once. #>
    param([string]$ProgramLabel, [string]$LogPath)
    if (-not (Test-Path -LiteralPath $LogPath -PathType Leaf)) { return }
    try { $lastLines = @(Get-Content -LiteralPath $LogPath -Encoding UTF8 | Select-Object -Last 10) }
    catch {
        Write-Host ('The log of ' + $ProgramLabel + ' could not be read here; the bundle gathers it.') -ForegroundColor Yellow
        return
    }
    Write-Host ('The last lines ' + $ProgramLabel + ' wrote:') -ForegroundColor Yellow
    foreach ($logLine in $lastLines) { Write-Host ('  ' + $logLine) }
}

function Invoke-TestBuildStart {
    <# Step 1's work: refuses when an executable is missing, when an earlier
       start is still recorded, when tfii.exe cannot be started (recorded in
       start.json) or when a daemon already answers; otherwise starts tfiid,
       records it, waits for it to answer, starts the provider, records it,
       and waits for its session. On any failure after a start it stops
       everything it started before returning, recorded or not. Returns
       Succeeded, Refusal, the attempt's name, the started programs and the
       findings. #>
    param([hashtable]$KitPaths, [scriptblock]$ProvidersQuery = $script:TfiiProvidersQuery)
    $startOutcome = @{ Succeeded = $false; Refusal = $null; AttemptName = $null; StartedPrograms = @(); Findings = $null }
    $missingExecutables = @()
    foreach ($executablePath in @($KitPaths.DaemonExecutablePath, $KitPaths.ProviderExecutablePath, $KitPaths.CommandLineExecutablePath)) {
        if (-not (Test-Path -LiteralPath $executablePath -PathType Leaf)) { $missingExecutables += [System.IO.Path]::GetFileName($executablePath) }
    }
    if ($missingExecutables.Count -gt 0) {
        $startOutcome.Refusal = 'missing executables'
        Write-Host ('These programs are not in this folder: ' + ($missingExecutables -join ', ') + '. Nothing was started.') -ForegroundColor Yellow
        return $startOutcome
    }
    if (Test-Path -LiteralPath $KitPaths.ProcessRecordFilePath -PathType Leaf) {
        $startOutcome.Refusal = 'an earlier start is recorded'
        Write-Host 'An earlier start is still recorded. Run .\Stop-TestBuild.ps1 first; it stops only what that start recorded. Nothing was started.' -ForegroundColor Yellow
        return $startOutcome
    }

    $attemptName = $script:AttemptFolderPrefix + (Get-Date).ToString('yyyyMMdd-HHmmss')
    $attempt = Get-TestBuildAttempt -KitFolderPath $KitPaths.KitFolderPath -AttemptName $attemptName
    $attemptSession = New-TestBuildFolderSession -FolderPath $attempt.FolderPath
    $experiment = Start-ExperimentRecord -ExperimentSession $attemptSession -ScriptName 'Start-TestBuild.ps1' -ResultFileName 'start.json'
    $startOutcome.AttemptName = $attemptName
    $sensitiveTexts = New-Object System.Collections.Generic.List[string]
    $providersArguments = @($script:MachineOutputFlag, 'providers')
    $startFindings = [ordered]@{
        testBuildKitVersion = $script:TestBuildKitVersion
        powerShellVersion = [string]$PSVersionTable.PSVersion
        languageMode = [string]$ExecutionContext.SessionState.LanguageMode
        refusal = $null
        firstProvidersAnswer = $null
        daemonStarted = $false
        daemonAnswer = $null
        providerStarted = $false
        providerSession = $null
        providerSessionCount = $null
        providerSessionProcessIdMatches = $null
        failure = $null
        cleanup = $null
    }
    $startOutcome.Findings = $startFindings

    $firstAnswer = & $ProvidersQuery $experiment $KitPaths
    $startFindings.firstProvidersAnswer = ConvertTo-TfiiCommandRecord -CommandArguments $providersArguments -QueryText '' -KeepQueryText $false `
        -CommandResult $firstAnswer -ExperimentSession $attemptSession -SensitiveTexts $sensitiveTexts
    if (-not $firstAnswer.Started) {
        $startOutcome.Refusal = 'tfii.exe cannot be started'
        $startFindings.refusal = $startOutcome.Refusal
        New-Item -ItemType Directory -Path $attempt.FolderPath -Force | Out-Null
        Save-ExperimentRecord -Experiment $experiment -Findings $startFindings
        Write-Host ('tfii.exe could not be started, so nothing was started: ' + $firstAnswer.StartProblem) -ForegroundColor Yellow
        return $startOutcome
    }
    if ($firstAnswer.ExitCode -eq 0) {
        $startOutcome.Refusal = 'a daemon already answers'
        Write-Host 'A tfii daemon this kit did not start is already answering for your account. Nothing was started beside it, and it was left running.' -ForegroundColor Yellow
        return $startOutcome
    }

    New-Item -ItemType Directory -Path $attempt.FolderPath -Force | Out-Null
    $startedPrograms = @()
    $processRecords = @()
    try {
        Write-Host ''
        Write-Host 'Starting tfiid, the tfii daemon, in the background.'
        $daemonProgram = Start-BackgroundProgram -ProgramPath $KitPaths.DaemonExecutablePath -ArgumentList $KitPaths.DaemonArguments -WorkingFolderPath $KitPaths.KitFolderPath -LogPath $attempt.DaemonLogPath
        $startedPrograms += , @{ Role = 'daemon'; Program = $daemonProgram }
        $startFindings.daemonStarted = $true
        $processRecords += , (New-ProcessRecord -Role 'daemon' -StartedProgram $daemonProgram -ProgramPath $KitPaths.DaemonExecutablePath)
        Write-ProcessRecordFile -KitFolderPath $KitPaths.KitFolderPath -AttemptName $attemptName -ProcessRecords $processRecords | Out-Null

        $daemonWait = Wait-ForDaemonAnswer -Experiment $experiment -KitPaths $KitPaths -ProvidersQuery $ProvidersQuery -DaemonProgram $daemonProgram
        $startFindings.daemonAnswer = [ordered]@{ answered = $daemonWait.Answered; reason = $daemonWait.Reason; askCount = $daemonWait.AskCount; waitedMilliseconds = $daemonWait.WaitedMilliseconds; lastAnswer = $null }
        if ($null -ne $daemonWait.LastAnswer) {
            $startFindings.daemonAnswer.lastAnswer = ConvertTo-TfiiCommandRecord -CommandArguments $providersArguments -QueryText '' -KeepQueryText $false `
                -CommandResult $daemonWait.LastAnswer -ExperimentSession $attemptSession -SensitiveTexts $sensitiveTexts
        }
        if (-not $daemonWait.Answered) { throw ('tfiid is not answering: ' + $daemonWait.Reason) }
        Write-Host ('tfiid is answering on its pipe, after ' + $daemonWait.WaitedMilliseconds + ' ms.')

        Write-Host 'Starting the Windows window provider in the background.'
        $providerProgram = Start-BackgroundProgram -ProgramPath $KitPaths.ProviderExecutablePath -ArgumentList $KitPaths.ProviderArguments -WorkingFolderPath $KitPaths.KitFolderPath -LogPath $attempt.ProviderLogPath
        $startedPrograms += , @{ Role = 'window provider'; Program = $providerProgram }
        $startFindings.providerStarted = $true
        $processRecords += , (New-ProcessRecord -Role 'window provider' -StartedProgram $providerProgram -ProgramPath $KitPaths.ProviderExecutablePath)
        Write-ProcessRecordFile -KitFolderPath $KitPaths.KitFolderPath -AttemptName $attemptName -ProcessRecords $processRecords | Out-Null

        $providerWait = Wait-ForProviderSession -Experiment $experiment -KitPaths $KitPaths -ProvidersQuery $ProvidersQuery -ProviderProgram $providerProgram
        $startFindings.providerSession = [ordered]@{ connected = $providerWait.Connected; reason = $providerWait.Reason; waitedMilliseconds = $providerWait.WaitedMilliseconds; lastAnswer = $null }
        if ($null -ne $providerWait.LastAnswer) {
            $startFindings.providerSession.lastAnswer = ConvertTo-TfiiCommandRecord -CommandArguments $providersArguments -QueryText '' -KeepQueryText $false `
                -CommandResult $providerWait.LastAnswer -ExperimentSession $attemptSession -SensitiveTexts $sensitiveTexts
        }
        if (-not $providerWait.Connected) { throw ('the window provider did not connect: ' + $providerWait.Reason) }
        $startFindings.providerSessionCount = $providerWait.Summary.SessionCount
        $startFindings.providerSessionProcessIdMatches = (@($providerWait.Summary.ProcessIds) -contains $providerProgram.Id)
        $startOutcome.Succeeded = $true
    }
    catch {
        $startError = $_
        # Stopped first, before anything else that could fail, so nothing
        # this start started is left running.
        $cleanup = Stop-StartedPrograms -StartedPrograms $startedPrograms -ProcessRecordFilePath $KitPaths.ProcessRecordFilePath
        $startFindings.failure = Protect-ExternalName -ExternalName ([string]$startError.Exception.Message)
        Add-ExperimentProblem -Experiment $experiment -StepName 'start the daemon and the window provider' -CaughtError $startError
        Write-Host ([string]$startError.Exception.Message) -ForegroundColor Yellow
        $startFindings.cleanup = [ordered]@{ allEnded = $cleanup.AllEnded; outcomes = $cleanup.Outcomes }
        if ($cleanup.AllEnded) { Write-Host 'Everything this start had started has been stopped again.' -ForegroundColor Yellow }
        else { Write-Host 'Something this start started is still running; run .\Stop-TestBuild.ps1.' -ForegroundColor Yellow }
        Show-LogTail -ProgramLabel 'tfiid' -LogPath $attempt.DaemonLogPath
        Show-LogTail -ProgramLabel 'the window provider' -LogPath $attempt.ProviderLogPath
    }
    $startOutcome.StartedPrograms = $startedPrograms
    Save-ExperimentRecord -Experiment $experiment -Findings $startFindings
    return $startOutcome
}

function Invoke-TestBuildStop {
    <# Step 3's work: stops the processes processes.json records, records
       what happened in that start's folder, and removes processes.json
       only when every one has ended, so running it again retries. Returns
       Recorded, AllEnded and the outcomes. #>
    param([string]$KitFolderPath, [scriptblock]$StopAction = $script:StopProgramAction)
    $kitPaths = Get-TestBuildPaths -KitFolderPath $KitFolderPath
    $processRecordFile = Read-ProcessRecordFile -KitFolderPath $KitFolderPath
    if ($null -eq $processRecordFile) { return @{ Recorded = $false; AllEnded = $true; Outcomes = @() } }
    $stopOutcomes = Stop-RecordedProcesses -ProcessRecords @($processRecordFile['processes']) -StopAction $StopAction
    $allEnded = @($stopOutcomes | Where-Object { -not $_['confirmedEnded'] }).Count -eq 0
    $attempt = Get-TestBuildAttempt -KitFolderPath $KitFolderPath -AttemptName ([string]$processRecordFile['attempt'])
    if (Test-Path -LiteralPath $attempt.FolderPath) {
        $attemptSession = New-TestBuildFolderSession -FolderPath $attempt.FolderPath
        $experiment = Start-ExperimentRecord -ExperimentSession $attemptSession -ScriptName 'Stop-TestBuild.ps1' -ResultFileName ('stop-' + (Get-Date).ToString('yyyyMMdd-HHmmss-fff') + '.json')
        Save-ExperimentRecord -Experiment $experiment -Findings ([ordered]@{ testBuildKitVersion = $script:TestBuildKitVersion; outcomes = $stopOutcomes; allEnded = $allEnded })
    }
    if ($allEnded) { Remove-Item -LiteralPath $kitPaths.ProcessRecordFilePath }
    return @{ Recorded = $true; AllEnded = $allEnded; Outcomes = $stopOutcomes }
}

function ConvertTo-LogRecord {
    <# A program's standard error as it goes into the bundle: the newest
       lines up to the limit, each structured line as its fields and any
       other line as text, all through the last redaction pass when the
       record is written. The programs write categories and counts, never a
       title (section 21). #>
    param([string]$LogPath)
    $logRecord = [ordered]@{ present = $false; lineCount = 0; keptLineCount = 0; lines = @() }
    if (-not (Test-Path -LiteralPath $LogPath -PathType Leaf)) { return $logRecord }
    $logRecord.present = $true
    # Get-Content shares the file for reading and writing, so a program
    # still writing to it is no obstacle.
    $logLines = @(Get-Content -LiteralPath $LogPath -Encoding UTF8 | Where-Object { $_ })
    $logRecord.lineCount = $logLines.Count
    $keptLines = @($logLines | Select-Object -Last $script:LogLineLimit)
    $logRecord.keptLineCount = $keptLines.Count
    $recordedLines = @()
    foreach ($logLine in $keptLines) {
        $parsedLine = $null
        try { $parsedLine = ConvertTo-OrderedValue -ReadValue (ConvertFrom-Json -InputObject $logLine) }
        catch { $parsedLine = $null }
        if ($parsedLine -is [System.Collections.IDictionary]) { $recordedLines += , $parsedLine }
        else { $recordedLines += , ([string]$logLine) }
    }
    $logRecord.lines = $recordedLines
    return $logRecord
}

function Get-ExecutableRecord {
    <# An executable's file name, size and SHA-256 digest, which tie a
       result to the build that made it. #>
    param([string]$ExecutablePath)
    $executableRecord = [ordered]@{ name = [System.IO.Path]::GetFileName($ExecutablePath); present = $false; sizeBytes = $null; sha256 = $null }
    if (Test-Path -LiteralPath $ExecutablePath -PathType Leaf) {
        $executableRecord.present = $true
        $executableRecord.sizeBytes = (Get-Item -LiteralPath $ExecutablePath).Length
        $executableRecord.sha256 = (Get-FileHash -LiteralPath $ExecutablePath -Algorithm SHA256).Hash
    }
    return $executableRecord
}

function Add-TestBuildBundleFiles {
    <# Writes into the bundle's results folder, through Write-ResultFile and
       so through its last redaction pass, every JSON record of every start
       and each program's standard error, and returns the bundle's findings:
       the build, the executables and Windows' version. Only these files go
       into the zip, never an executable or a raw log. A file that cannot be
       read is recorded as a problem and the rest are still bundled. #>
    param([hashtable]$Experiment, [string]$KitFolderPath)
    $kitPaths = Get-TestBuildPaths -KitFolderPath $KitFolderPath
    $bundleFindings = [ordered]@{
        testBuildKitVersion = $script:TestBuildKitVersion
        build = Read-TestBuildJsonFile -JsonFilePath $kitPaths.BuildInformationFilePath
        executables = @(
            (Get-ExecutableRecord -ExecutablePath $kitPaths.DaemonExecutablePath),
            (Get-ExecutableRecord -ExecutablePath $kitPaths.ProviderExecutablePath),
            (Get-ExecutableRecord -ExecutablePath $kitPaths.CommandLineExecutablePath)
        )
        windowsVersion = [string][System.Environment]::OSVersion.Version
        processesStillRecorded = (Test-Path -LiteralPath $kitPaths.ProcessRecordFilePath -PathType Leaf)
        attempts = @()
    }
    foreach ($attemptName in @(Get-TestBuildAttemptNames -KitFolderPath $KitFolderPath)) {
        $attempt = Get-TestBuildAttempt -KitFolderPath $KitFolderPath -AttemptName $attemptName
        $bundleSources = @()
        foreach ($recordFile in @(Get-ChildItem -LiteralPath $attempt.FolderPath -Filter '*.json' -File | Sort-Object -Property Name)) {
            $bundleSources += , @{ BundleFileName = ($attemptName + '-' + $recordFile.Name); SourcePath = $recordFile.FullName; IsLog = $false }
        }
        $bundleSources += , @{ BundleFileName = ($attemptName + '-tfiid-log.json'); SourcePath = $attempt.DaemonLogPath; IsLog = $true }
        $bundleSources += , @{ BundleFileName = ($attemptName + '-provider-log.json'); SourcePath = $attempt.ProviderLogPath; IsLog = $true }
        $attemptFiles = @()
        foreach ($bundleSource in $bundleSources) {
            try {
                if ($bundleSource.IsLog) { $bundledValue = ConvertTo-LogRecord -LogPath $bundleSource.SourcePath }
                else { $bundledValue = Read-TestBuildJsonFile -JsonFilePath $bundleSource.SourcePath }
                Write-ResultFile -ExperimentSession $Experiment.Session -FileName $bundleSource.BundleFileName -ResultObject $bundledValue | Out-Null
                $attemptFiles += $bundleSource.BundleFileName
            }
            catch {
                Add-ExperimentProblem -Experiment $Experiment -StepName ('bundle ' + $bundleSource.BundleFileName) -CaughtError $_
            }
        }
        $bundleFindings.attempts += , ([ordered]@{ attempt = $attemptName; files = $attemptFiles })
    }
    return $bundleFindings
}
