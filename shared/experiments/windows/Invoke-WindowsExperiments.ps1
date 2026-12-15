<#
The entry script of the tfii Windows experiment kit: asks which experiments
to run, runs the chosen ones into one results folder, and makes one zip of it.

  15  the machine's policies (read only)
   9  top level windows and window events
  10  focusing a window from a background process
  11  a named pipe restricted to the user
  12  the summon trigger: modifier double taps and key chords
  13  a per user scheduled task that restarts on failure
  17  browser tabs through UI Automation (read only)

With -Rerun it offers instead the reruns of experiments 9, 10, 12 and 13,
with further questions:

   9  a window on another virtual desktop, a visible Store application, and
      event reliability for the windows the publishing rule would publish
  10  focus through the path tfii will use: the kit's console, in front,
      grants the background probe the right to take the foreground
  12  Right Shift double taps at a comfortable pace and over an elevated
      window, whether the front application also acts on each chord, and
      whether a summon can bring a window of the probe's own to the front
  13  a scheduled task with a logon trigger and a repetition trigger every
      minute: does it start its program again after it is killed

What it reads and changes: whatever the chosen experiment scripts read and
change; each states its own list at its top. Experiments 9 to 13 compile a
small probe on this machine into the results folder, and the kit deletes it
at the end. No policy, registry value, setting or browser profile is written.
Every experiment is asked first and skipped unless the author answers yes.

At the end it prints the line that sends the zip to the Mac:
    wormhole send "<full path of the zip>"

Usage, from this folder in Windows PowerShell:
    .\Invoke-WindowsExperiments.ps1
    .\Invoke-WindowsExperiments.ps1 -Experiments 9,10   # run these without asking
    .\Invoke-WindowsExperiments.ps1 -IncludeTitles      # experiment 17's tab titles in full
    .\Invoke-WindowsExperiments.ps1 -Rerun -Experiments 9,10,12,13   # the whole rerun
#>
param([int[]]$Experiments, [switch]$IncludeTitles, [switch]$Rerun)

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version 2.0
. (Join-Path $PSScriptRoot 'ExperimentKitCommon.ps1')

$experimentCatalogue = @(
    @{ Number = 15; FileName = 'Invoke-Experiment15Policies.ps1'; Description = 'the machine''s policies, read only, about a minute' },
    @{ Number = 9; FileName = 'Invoke-Experiment09WindowEnumeration.ps1'; Description = 'top level windows and window events, about 10 minutes' },
    @{ Number = 10; FileName = 'Invoke-Experiment10BackgroundFocus.ps1'; Description = 'focusing a window from a background process, about 10 minutes' },
    @{ Number = 11; FileName = 'Invoke-Experiment11NamedPipe.ps1'; Description = 'a named pipe restricted to you, about a minute' },
    @{ Number = 12; FileName = 'Invoke-Experiment12KeyboardTriggers.ps1'; Description = 'modifier double taps and key chords, about 15 minutes; tell IT first' },
    @{ Number = 13; FileName = 'Invoke-Experiment13ScheduledTask.ps1'; Description = 'a scheduled task that restarts on failure, about 7 minutes' },
    @{ Number = 17; FileName = 'Invoke-Experiment17BrowserTabs.ps1'; Description = 'browser tabs through UI Automation, 15 minutes to an hour' }
)
$rerunCatalogue = @(
    @{ Number = 9; FileName = 'Invoke-Rerun09WindowEnumeration.ps1'; Description = 'rerun: another virtual desktop, a Store application, and events for published windows, about 8 minutes' },
    @{ Number = 10; FileName = 'Invoke-Rerun10ConsumerFocus.ps1'; Description = 'rerun: focus granted by the window in front, about 15 minutes' },
    @{ Number = 12; FileName = 'Invoke-Rerun12KeyboardTriggers.ps1'; Description = 'rerun: Right Shift double taps, chords, and summoning a window, about 10 minutes; tell IT first' },
    @{ Number = 13; FileName = 'Invoke-Rerun13ScheduledTaskRepetition.ps1'; Description = 'rerun: a scheduled task that repeats every minute, about 6 minutes' }
)
if ($Rerun) { $experimentCatalogue = $rerunCatalogue }

Write-Host 'tfii Windows experiment kit' -ForegroundColor Green
if ($Rerun) { Write-Host 'The rerun of experiments 9, 10, 12 and 13.' -ForegroundColor Green }
Write-Host 'Each experiment is asked first; the default is no. Each one says what it does before it starts.'

$experimentSession = New-ExperimentSession
$experimentSession.Rerun = [bool]$Rerun
$choiceRecord = Start-ExperimentRecord -ExperimentSession $experimentSession -ScriptName 'Invoke-WindowsExperiments.ps1' -ResultFileName $null
$chosenExperiments = @()
foreach ($catalogueEntry in $experimentCatalogue) {
    if ($PSBoundParameters.ContainsKey('Experiments')) {
        $isChosen = $Experiments -contains $catalogueEntry.Number
        $choiceRecord.Answers += [ordered]@{ question = ('run experiment ' + $catalogueEntry.Number); answer = $isChosen; answerSource = 'the Experiments parameter' }
    }
    else {
        $isChosen = Read-YesNoAnswer -Experiment $choiceRecord -QuestionIdentifier ('run experiment ' + $catalogueEntry.Number) -DefaultAnswer $false `
            -Explanation $null -QuestionText ('Run experiment ' + $catalogueEntry.Number + ', ' + $catalogueEntry.Description + '?')
    }
    if ($isChosen) { $chosenExperiments += $catalogueEntry }
}
$experimentSession.ExperimentChoices = $choiceRecord.Answers

# Ctrl+C still runs the finally, so the compiled probe is never left in
# probe-build.
try {
    # Each experiment is run even if the one before it stopped, and a stop is
    # recorded in the manifest rather than ending the session.
    foreach ($chosenExperiment in $chosenExperiments) {
        $scriptArguments = @{ ExperimentSession = $experimentSession }
        if ($chosenExperiment.Number -eq 17 -and -not $Rerun) { $scriptArguments.IncludeTitles = [bool]$IncludeTitles }
        try {
            & (Join-Path $PSScriptRoot $chosenExperiment.FileName) @scriptArguments
        }
        catch {
            $caughtError = $_
            Add-SessionProblem -ExperimentSession $experimentSession -StepName ($chosenExperiment.FileName + ' stopped before saving its results') -CaughtError $caughtError
        }
    }

    Complete-ExperimentSession -ExperimentSession $experimentSession
}
finally {
    Remove-ExperimentProbe -ExperimentSession $experimentSession
}
