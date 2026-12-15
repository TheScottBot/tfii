<#
For the continuous integration tests only: sends keys with SendInput, so
the hook and hot key tests can press keys on a runner where no one is at
the keyboard. Injecting input is for these tests alone: the kit itself
never sends a key. Dot source it, then:

    [TestKeyboardInput]::PressKey(0xA0)          # Left Shift down and up
    [TestKeyboardInput]::SendKey(0xA2, $false)   # Left Control down

Each call returns how many events Windows accepted. Writes nothing.
#>

if ($null -eq ('TestKeyboardInput' -as [type])) {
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
        return SendKey(virtualKey, false) + SendKey(virtualKey, true);
    }

    // Sends one key down, or up, alone, for chords; returns how many events
    // Windows accepted.
    public static uint SendKey(ushort virtualKey, bool keyUp)
    {
        InputRecord[] inputs = new InputRecord[1];
        inputs[0].Kind = 1;
        inputs[0].Union.Keyboard.VirtualKey = virtualKey;
        inputs[0].Union.Keyboard.Flags = keyUp ? 2u : 0u;
        return SendInput(1, inputs, Marshal.SizeOf(typeof(InputRecord)));
    }
}
'@
}
