<#
Continuous integration for the Windows experiment kit: parses every
PowerShell file in the kit with the PowerShell running this script, and
exits with 1 if any has a parse error. The check stage runs it under both
Windows PowerShell 5.1, which the work machine runs, and PowerShell 7.
Nothing is run or written.

    powershell.exe -NoProfile -File tests\Test-KitParse.ps1
#>

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version 2.0

$kitFolderPath = Split-Path -Parent $PSScriptRoot
$scriptFiles = @(Get-ChildItem -LiteralPath $kitFolderPath -Filter '*.ps1' -Recurse | Sort-Object -Property FullName)
$failedFileCount = 0
foreach ($scriptFile in $scriptFiles) {
    $parsedTokens = $null
    $parseErrors = $null
    [System.Management.Automation.Language.Parser]::ParseFile($scriptFile.FullName, [ref]$parsedTokens, [ref]$parseErrors) | Out-Null
    $relativeName = $scriptFile.FullName.Substring($kitFolderPath.Length + 1)
    if ($null -ne $parseErrors -and $parseErrors.Count -gt 0) {
        $failedFileCount += 1
        foreach ($parseError in $parseErrors) {
            Write-Host ($relativeName + ':' + $parseError.Extent.StartLineNumber + ':' + $parseError.Extent.StartColumnNumber + ': ' + $parseError.Message)
        }
    }
    else {
        Write-Host ('parsed ' + $relativeName)
    }
}
$versionText = [string]$PSVersionTable.PSVersion
if ($scriptFiles.Count -eq 0) {
    Write-Host 'no PowerShell files were found in the kit'
    exit 1
}
if ($failedFileCount -gt 0) {
    Write-Host ($failedFileCount.ToString() + ' of ' + $scriptFiles.Count + ' files failed to parse in PowerShell ' + $versionText)
    exit 1
}
Write-Host ('all ' + $scriptFiles.Count + ' files parse in PowerShell ' + $versionText)
exit 0
