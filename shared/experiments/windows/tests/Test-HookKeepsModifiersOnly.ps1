<#
Continuous integration only, on a GitHub runner: checks that the keyboard
hook probe of experiment 12 stores modifier keys and nothing else. While the
hook runs, this test presses and releases the letter A and then Left Shift
with SendInput, and requires that the probe's records hold Left Shift's down
and up and no other key. Injecting input is for this test alone: the kit
itself never sends a key. Writes only into a new folder under the temporary
folder, which is deleted at the end.

    powershell.exe -NoProfile -File tests\Test-HookKeepsModifiersOnly.ps1
#>

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version 2.0
. (Join-Path (Split-Path -Parent $PSScriptRoot) 'ExperimentKitCommon.ps1')

Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;

public static class TestKeyboardInput
{
    [StructLayout(LayoutKind.Sequential)]
    private struct KeyboardInput
    {
        public ushort VirtualKey;
        public ushort ScanCode;
        public uint Flags;
        public uint Time;
        public IntPtr ExtraInformation;
    }

    [StructLayout(LayoutKind.Sequential)]
    private struct MouseInput
    {
        public int HorizontalPosition;
        public int VerticalPosition;
        public uint MouseValue;
        public uint Flags;
        public uint Time;
        public IntPtr ExtraInformation;
    }

    // The mouse member makes the union as large as Windows expects.
    [StructLayout(LayoutKind.Explicit)]
    private struct InputUnion
    {
        [FieldOffset(0)] public MouseInput Mouse;
        [FieldOffset(0)] public KeyboardInput Keyboard;
    }

    [StructLayout(LayoutKind.Sequential)]
    private struct InputRecord
    {
        public uint Kind;
        public InputUnion Union;
    }

    [DllImport("user32.dll", SetLastError = true)]
    private static extern uint SendInput(uint inputCount, InputRecord[] inputs, int inputSize);

    // Sends one key down then up; returns how many events Windows accepted.
    public static uint PressKey(ushort virtualKey)
    {
        InputRecord[] inputs = new InputRecord[2];
        for (int inputIndex = 0; inputIndex < 2; inputIndex += 1)
        {
            inputs[inputIndex].Kind = 1;
            inputs[inputIndex].Union.Keyboard.VirtualKey = virtualKey;
            inputs[inputIndex].Union.Keyboard.Flags = inputIndex == 1 ? 2u : 0u;
        }
        return SendInput(2, inputs, Marshal.SizeOf(typeof(InputRecord)));
    }
}
'@

$letterKey = 0x41
$leftShiftKey = 0xA0
$failures = @()
$scratchFolderPath = Join-Path ([System.IO.Path]::GetTempPath()) ('tfii-hook-check-' + [guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $scratchFolderPath | Out-Null
$experimentSession = @{ ResultsFolderPath = $scratchFolderPath; Problems = @(); ProbeBuild = $null; ProbeBuildFolderPath = $null; ProbeExecutablePath = $null; ProbeBuildFolderRemoved = $null }
$experiment = Start-ExperimentRecord -ExperimentSession $experimentSession -ScriptName 'Test-HookKeepsModifiersOnly.ps1' -ResultFileName $null
try {
    $buildFacts = Get-ExperimentProbe -Experiment $experiment
    if (-not $buildFacts.built) { throw 'the probe did not build' }
    $hookProbe = Start-ProbeProcess -Experiment $experiment -ProbeArguments @('keyboard-hook', 'seconds=60')
    if (-not $hookProbe.Started) { throw ('the hook probe did not start: ' + $hookProbe.StartProblem) }
    $hookRecord = Wait-ProbeRecord -RunningProgram $hookProbe -RecordKind 'hook' -TimeLimitSeconds 20
    if ($null -eq $hookRecord -or -not $hookRecord['installed']) { $failures += 'the keyboard hook was not installed' }
    else {
        Start-Sleep -Milliseconds 500
        $letterAccepted = [TestKeyboardInput]::PressKey($letterKey)
        Start-Sleep -Milliseconds 200
        $shiftAccepted = [TestKeyboardInput]::PressKey($leftShiftKey)
        Start-Sleep -Milliseconds 500
        Write-Host ('SendInput accepted ' + $letterAccepted + ' letter events and ' + $shiftAccepted + ' Shift events')
        if ($letterAccepted -ne 2 -or $shiftAccepted -ne 2) { $failures += 'SendInput did not accept every event, so the check proves nothing' }
    }
    $hookRun = Complete-RedirectedProgram -Experiment $experiment -RunningProgram $hookProbe -TimeLimitSeconds 15 -StepName 'keyboard hook' -SendStop
    $modifierRecords = Select-ProbeRecords -ProbeRecords $hookRun.Records -RecordKind 'modifier'
    foreach ($modifierRecord in $modifierRecords) { Write-Host ('    modifier ' + ((Copy-ProbeRecord -ProbeRecord $modifierRecord) | ConvertTo-Json -Compress)) }
    $otherKeys = @($modifierRecords | Where-Object { $_['virtualKey'] -ne $leftShiftKey })
    $shiftDowns = @($modifierRecords | Where-Object { $_['virtualKey'] -eq $leftShiftKey -and $_['down'] })
    $shiftUps = @($modifierRecords | Where-Object { $_['virtualKey'] -eq $leftShiftKey -and -not $_['down'] })
    if ($otherKeys.Count -gt 0) { $failures += ('the hook stored ' + $otherKeys.Count + ' events of keys other than Left Shift') }
    if ($shiftDowns.Count -ne 1 -or $shiftUps.Count -ne 1) { $failures += ('the hook stored ' + $shiftDowns.Count + ' Shift downs and ' + $shiftUps.Count + ' ups, not one of each') }
    if (@($hookRun.Lines | Where-Object { $_ -match ('virtualKey=' + $letterKey + '(\t|$)') }).Count -gt 0) { $failures += 'the letter key appears in the probe''s output' }
}
finally {
    Remove-ExperimentProbe -ExperimentSession $experimentSession
    Remove-Item -LiteralPath $scratchFolderPath -Recurse -Force -ErrorAction SilentlyContinue
}
if ($failures.Count -gt 0) {
    foreach ($failure in $failures) { Write-Host ('FAILED: ' + $failure) }
    exit 1
}
Write-Host 'the hook stored Left Shift and nothing else'
exit 0
