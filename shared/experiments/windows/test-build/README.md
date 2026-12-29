# tfii Windows test build: the first try by hand

This folder holds a release build of three tfii programs for Windows and
four scripts to try them together on your Windows machine, before the
Windows panel or an installer exist:

- `tfiid.exe`, the daemon, which keeps the list of your windows and
  answers searches;
- `tfii-provider-win32-windows.exe`, the Windows window provider, which
  tells the daemon about your windows and brings one to the front when
  asked;
- `tfii.exe`, the command line client.

It needs only Windows PowerShell 5.1, which Windows has built in. Nothing
is installed, nothing needs administrator rights, and no setting, registry
value or scheduled task is changed. The daemon takes no configuration file,
so none is written. Everything the scripts write stays in this folder,
apart from the results folder and zip of step 4.

This is a first try, not the WE11 author gate: that gate (windows from at
least ten applications found and focused) is for later.

What IT may see: three unsigned programs started from this folder, a named
pipe that only your account may open, and the provider's window event hook
(`SetWinEventHook`, which hears windows open, close and change; it is not a
keyboard hook and sees no keys). If you told IT about the experiment kit,
this is the same kind of thing. If the machine logs the command line of each
program that starts, as many managed ones do, the words you type to find a
window are in it, since they are passed to `tfii.exe`: choose words you would
not mind IT reading, and none from a private or confidential window.

## Bringing the kit across

The kit comes from the Mac by magic-wormhole, already installed on the
Windows machine, as the experiment kit does: the Mac sends the folder
`tfii-windows-test-build`, which holds `ExperimentKitCommon.ps1` and this
`test-build` folder. Do not fetch it with a browser instead: a browser
marks downloaded files as coming from the internet, and the execution
policy then refuses the unsigned scripts. Coming by wormhole they carry no
such mark, so a policy meant to stop unsigned scripts from the internet does
not see them. If that is what your organisation's policy is for, ask IT
before you run them.

On Windows, open **Windows PowerShell** from the Start menu (an ordinary
window, not as administrator), then:

```
cd $HOME
wormhole receive
```

Type the code the Mac shows, then answer `y` when wormhole asks whether to
accept the folder. Then go into the kit's folder:

```
cd $HOME\tfii-windows-test-build\test-build
```

## The four steps

In that folder, run:

1. `.\Start-TestBuild.ps1` starts the daemon and then the window provider
   in the background, with no window, and says plainly what is running.
2. `.\Invoke-TestBuildTry.ps1` asks you to set up Notepad, a minimised
   Explorer window and a browser window (on another virtual desktop if you
   use them), then runs `tfii providers`, `tfii list`, and for each window
   `tfii search` with words you choose and, when they find exactly that
   window, `tfii focus --only-match`, and asks whether the window came to
   the front. You can run it more than once.
3. `.\Stop-TestBuild.ps1` stops the two programs step 1 started, and
   nothing else.
4. `.\Save-TestBuildBundle.ps1` makes one zip of the results and prints the
   `wormhole send` line to send it; run that line and give the Mac the
   code.

If PowerShell refuses to run the scripts because running scripts is
disabled or they are not signed, do not change the execution policy; say
so, as with the experiment kit. If Windows or endpoint security refuses to
start one of the programs, step 1 records that and stops cleanly, stopping
anything it had already started; step 4 still gathers the record.

When you go back to the PowerShell window to answer a question, click its
title bar: a click inside the window starts a selection, which pauses the
script until you press a key. Every question gives up on its own after a
time limit.

## What is recorded, and what is not

- Each command's exit code and output, with every window title, context
  line and other window text kept only as its length and the kinds of
  characters in it. Program names are kept only for public software
  (Notepad, Explorer, the browsers and the like), as in the experiment kit.
- The words you type to find a window, only as their length, unless you
  say yes to keeping them; and then what tfii says on standard error about
  that search or focus, only as its length too, since it can repeat part of
  the words.
- Your yes or no answers, and the one free text answer, which please give
  in general terms.
- The daemon's and the provider's standard error: structured lines of
  categories and counts, never a title.
- The build's description, the programs' sizes and SHA-256 digests, and
  Windows' version number.

Names, the machine's name, the domain, account identifiers and profile
paths become placeholders in every file, by the experiment kit's own
redaction. You can read every file in the results folder before sending
the zip.

## What is in the folder

| File | What it is |
|---|---|
| `Start-TestBuild.ps1` | Step 1 |
| `Invoke-TestBuildTry.ps1` | Step 2 |
| `Stop-TestBuild.ps1` | Step 3 |
| `Save-TestBuildBundle.ps1` | Step 4 |
| `TestBuildCommon.ps1` | The parts the four share; it uses `ExperimentKitCommon.ps1` in the folder above for the questions, the redaction and the zip |
| `build-info.json` | Which commit and toolchain built the programs |
| `processes.json` | Written by step 1 while the programs run: their process ids and start times; removed by step 3 |
| `attempts\` | Written by the scripts: one folder per start, holding the programs' standard error and the record of each step |

The programs and `build-info.json` come from the `windows-test-build`
workflow, which builds them in release from one commit; they are not in
the repository.

## Tests

`tests\Test-TestBuildKit.ps1`, one folder up, checks the scripts' portable
logic on Windows continuous integration: the process record, that stop
touches only recorded processes still holding their recorded start time,
that the bundle holds no title, name or path, and that every path the kit
writes lies inside its folder. The experiment kit's parse and file write
checks cover these scripts too. What only a person at the machine can
check is the try itself.
