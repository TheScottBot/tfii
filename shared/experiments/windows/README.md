# Windows experiment kit: experiments 15 and 17

Two experiments from `docs/SPECIFICATION.md`, section 17, for the managed work
Windows machine:

- **Experiment 15** records the machine's policies that bear on tfii: the
  PowerShell execution policy and language mode, AppLocker, Application
  Control (WDAC) and Device Guard, SmartScreen, the Edge, Chrome and Firefox
  extension and native messaging policies, Task Scheduler policies, and the
  endpoint security products (WF21, WD20).
- **Experiment 17** repeats experiment 16 through UI Automation: each browser's
  windows and tab strips, private window detection, the cost in the browser at
  10 and 100 tabs, which events arrive, and whether a tab can be brought to the
  front (WD22).

Everything here only reads. Nothing changes a policy, a registry value, a
setting or a browser profile, and nothing tries to get round a restriction.
If something is refused, that refusal is recorded as a finding and the kit
carries on. The few active tests ask first, explain what they do, and are
skipped unless you answer yes. No names, machine names, domains or account
identifiers go into the results; they are replaced with placeholders. Page
content is never read, and tab titles are kept only as a length and the
kinds of characters in them.

It needs Windows PowerShell 5.1, which Windows has built in, and
magic-wormhole, already installed on the Windows machine, to bring the kit
in and send the results back. Nothing else: no modules, no administrator
rights, nothing compiled or downloaded.

Two things may show up in the machine's security logs. Experiment 15 reads
several security settings within a minute (groups, the Windows Security product list,
Defender, services), which some endpoint security rules treat as
reconnaissance. Experiment 17 loads UI Automation with `Add-Type`, which
PowerShell itself logs as suspicious content (event 4104) even with no
logging configured; it only loads two assemblies that ship with Windows, and
there is no other supported way to load them from a script. **Please tell IT
before you run the kit**, so neither comes as a surprise.

## Steps

1. **Copy the kit across.** On the Mac, from the repository:
   `wormhole send shared/experiments/windows`. On Windows, open
   **Windows PowerShell** from the Start menu (an ordinary window, not as
   administrator), then:

   ```
   cd $HOME
   wormhole receive
   ```

   Type the code the Mac shows, then answer `y` when wormhole asks whether
   to accept the folder (it asks y/N). You now have a `windows` folder in
   your user folder.

2. **Start the kit.**

   ```
   cd $HOME\windows
   .\Invoke-WindowsExperiments.ps1
   ```

   Allow about 15 minutes with one browser, and up to an hour if you measure
   all three. Have Edge open, and Chrome or Firefox too if you use them.

3. **If PowerShell refuses to run it**, with a message that running scripts
   is disabled or that the file is not digitally signed: do not change the
   execution policy. That refusal is experiment 15's first finding. Paste
   these lines into the same window to record it; interactive commands like
   these are not blocked:

   ```
   $finding = Join-Path $HOME 'tfii-experiment-15-blocked.txt'
   'The kit was refused by the execution policy.' | Out-File $finding
   Get-ExecutionPolicy -List | Out-File $finding -Append
   "Language mode: $($ExecutionContext.SessionState.LanguageMode)" | Out-File $finding -Append
   "PowerShell: $($PSVersionTable.PSVersion)" | Out-File $finding -Append
   "wormhole send `"$finding`""
   ```

   Run the line it prints to send the file. That is all for this case: the
   kit is not run any other way.

4. **Answer the questions.** The kit tells you what it is about to do. It
   asks you to set up browser windows (an ordinary one, a minimised one, a
   private one, and one on another virtual desktop if you use them), to open
   10 and then 100 tabs, to read the policy count at `edge://policy` (and
   `chrome://policy`), to look at `edge://accessibility` (or
   `chrome://accessibility`) and type which boxes are ticked, and for 90
   seconds to open, switch, navigate, drag and close tabs while it listens.
   Pressing Enter on a yes or no question takes the default shown in capitals.
   When you go back to the PowerShell window to answer, click its title bar:
   a click inside the window starts a text selection, which pauses the kit
   until you press a key.
   Every wait gives up on its own after a time limit. At the end of each
   experiment it asks whether endpoint security showed anything; please
   describe it in general terms.

5. **Send the results.** The last line printed looks like
   `wormhole send "C:\Users\...\Desktop\tfii-experiments-20261213-101500.zip"`.
   Before running it you can open the results folder beside the zip and read
   every file. Then run that line and give the Mac the code
   (`wormhole receive` on the Mac).

## What is in the folder

| File | What it is |
|---|---|
| `Invoke-WindowsExperiments.ps1` | Runs experiment 15, then 17, and makes one zip |
| `Invoke-Experiment15Policies.ps1` | Experiment 15 alone; makes its own zip when run alone |
| `Invoke-Experiment17BrowserTabs.ps1` | Experiment 17 alone; `-IncludeTitles` records tab titles in full |
| `ExperimentKitCommon.ps1` | Shared parts: results folder, questions with time limits, placeholders, manifest, zip |

Each script says at its top what it reads and that it changes nothing.

## Optional tests, all off unless you say yes

- **Experiment 15:** an unsigned PowerShell script and an unsigned batch file,
  each printing one line, are written into the results folder, started once
  under the policy as it is, and deleted. One scheduled task for your own
  account, disabled, with no trigger and an action that would only open
  Notepad, is registered, never run, and removed at once.
- **Experiment 17:** opening blank tabs for the cost measurement, and selecting
  a tab that is not showing (in an open window, then a minimised one) to see
  whether the browser comes to the front with it.

Two things are deliberately not tested. No executable is run, because the kit
builds and downloads none; the application control policies show whether an
unsigned one would run. No low level keyboard hook is installed, because that
needs compiled code; experiment 12 tests it with tfii's own executable.

## Results

The results folder (`tfii-experiments-` and a timestamp) goes on the Desktop,
or in your user folder if the Desktop is redirected (to OneDrive, say) or
cannot be written to. It holds readable JSON files: `experiment-15-policies.json`,
`experiment-17-browser-tabs.json` and `manifest.json` (kit version, scripts,
start and end times, PowerShell version and language mode). Each experiment's
file lists every problem it met, under `recordedProblems`, and your answers,
under `authorAnswers`. The zip, made beside the folder, holds only these JSON
files.
