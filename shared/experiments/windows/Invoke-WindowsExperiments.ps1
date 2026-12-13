<#
The entry script of the tfii Windows experiment kit: runs experiment 15 (the
machine's policies), then experiment 17 (browser tabs through UI
Automation), into one results folder, and makes one zip of it.

What it reads: whatever the two experiment scripts read; each states its
own list at its top. What it changes: nothing. No policy, registry value,
setting or browser profile is written. It writes only the results folder,
its files and the zip. Every active test is asked first and skipped unless
the author answers yes.

At the end it prints the line that sends the zip to the Mac:
    wormhole send "<full path of the zip>"

Usage, from this folder in Windows PowerShell:
    .\Invoke-WindowsExperiments.ps1
    .\Invoke-WindowsExperiments.ps1 -IncludeTitles   # tab titles in full
#>
param([switch]$IncludeTitles)

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version 2.0
. (Join-Path $PSScriptRoot 'ExperimentKitCommon.ps1')

Write-Host 'tfii Windows experiment kit' -ForegroundColor Green
Write-Host 'Experiment 15 records the machine''s policies; experiment 17 reads the browsers'' tab strips.'
Write-Host 'Nothing on this machine is changed. Each optional test is asked first; the default is no.'

$experimentSession = New-ExperimentSession

# Each experiment is run even if the one before it stopped, and a stop is
# recorded in the manifest rather than ending the session.
$experimentScripts = @(
    @{ FileName = 'Invoke-Experiment15Policies.ps1'; Arguments = @{ ExperimentSession = $experimentSession } },
    @{ FileName = 'Invoke-Experiment17BrowserTabs.ps1'; Arguments = @{ ExperimentSession = $experimentSession; IncludeTitles = [bool]$IncludeTitles } }
)
foreach ($experimentScript in $experimentScripts) {
    $scriptArguments = $experimentScript.Arguments
    try {
        & (Join-Path $PSScriptRoot $experimentScript.FileName) @scriptArguments
    }
    catch {
        $caughtError = $_
        Add-SessionProblem -ExperimentSession $experimentSession -StepName ($experimentScript.FileName + ' stopped before saving its results') -CaughtError $caughtError
    }
}

Complete-ExperimentSession -ExperimentSession $experimentSession
