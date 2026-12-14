<#
Continuous integration for the Windows experiment kit: builds the probe with
the kit's own Get-ExperimentProbe, so with the same compiler, flags and
sources as on the work machine, and fails on any compiler error or warning.
Then runs the built probe twice: in heartbeat mode for one second, which
must exit 0 and write its start and limit lines, and with an unknown mode,
which must exit 2 with one error record. Everything is written into a new
folder under the temporary folder, which is deleted at the end.

    powershell.exe -NoProfile -File tests\Test-ProbeBuild.ps1
#>

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version 2.0
. (Join-Path (Split-Path -Parent $PSScriptRoot) 'ExperimentKitCommon.ps1')

$failures = @()
$scratchFolderPath = Join-Path ([System.IO.Path]::GetTempPath()) ('tfii-probe-build-' + [guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $scratchFolderPath | Out-Null
# The fields Get-ExperimentProbe and the probe runners read; no results
# folder is chosen and nothing is written outside the scratch folder.
$experimentSession = @{
    ResultsFolderPath = $scratchFolderPath
    Problems = @()
    ProbeBuild = $null
    ProbeBuildFolderPath = $null
    ProbeExecutablePath = $null
    ProbeBuildFolderRemoved = $null
}
$experiment = Start-ExperimentRecord -ExperimentSession $experimentSession -ScriptName 'Test-ProbeBuild.ps1' -ResultFileName $null
try {
    $buildFacts = Get-ExperimentProbe -Experiment $experiment
    Write-Host ($buildFacts | ConvertTo-Json -Depth 4)
    if (-not $buildFacts.compilerFound) { $failures += 'the .NET Framework compiler was not found' }
    elseif (-not $buildFacts.built) { $failures += 'the probe did not build' }
    # The same as /warnaserror, without changing the kit's own flags.
    foreach ($compilerLine in @($buildFacts.compilerOutput)) {
        if ([string]$compilerLine -match '(error|warning) CS\d+') { $failures += ('compiler: ' + $compilerLine) }
    }
    if ($buildFacts.built) {
        $heartbeatFolderPath = Join-Path $scratchFolderPath 'heartbeat'
        New-Item -ItemType Directory -Path $heartbeatFolderPath | Out-Null
        $heartbeatRun = Invoke-ProbeOnce -Experiment $experiment -ProbeArguments @('heartbeat', ('folder=' + $heartbeatFolderPath), 'seconds=1') -TimeLimitSeconds 30
        if ($heartbeatRun.Outcome.exitCode -ne 0) { $failures += ('heartbeat mode exited with ' + $heartbeatRun.Outcome.exitCode) }
        $heartbeatPath = Join-Path $heartbeatFolderPath 'heartbeat.txt'
        $heartbeatEvents = @()
        if (Test-Path -LiteralPath $heartbeatPath) {
            $heartbeatEvents = @(Get-Content -LiteralPath $heartbeatPath | ForEach-Object { $_.Split("`t")[0] })
        }
        if (($heartbeatEvents -join ',') -ne 'start,limit') { $failures += ('heartbeat lines were ' + ($heartbeatEvents -join ',') + ', not start,limit') }

        $unknownModeRun = Invoke-ProbeOnce -Experiment $experiment -ProbeArguments @('no-such-mode') -TimeLimitSeconds 30
        $errorRecords = Select-ProbeRecords -ProbeRecords $unknownModeRun.Records -RecordKind 'error'
        if ($unknownModeRun.Outcome.exitCode -ne 2) { $failures += ('an unknown mode exited with ' + $unknownModeRun.Outcome.exitCode + ', not 2') }
        if ($errorRecords.Count -ne 1) { $failures += ('an unknown mode gave ' + $errorRecords.Count + ' error records, not 1') }
    }
}
finally {
    Remove-ExperimentProbe -ExperimentSession $experimentSession
    if (-not $experimentSession.ProbeBuildFolderRemoved -and $null -ne $experimentSession.ProbeBuildFolderPath) { $failures += 'the probe-build folder was not removed' }
    Remove-Item -LiteralPath $scratchFolderPath -Recurse -Force
}
if ($failures.Count -gt 0) {
    foreach ($failure in $failures) { Write-Host ('FAILED: ' + $failure) }
    exit 1
}
Write-Host 'the probe builds without warnings and runs'
exit 0
