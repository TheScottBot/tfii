# Windows experiment kit: experiments 9 to 13, 15 and 17, and the rerun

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

**The rerun** (`-Rerun`) repeats experiments 9, 10, 12 and 13 with further
questions; see [The rerun](#the-rerun) below.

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
for itself, except in the rerun of experiment 12, where it shows one small
window titled "tfii experiment probe window" for two seconds after each
trigger, to see whether that window can come to the front. If the compiler is missing, or the probe is refused (application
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
- In the rerun: experiment 10's rerun opens a small window of its own,
  "tfii experiment consumer", and compiles its calls to
  `AllowSetForegroundWindow` with `Add-Type`, which PowerShell logs as
  suspicious content (event 4104); **experiment 12's rerun installs the low
  level keyboard hook again**, twice (the modifiers only hook of experiment
  12, then a second that watches for a Right Shift double tap and keeps
  nothing but the time of the last Right Shift press), and asks you to
  confirm you have told IT; experiment 13's rerun registers a task for your
  account with a logon trigger and a trigger that repeats every minute,
  starts it, kills its program, and removes it about six minutes later.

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

   For the rerun, the whole of it in one line:

   ```
   .\Invoke-WindowsExperiments.ps1 -Rerun -Experiments 9,10,12,13
   ```

   or `.\Invoke-WindowsExperiments.ps1 -Rerun` to be asked about each.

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
| 9, rerun | about 8 minutes | Open a Store application (Calculator) and a window to move; pick both from a list; move that window to another virtual desktop when asked; check the list again; then for 120 seconds open and close windows as it asks |
| 10, rerun | about 15 minutes | Set up an ordinary, a minimised, an other desktop and (if you have one) an elevated window where typing three letters does no harm; pick each by number; for each of three grants, click into another application, then the button of the small "tfii experiment consumer" window, then type three letters without clicking and say where they appeared |
| 12, rerun | about 10 minutes | Confirm you told IT; double tap Right Shift five times at a comfortable pace, and optionally over an elevated application; press each registered chord once and answer yes or no; then press Ctrl+Alt+Space once, and double tap Right Shift once, over another application, and say whether the small window came to the front |
| 13, rerun | about 6 minutes | Confirm; then wait |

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

## The rerun

Each rerun asks the questions below, and reuses its experiment's code where
it can.

- **Experiment 9, rerun.** The kit surveys the windows, you pick from the
  list the window you will move to another virtual desktop and the Store
  application, move the window when asked, and the kit surveys again. It
  records the moved window before and after (cloaked value, whether the
  documented desktop query placed it and what that query returned, whether
  the publishing rule would publish it), what the desktop query returned
  for every visible window, and each Store application frame with the
  program of the core window it hosts, which is the application a
  published window must name. Then a 120 second event watch counts the
  changes the poll sees for the windows the publishing rule would publish
  only: windows that appeared or went, matched to a create or destroy
  event, and windows that became or stopped being publishable, matched to
  an event a provider would act on. The probe's matching of appeared and
  disappeared windows is fixed: each event is kept for its window before
  the top level test (a create can arrive after its window has gone), and
  a destroy counts when either of the last two polls knew the window. It
  also counts the windows where the probe's own copy of the publishing
  rule, which the watch uses, disagrees with the kit's.
- **Experiment 10, rerun.** Can a windowless provider bring a window to
  the front when the consumer in front grants it the right first? That is
  the path tfii means to use. For each chosen window and each of three
  grants, the kit starts the windowless probe as the provider, which
  waits, and opens a small window of its own, "tfii experiment consumer",
  with one button; you click into another application, then click that
  button. The small window, as the consumer, then calls
  `AllowSetForegroundWindow` with the provider's process id, or with
  `ASFW_ANY`, or grants nothing (the control), and signals the provider,
  which restores the window if it is minimised, calls
  `SetForegroundWindow`, and checks every 50 ms for up to half a second
  whether the window is in front (`GetForegroundWindow`) and not minimised
  (`IsIconic`); the small window then closes. The kit records which
  program held the foreground when it granted, whether that was the small
  window, and what the grant returned. The PowerShell console is not the
  consumer, since its window and keyboard belong to the console host or
  Windows Terminal rather than to PowerShell. You then type
  three letters without clicking: the kit records whether any reached its
  own window (never the letters themselves), and you say where they
  appeared. Choose windows where three stray letters do no harm, and delete
  them afterwards.
- **Experiment 12, rerun.** Two Right Shift rounds with experiment 12's
  modifiers only hook: five double taps at a comfortable pace, and, if you
  have one, double taps over an elevated application, which asks whether
  the hook sees Right Shift while an elevated window is in front. Then experiment 12's chords are registered and, chord by chord
  with Ctrl+Alt+Space first, you press the chord over an application and
  answer yes or no: did that application, or Windows, also act on it? Last,
  the summon test: a probe that has just received Ctrl+Alt+Space, and then
  one that has just seen a Right Shift double tap (two presses within
  350 ms, no other modifier between), shows a small window of its own,
  calls `SetForegroundWindow`, and records half a second later whether that
  window is in front; it closes the window two seconds later.
- **Experiment 13, rerun.** The task, "tfii experiment 13 rerun probe", has
  a logon trigger and a time trigger repeating every minute with no end,
  `MultipleInstances` IgnoreNew and no execution time limit (`PT0S`); the
  kit records what Task Scheduler stored. It starts the task, starts it
  again at once and waits through a repetition (a running instance must
  not be duplicated), kills the probe, and waits up to two and a half
  minutes for a start. The task is always removed and checked gone. Both
  triggers expire 30 minutes after the task is registered, so a task left
  behind by a stopped kit stops starting the probe, at logon too; if the kit is
  stopped before it removes the task, delete it in Task Scheduler (Task
  Scheduler Library) and the `probe-build` folder yourself.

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
| `Invoke-Rerun09WindowEnumeration.ps1` | The rerun of experiment 9 alone; it, and each rerun below, uses its experiment's script for the parts they share |
| `Invoke-Rerun10ConsumerFocus.ps1` | The rerun of experiment 10 alone |
| `Invoke-Rerun12KeyboardTriggers.ps1` | The rerun of experiment 12 alone |
| `Invoke-Rerun13ScheduledTaskRepetition.ps1` | The rerun of experiment 13 alone |
| `ExperimentKitCommon.ps1` | Shared parts: results folder, questions with time limits, placeholders, building and running the probe, manifest, zip |
| `probe\*.cs` | The probe's C# source, one file per experiment plus the shared parts |
| `test-build\` | Not an experiment: the scripts of the Windows test build (T25), which start, try, stop and bundle a release build of tfii itself; see `test-build\README.md`. They use this kit's shared parts |
| `tests\*.ps1` | Checks run by continuous integration on Windows (parsing, file writes, the probe's build and modes against helper windows of their own, the redaction, the hook, the task's removal, and the reruns' modes and task); not needed on the work machine, and not to be run there: some install a hook, send keys, open windows or register and start a task. See [Continuous integration](#continuous-integration) |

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
so on, and for the rerun `rerun-09-window-enumeration.json`,
`rerun-10-consumer-focus.json`, `rerun-12-keyboard-triggers.json` and
`rerun-13-scheduled-task-repetition.json`), and `manifest.json` (kit
version, whether it was the rerun, which experiments you chose, the probe
build, scripts, start and end times, PowerShell version and language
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
- In error messages and names read from outside the kit, a path outside
  the profile loses its folders: a drive rooted path becomes `<path>`,
  keeping a final file name such as `tfiid.exe`, and a network path becomes
  `<network path>`; a pipe name stays.
- Programs are recorded by file name only, never their folder, and only
  public software by name: any other program is `<other program N>` unless
  you choose to keep its name, and its window class is replaced with it.
- In experiment 11, every SID is recorded only as its kind
  (`<current user SID>`, `<logon session SID>` and so on).
- In experiment 12, no key other than the eight modifiers ever reaches the
  probe's memory, and only each round's own modifier's presses are recorded.
- Window class names are kept only for public software; the dotted class
  names Windows gives its own windows (`Windows.UI.Core.CoreWindow` and the
  like, each label capitalised) are kept as they are rather than read as a
  domain.
- In experiment 10's rerun, the letters you type are never recorded, only
  whether any reached the kit's window.

## Continuous integration

The stage `experiment-kit` of `.githooks/checks.sh`, run by the
`experiment-kit` job on a Windows runner: every script parsed by Windows
PowerShell 5.1 and PowerShell 7 (`Test-KitParse.ps1`), no file write
outside the allowed ones (`Test-KitWrites.ps1`), the probe built by the
kit's own build function (`Test-ProbeBuild.ps1`), the redaction and the
title description (`Test-KitFunctions.ps1`), and the test build kit's
process record, stop, output and bundle (`Test-TestBuildKit.ps1`), with
hidden PowerShell processes of the test's own. On a runner only, since they
install a keyboard hook, send keys, open windows and register tasks:

| Test | What it checks |
|---|---|
| `Test-ProbeModes.ps1` | Experiments 9 to 12's probe modes against helper windows of the test's own |
| `Test-HookKeepsModifiersOnly.ps1` | The hook stores Left Shift and not a letter sent with it |
| `Test-ScheduledTaskCleanup.ps1` | Experiment 13 removes its task after a planted failure |
| `Test-RerunModes.ps1` | The probe's publishing rule agrees with the kit's on every window; the watch's counts for published windows as helpers come and go, with a destroyed helper's going matched by its destroy event; rerun 10's consumer window, pressed by the test, granting to the provider's process, to any process (`ASFW_ANY`) and not at all, the provider restoring a minimised helper after each, and giving up without go; rerun 12's summon window after Ctrl+Alt+Space and after a Right Shift double tap, closed by its own timer, and no double tap from taps too far apart or with Left Shift between; every probe stopped at the end |
| `Test-RerunScheduledTask.ps1` | Rerun 13 with a real task: removed after a planted failure; stored with both triggers, each with an end boundary, a repetition every minute with no end, IgnoreNew and PT0S; started, not duplicated by a second start or a repetition; killed; removed, with no probe left |

`HelperWindow.ps1`, `KeyboardInput.ps1` and `TaskPresence.ps1` are the
tests' shared helpers. What needs a person, or a machine set up as the
work machine is, cannot run there and is checked only by the run itself:
another virtual desktop (the runner has one desktop, and making another
needs the shell's keys or an undocumented interface), a Store application
(the runner has none), an elevated window, which application was in front
or also acted on a chord, and where typed letters land. Whether a window
reaches the front on the runner is printed as a finding, not checked, since
it depends on the runner's session; so is whether the rerun's task starts
again after the kill.
