# Windows experiment kit: experiments 9 to 13, 15 and 17

Experiments from `docs/SPECIFICATION.md`, section 17, for the managed work
Windows machine:

- **Experiment 15** records the machine's policies that bear on tfii: the
  PowerShell execution policy and language mode, AppLocker, Application
  Control (WDAC) and Device Guard, SmartScreen, the Edge, Chrome and Firefox
  extension and native messaging policies, Task Scheduler policies, and the
  endpoint security products (WF21, WD20). Read only.
- **Experiment 9** lists the top level windows of the applications you open,
  with what a rule for publishing them must filter, and watches window events
  while you work (WD16).
- **Experiment 10** tries to bring chosen windows to the front from a
  windowless background program: an ordinary one, a minimised one, one on
  another virtual desktop, and an elevated application's if you have one
  (WF17, WF18).
- **Experiment 11** creates a named pipe only your account may open,
  connects to it, and checks that other identities are refused (WD15).
- **Experiment 12** watches the modifier keys while you double tap each one,
  and registers key chords to see which Windows allows (WD18, WF19, WF20).
- **Experiment 13** registers a scheduled task for your account that
  restarts on failure, kills its program, and records whether it restarts
  (WD19).
- **Experiment 17** repeats experiment 16 through UI Automation: each browser's
  windows and tab strips, private window detection, the cost in the browser at
  10 and 100 tabs, which events arrive, and whether a tab can be brought to the
  front (WD22). Read only.

Nothing tries to get round a policy. If something is refused, that refusal is
recorded as a finding and the kit carries on. Every experiment is asked first
and skipped unless you answer yes, and each says what it does before it
starts. Nothing needs administrator rights.

It needs Windows PowerShell 5.1, which Windows has built in, and
magic-wormhole, already installed on the Windows machine, to bring the kit in
and send the results back. Nothing is downloaded or installed.

## The probe for experiments 9 to 13

Experiments 9 to 13 need a real Windows program. The kit builds one, the
probe, from the C# files in the `probe` folder, with the .NET Framework
compiler that ships with Windows
(`%WINDIR%\Microsoft.NET\Framework64\v4.0.30319\csc.exe`). It is built once
per run into a `probe-build` folder inside the results folder, so it carries
no mark of the web, and the kit deletes that folder at the end. It is a
windowless program: it never shows a window and never takes the foreground
for itself. If the compiler is missing, or the probe is refused (application
control, say), the experiment records that and stops cleanly. Experiments 9
to 13 need PowerShell's full language mode; in a restricted mode they record
that and stop.

## Tell IT first

Please **tell IT before you run the kit, and in any case before experiment
12**. What they may see:

- If PowerShell script block logging is on, the scripts are logged
  centrally: the full text of every kit script goes to the PowerShell log as
  it runs. Experiment 17 loads UI Automation with `Add-Type`, which
  PowerShell itself logs as suspicious content (event 4104) even with no
  logging configured.
- Experiment 15 reads several security settings within a minute (groups, the
  Windows Security product list, Defender, services), which some endpoint
  security rules treat as reconnaissance.
- Experiments 9 to 13 run the .NET Framework compiler from PowerShell and
  then the program it built, from your Desktop.
- **Experiment 12 installs a low level keyboard hook**, which is what
  keyloggers do, so endpoint security may well flag it. The hook keeps only
  the eight modifier keys (left and right Control, Shift, Alt and Windows):
  its code reads each key's code and passes every other key on at once,
  without storing, counting or timing it. Experiment 12 asks you to confirm
  you have told IT before it starts.
- Experiment 13 registers a scheduled task for your account, with a logon
  trigger, and removes it about seven minutes later.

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
   your user folder, with a `probe` folder inside it.

2. **Start the kit.**

   ```
   cd $HOME\windows
   .\Invoke-WindowsExperiments.ps1
   ```

   It asks, for each experiment in turn, whether to run it; the default is
   no. To skip the questions, name the experiments:
   `.\Invoke-WindowsExperiments.ps1 -Experiments 9,10,11,12,13`.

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

4. **Answer the questions.** Pressing Enter on a yes or no question takes the
   default shown in capitals. When you go back to the PowerShell window to
   answer, click its title bar: a click inside the window starts a text
   selection, which pauses the kit until you press a key. Every wait gives up
   on its own after a time limit. At the end of each experiment it asks
   whether endpoint security showed anything; please describe it in general
   terms.

5. **Send the results.** The last line printed looks like
   `wormhole send "C:\Users\...\Desktop\tfii-experiments-20261214-101500.zip"`.
   Before running it you can open the results folder beside the zip and read
   every file. Then run that line and give the Mac the code
   (`wormhole receive` on the Mac).

## What each experiment asks of you

| Experiment | Time | What you do |
|---|---|---|
| 15 | about a minute | Read the policy count at `edge://policy` (and `chrome://policy`); two optional tests |
| 9 | about 10 minutes | Open about a dozen applications (a JetBrains IDE, a browser, a terminal, a Store application such as Calculator, an elevated one if you have one), minimise two, put one or two on another virtual desktop; check the list of windows it would publish; then for 150 seconds open, close, minimise, switch and retitle windows as it asks |
| 10 | about 10 minutes | Set up an ordinary, a minimised, an other desktop and (if you have one) an elevated window; pick each from a list by number; for each attempt, press Enter, click into another application within 8 seconds, leave the keyboard alone, then say what you saw |
| 11 | about a minute | Nothing |
| 12 | about 15 minutes | Confirm you told IT; double tap each modifier over an application of your choice and say what was in front and whether anything acted on it; optionally more rounds, an elevated application and the lock screen; a round at a comfortable pace; then press the key chords it registered, over 120 seconds |
| 13 | about 7 minutes | Confirm; then wait |
| 17 | 15 minutes to an hour | Set up browser windows (ordinary, minimised, private, another desktop); open 10 and then 100 tabs; read `edge://accessibility`; use tabs for 90 seconds while it listens |

Details of each:

- **Experiment 9.** The probe lists every top level window: its class, its
  program's file name (never its folder), whether it is visible, minimised,
  maximised or cloaked, which virtual desktop it is on, its owner, its tool
  window and other styles, its size and its program's integrity level. It
  works out which windows a publishing rule would keep and why the others
  would be left out, and shows you the kept ones to check. Then it watches
  window events (create, destroy, show, hide, title change, foreground,
  minimise, cloak, and the input desktop switch of the lock screen or UAC) and polls every window once a second,
  so a change with no matching event shows as a gap.
- **Experiment 10.** Each attempt starts the probe in the background, waits
  8 seconds while you make another application active, then calls
  `SetForegroundWindow`, or `ShowWindow` restore (for a minimised window)
  then `SetForegroundWindow`, and records what they returned and what was in
  front half a second later. A first control attempt runs while the
  PowerShell window is in front. No input is injected and no thread input is
  attached, so a refusal is recorded as Windows gives it.
- **Experiment 11.** The pipe's access list names only your account. The
  server reads each client's account from its token in two ways. Connections
  as the anonymous identity and with a restricted copy of your own token
  must be refused; another process also tries to take the pipe's name.
- **Experiment 12.** Only the presses of each round's own modifier within
  the round are kept, as key, press time, hold time and flags, with a count
  of other modifier presses; for the lock screen round, only whether a Left
  Control press arrived and whether the double tap was seen. On layouts
  with AltGr, the Left Control that Windows adds to each Right Alt press is
  skipped and only counted. The chords include ones Windows keeps for
  itself (Win+E, Win+L, Ctrl+Alt+Delete); press only those it says were
  registered, and skip any you would rather not press. If the security
  screen appears, press Esc. Last, one probe holds Ctrl+Alt+Space while a
  second tries to register it; that needs nothing from you.
- **Experiment 13.** The task, "tfii experiment 13 probe", runs the probe,
  which writes a start line into a folder inside the results folder. The kit
  kills it and waits up to two and a half minutes for a restart, then makes
  it exit with a failure code and waits again. The task is always removed,
  also after an error. If the kit is stopped before then (Ctrl+C, or the
  window closed), delete that task in Task Scheduler (Task Scheduler
  Library) and the `probe-build` folder in the results folder yourself.

## What is in the folder

| File | What it is |
|---|---|
| `Invoke-WindowsExperiments.ps1` | Asks which experiments to run, runs them in order (15, 9 to 13, 17) and makes one zip |
| `Invoke-Experiment09WindowEnumeration.ps1` | Experiment 9 alone; makes its own zip when run alone, as do the others |
| `Invoke-Experiment10BackgroundFocus.ps1` | Experiment 10 alone |
| `Invoke-Experiment11NamedPipe.ps1` | Experiment 11 alone |
| `Invoke-Experiment12KeyboardTriggers.ps1` | Experiment 12 alone |
| `Invoke-Experiment13ScheduledTask.ps1` | Experiment 13 alone |
| `Invoke-Experiment15Policies.ps1` | Experiment 15 alone |
| `Invoke-Experiment17BrowserTabs.ps1` | Experiment 17 alone; `-IncludeTitles` records tab titles in full |
| `ExperimentKitCommon.ps1` | Shared parts: results folder, questions with time limits, placeholders, building and running the probe, manifest, zip |
| `probe\*.cs` | The probe's C# source, one file per experiment plus the shared parts |
| `tests\*.ps1` | Checks run by continuous integration on Windows (parsing, file writes, the probe's build and modes against helper windows of their own, the redaction, the hook, the task's removal); not needed on the work machine, and not to be run there: some install a hook, send keys, open windows or register a task |

Each script says at its top what it does and what it changes.

## Optional tests in experiments 15 and 17, all off unless you say yes

- **Experiment 15:** an unsigned PowerShell script and an unsigned batch file,
  each printing one line, are written into the results folder, started once
  under the policy as it is, and deleted. One scheduled task for your own
  account, disabled, with no trigger and an action that would only open
  Notepad, is registered, never run, and removed at once.
- **Experiment 17:** opening blank tabs for the cost measurement, and selecting
  a tab that is not showing (in an open window, then a minimised one) to see
  whether the browser comes to the front with it.

## Results

The results folder (`tfii-experiments-` and a timestamp) goes on the Desktop,
or in your user folder if the Desktop is redirected (to OneDrive, say) or
cannot be written to. It holds readable JSON files, one per experiment run
(`experiment-09-window-enumeration.json`, `experiment-15-policies.json` and
so on), and `manifest.json` (kit version, which experiments you chose, the
probe build, scripts, start and end times, PowerShell version and language
mode). Each experiment's file lists every problem it met, under
`recordedProblems`, and your answers, under `authorAnswers`. The zip, made
beside the folder, holds only these JSON files: never the probe, its
sources, or any working file.

What is kept out or replaced, in every file:

- Names, the machine's name, domains, account SIDs, email addresses, profile
  and OneDrive paths, network servers and hosts become placeholders, in
  every value and every message, as a last pass before each file is written.
- Window and tab titles are kept only as a length, the kinds of characters
  in them and, in experiment 9, any invisible characters (zero width spaces,
  direction marks), unless you pick a title to keep in full. A kept title
  still goes through the last pass, so a domain in it becomes `<domain>`.
- Email addresses are replaced whole, and short 8.3 folder names
  (`JDOE-K~1`) become `<short name>`; a name joined to another by an
  underscore (`adm_` and the user name) is still found.
- The compiler's messages, if the probe does not build, keep file names
  only, never the folder the kit is in.
- Programs are recorded by file name only, never their folder, and only
  public software by name: any other program is `<other program N>` unless
  you choose to keep its name, and its window class is replaced with it.
- In experiment 11, every SID is recorded only as its kind
  (`<current user SID>`, `<logon session SID>` and so on).
- In experiment 12, no key other than the eight modifiers ever reaches the
  probe's memory, and only each round's own modifier's presses are recorded.
