<#
Step 1 of the tfii Windows test build (T25): starts the daemon, tfiid, and
then the Windows window provider, each in the background with no window,
from this folder, and checks they are working together.

What it does:
  - checks the three executables are beside this script, that nothing from
    an earlier start is still recorded, that tfii.exe can be started (if
    Windows or endpoint security refuses it, that is recorded and nothing
    is started), and that no tfii daemon is already answering for this
    account (it starts nothing beside one);
  - starts tfiid, records its process id and start time in processes.json
    in this folder, and waits for its named pipe, by asking it for its
    providers with tfii.exe;
  - starts the window provider the same way, records it too, and waits for
    its session with the daemon to appear in the providers result. The
    daemon will start and supervise the provider itself once WD19's
    supervision is built; until then this script starts it;
  - if anything fails once a program has started, stops every program it
    started before it ends, and records that.

The daemon takes no configuration file: its configuration is built in
memory (products/tfiid/src/lib.rs), so none is written. Each program's
standard error goes to a log in a new folder under attempts in this folder,
with the record of this step (start.json).

What it changes: nothing outside this folder. The two programs run as you,
without administrator rights, until .\Stop-TestBuild.ps1 stops them or you
sign out. While they run, the provider reads the titles of your windows
and the daemon holds them in memory to search; neither writes a title
anywhere.
#>

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version 2.0
. (Join-Path $PSScriptRoot 'TestBuildCommon.ps1')

$startOutcome = Invoke-TestBuildStart -KitPaths (Get-TestBuildPaths -KitFolderPath $script:TestBuildKitFolderPath)
Write-Host ''
if ($startOutcome.Succeeded) {
    Write-Host 'Running now, from this folder, in the background with no window:' -ForegroundColor Green
    foreach ($startedProgram in $startOutcome.StartedPrograms) { Write-Host ('  the ' + $startedProgram.Role + ', process ' + $startedProgram.Program.Id) }
    Write-Host ('The window provider has ' + $startOutcome.Findings.providerSessionCount + ' live session with tfiid; the session names the provider''s process: ' + $startOutcome.Findings.providerSessionProcessIdMatches + '.')
    Write-Host 'Next: .\Invoke-TestBuildTry.ps1. When you have finished: .\Stop-TestBuild.ps1, then .\Save-TestBuildBundle.ps1.'
    exit 0
}
if ($null -eq $startOutcome.Refusal) {
    Write-Host 'The start did not complete; what happened is recorded. Run .\Save-TestBuildBundle.ps1 to gather it.' -ForegroundColor Yellow
}
elseif ($null -ne $startOutcome.AttemptName -and $startOutcome.Refusal -eq 'tfii.exe cannot be started') {
    Write-Host 'The refusal is recorded. Run .\Save-TestBuildBundle.ps1 to gather it.' -ForegroundColor Yellow
}
exit 1
