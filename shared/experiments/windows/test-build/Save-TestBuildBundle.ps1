<#
Step 4 of the tfii Windows test build (T25): gathers the results into one
zip to send with magic-wormhole, as the experiment kit does.

What it does:
  - makes the experiment kit's results folder (tfii-experiments- and a
    timestamp) on the Desktop, or in the user profile if the Desktop is
    redirected or cannot be written to;
  - writes into it, as JSON, every record of every start under attempts in
    this folder (start, each try, stop), each program's standard error, the
    build's description (build-info.json), the executables' sizes and
    SHA-256 digests, and Windows' version number;
  - zips only those files, beside the folder, and prints the line that
    sends the zip.

Every file goes through the experiment kit's redaction as it is written:
user, machine and domain names, account identifiers and profile paths
become placeholders. Window titles never reach these files: the try keeps
only their length and the kinds of characters in them, and the programs
never write a title. You can read every file in the results folder before
sending anything.

What it changes: nothing. It writes only the results folder and its zip.
#>

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version 2.0
. (Join-Path $PSScriptRoot 'TestBuildCommon.ps1')

$kitFolderPath = $script:TestBuildKitFolderPath
if (Test-Path -LiteralPath (Get-TestBuildPaths -KitFolderPath $kitFolderPath).ProcessRecordFilePath) {
    Write-Host 'The programs this kit started are still recorded as running; the bundle is made all the same, and says so. Run .\Stop-TestBuild.ps1 when you have finished.' -ForegroundColor Yellow
}
$bundleSession = New-ExperimentSession
$bundleSession.ExperimentChoices = @('test build')
$experiment = Start-ExperimentRecord -ExperimentSession $bundleSession -ScriptName 'Save-TestBuildBundle.ps1' -ResultFileName 'test-build.json'
$bundleFindings = Add-TestBuildBundleFiles -Experiment $experiment -KitFolderPath $kitFolderPath
Save-ExperimentRecord -Experiment $experiment -Findings $bundleFindings
Complete-ExperimentSession -ExperimentSession $bundleSession
