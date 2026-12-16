<#
Continuous integration for the Windows experiment kit: a static check that
every file the kit writes goes through Write-ResultFile, the one place the
last redaction pass runs, or is one of the few writes listed below, each by
its own text. It reads every PowerShell file in the kit with the parser and
fails on any other way to write a file:
  - a file writing command (Out-File, Set-Content, Add-Content, Export-*,
    Tee-Object, Start-Transcript, New-Item with a value), also through an
    alias such as sc, ac or tee;
  - Start-Process with its output or errors sent to a file;
  - a .NET file write (WriteAll*, AppendAll*, and File's Create, CreateText,
    AppendText, Open, OpenWrite, Copy, Move and Replace), a StreamWriter or
    a FileStream;
  - a redirection to a file.
It also fails when a listed write is no longer there exactly once. Nothing
is run or written.

    powershell.exe -NoProfile -File tests\Test-KitWrites.ps1
#>

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version 2.0

# Each allowed write: the file, then the write's own text with its spacing
# made single. Each holds no recorded value, or is the result writer itself.
$allowedWrites = @(
    'ExperimentKitCommon.ps1|[System.IO.File]::WriteAllText($resultFilePath, $jsonText, $encodingWithoutMark)',
    'ExperimentKitCommon.ps1|Set-Content -LiteralPath $resultFilePath -Value $jsonText -Encoding UTF8',
    'Invoke-Experiment13ScheduledTask.ps1|Set-Content -LiteralPath $exitRequestPath -Value ''exit'' -Encoding ASCII',
    'Invoke-Experiment15Policies.ps1|Set-Content -LiteralPath $scriptProbePath -Value ''Write-Output (''''probe script ran, language mode '''' + $ExecutionContext.SessionState.LanguageMode)'' -Encoding ASCII',
    'Invoke-Experiment15Policies.ps1|Set-Content -LiteralPath $batchProbePath -Value ''@echo probe batch file ran'' -Encoding ASCII',
    'Invoke-Experiment15Policies.ps1|Start-Process -FilePath $ExecutablePath -ArgumentList $ArgumentText -NoNewWindow -PassThru -RedirectStandardOutput $outputFiles[0].Path -RedirectStandardError $outputFiles[1].Path',
    # The test build kit's programs write their standard error to a log in
    # the kit's folder, which the function checks before starting them; the
    # bundle passes each log through Write-ResultFile.
    'test-build\TestBuildCommon.ps1|Start-Process -FilePath $ProgramPath -ArgumentList $ArgumentList -WorkingDirectory $WorkingFolderPath -WindowStyle Hidden -RedirectStandardError $LogPath -PassThru',
    'test-build\TestBuildCommon.ps1|Start-Process -FilePath $ProgramPath -WorkingDirectory $WorkingFolderPath -WindowStyle Hidden -RedirectStandardError $LogPath -PassThru'
)
$writeCommandPattern = '^(Out-File|Set-Content|Add-Content|Export-.+|Tee-Object|Start-Transcript)$'
$anyTargetMethodPattern = '^(WriteAll.+|AppendAll.+)$'
$fileMethodPattern = '^(Create|CreateText|AppendText|Open|OpenWrite|Copy|Move|Replace)$'
$writerTypePattern = 'StreamWriter|FileStream'

# Every alias, so sc, ac, tee, epcsv and the like count as what they run.
$aliasTargets = @{}
foreach ($commandAlias in @(Get-Alias)) { $aliasTargets[$commandAlias.Name] = $commandAlias.Definition }

function Get-ResolvedCommandName {
    param([string]$CommandName)
    if ($aliasTargets.ContainsKey($CommandName)) { return $aliasTargets[$CommandName] }
    return $CommandName
}

function Test-HasParameter {
    <# Whether a command passes a parameter whose name starts with a prefix,
       as PowerShell accepts any unique start of a parameter's name. #>
    param([System.Management.Automation.Language.CommandAst]$CommandNode, [string]$NamePrefix, [int]$ShortestLength)
    foreach ($commandElement in $CommandNode.CommandElements) {
        if ($commandElement -isnot [System.Management.Automation.Language.CommandParameterAst]) { continue }
        $parameterName = $commandElement.ParameterName
        if ($parameterName.Length -ge $ShortestLength -and $NamePrefix.StartsWith($parameterName, [System.StringComparison]::OrdinalIgnoreCase)) { return $true }
        if ($parameterName.StartsWith($NamePrefix, [System.StringComparison]::OrdinalIgnoreCase)) { return $true }
    }
    return $false
}

function Test-IsWrite {
    param([System.Management.Automation.Language.Ast]$CandidateNode)
    if ($CandidateNode -is [System.Management.Automation.Language.CommandAst]) {
        $commandName = $CandidateNode.GetCommandName()
        if ($null -eq $commandName) { return $false }
        $resolvedName = Get-ResolvedCommandName -CommandName $commandName
        if ($resolvedName -match $writeCommandPattern) { return $true }
        if ($resolvedName -eq 'New-Item' -and (Test-HasParameter -CommandNode $CandidateNode -NamePrefix 'Value' -ShortestLength 2)) { return $true }
        if ($resolvedName -eq 'Start-Process' -and (Test-HasParameter -CommandNode $CandidateNode -NamePrefix 'RedirectStandard' -ShortestLength 3)) { return $true }
        if ($resolvedName -eq 'New-Object' -and $CandidateNode.Extent.Text -match $writerTypePattern) { return $true }
        return $false
    }
    if ($CandidateNode -is [System.Management.Automation.Language.InvokeMemberExpressionAst]) {
        $methodName = $CandidateNode.Member.Extent.Text
        if ($methodName -match $anyTargetMethodPattern) { return $true }
        $targetNode = $CandidateNode.Expression
        if ($methodName -match $fileMethodPattern -and $targetNode -is [System.Management.Automation.Language.TypeExpressionAst] -and $targetNode.TypeName.FullName -match '(^|\.)File(Info)?$') { return $true }
        return $false
    }
    if ($CandidateNode -is [System.Management.Automation.Language.FileRedirectionAst]) { return $true }
    if ($CandidateNode -is [System.Management.Automation.Language.TypeExpressionAst] -or $CandidateNode -is [System.Management.Automation.Language.TypeConstraintAst]) {
        return $CandidateNode.TypeName.FullName -match $writerTypePattern
    }
    return $false
}

$kitFolderPath = Split-Path -Parent $PSScriptRoot
$foundWrites = @()
foreach ($scriptFile in @(Get-ChildItem -LiteralPath $kitFolderPath -Filter '*.ps1' -Recurse | Sort-Object -Property FullName)) {
    $parsedTokens = $null
    $parseErrors = $null
    $scriptAst = [System.Management.Automation.Language.Parser]::ParseFile($scriptFile.FullName, [ref]$parsedTokens, [ref]$parseErrors)
    $relativeName = $scriptFile.FullName.Substring($kitFolderPath.Length + 1)
    foreach ($writeNode in $scriptAst.FindAll({ param($candidateNode) Test-IsWrite -CandidateNode $candidateNode }, $true)) {
        # A redirection is keyed by the whole command it belongs to.
        $keyedNode = $writeNode
        if ($writeNode -is [System.Management.Automation.Language.FileRedirectionAst]) { $keyedNode = $writeNode.Parent }
        $writeText = ($keyedNode.Extent.Text -replace '`\r?\n', ' ' -replace '\s+', ' ').Trim()
        $foundWrites += , @{ Key = ($relativeName + '|' + $writeText); Line = $writeNode.Extent.StartLineNumber }
    }
}

$failedCount = 0
foreach ($foundWrite in $foundWrites) {
    if ($allowedWrites -ccontains $foundWrite.Key) {
        Write-Host ('allowed, line ' + $foundWrite.Line + ': ' + $foundWrite.Key)
    }
    else {
        $failedCount += 1
        Write-Host ('FAILED: a write outside the allow list, line ' + $foundWrite.Line + ': ' + $foundWrite.Key)
    }
}
foreach ($allowedWrite in $allowedWrites) {
    $matchCount = @($foundWrites | Where-Object { $_.Key -ceq $allowedWrite }).Count
    if ($matchCount -ne 1) {
        $failedCount += 1
        Write-Host ('FAILED: the allowed write is found ' + $matchCount + ' times, not once: ' + $allowedWrite)
    }
}
if ($failedCount -gt 0) { exit 1 }
Write-Host ('every write is on the allow list (' + $foundWrites.Count + ' found)')
exit 0
