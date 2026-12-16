<#
Step 3 of the tfii Windows test build (T25): stops the processes
.\Start-TestBuild.ps1 recorded in processes.json, and nothing else.

What it does:
  - reads processes.json in this folder; if it is not there, nothing is
    recorded and nothing is stopped;
  - for each recorded process, the window provider first, checks that the
    process with that id still has the recorded name and start time, so a
    program that has since been given the same id is never touched; stops
    it, waits up to ten seconds, and checks that it has ended;
  - records what happened (stop.json) in that start's folder under
    attempts, and removes processes.json once every recorded process has
    ended. If one could not be stopped, processes.json stays, so running
    this again tries again.

What it changes: it ends the two programs the kit started. Running it
again when nothing is recorded does nothing.
#>

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version 2.0
. (Join-Path $PSScriptRoot 'TestBuildCommon.ps1')

$stopOutcome = Invoke-TestBuildStop -KitFolderPath $script:TestBuildKitFolderPath
if (-not $stopOutcome.Recorded) {
    Write-Host 'Nothing from this kit is recorded as running, so nothing was stopped.'
    exit 0
}
Write-Host ''
foreach ($processOutcome in $stopOutcome.Outcomes) {
    Write-Host ('  The ' + $processOutcome['role'] + ', process ' + $processOutcome['processId'] + ': ' + $processOutcome['outcome'] + '.')
}
Write-Host ''
if ($stopOutcome.AllEnded) {
    Write-Host 'Every process this kit started has ended; nothing else was touched. Next: .\Save-TestBuildBundle.ps1.' -ForegroundColor Green
    exit 0
}
Write-Host 'A recorded process is still running; it stays recorded. Run .\Stop-TestBuild.ps1 again, or end it in Task Manager by the process id shown above.' -ForegroundColor Yellow
exit 1
