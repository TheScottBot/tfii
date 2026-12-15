// Experiment 12's triggers (WD18). The low level keyboard hook keeps only the
// eight modifier keys: its callback reads the key code, and any other key is
// passed on at once without being stored, counted or timed. The hot key mode
// registers the chords the kit names and records what registration reports
// and which chords arrive.

using System;
using System.Collections.Generic;
using System.Globalization;
using System.Runtime.InteropServices;

namespace TfiiExperimentProbe
{
    internal static class KeyboardProbe
    {
        private const int EventCapacity = 20000;
        private const int DeliveryCapacity = 1000;
        internal const uint NoRepeat = 0x4000;
        private const int FlagExtended = 0x01;
        private const int FlagLowerIntegrityInjected = 0x02;
        internal const int FlagInjected = 0x10;
        private const int LeftControlKey = 0xA2;
        private const int AltGrControlScanCode = 0x21D;

        // Left and right Shift, Control and Alt, then left and right Windows.
        internal static readonly int[] ModifierKeys = { 0xA0, 0xA1, 0xA2, 0xA3, 0xA4, 0xA5, 0x5B, 0x5C };

        private static readonly int[] StoredKeys = new int[EventCapacity];
        private static readonly bool[] StoredDowns = new bool[EventCapacity];
        private static readonly int[] StoredScanCodes = new int[EventCapacity];
        private static readonly int[] StoredFlags = new int[EventCapacity];
        private static readonly long[] StoredTimes = new long[EventCapacity];
        private static int storedCount;
        private static int overflowCount;
        private static int altGrControlSkippedCount;
        private static IntPtr keyboardHook;
        private static LowLevelKeyboardCallback keyboardCallback;

        internal static void WatchModifiers(ProbeOutput output, ProbeArguments probeArguments)
        {
            long timeLimitSeconds = probeArguments.Number("seconds", 1800);
            keyboardCallback = OnKey;
            keyboardHook = NativeMethods.SetWindowsHookEx(NativeMethods.LowLevelKeyboardHook, keyboardCallback, NativeMethods.GetModuleHandle(null), 0);
            int installError = keyboardHook == IntPtr.Zero ? Marshal.GetLastWin32Error() : 0;
            ProgramFacts ownFacts = ProgramFacts.ForProcess((uint)System.Diagnostics.Process.GetCurrentProcess().Id);
            output.Write("hook",
                "installed", keyboardHook != IntPtr.Zero,
                "errorCode", installError,
                "errorText", installError != 0 ? Win32Error.Describe(installError) : null,
                "probeIntegrityText", ownFacts.IntegrityText,
                "unixMilliseconds", ProbeClock.UnixMilliseconds());
            if (keyboardHook == IntPtr.Zero)
            {
                return;
            }
            try
            {
                MessageLoop.RunUntilStopped(timeLimitSeconds, null);
            }
            finally
            {
                NativeMethods.UnhookWindowsHookEx(keyboardHook);
            }
            for (int eventIndex = 0; eventIndex < storedCount; eventIndex += 1)
            {
                int keyFlags = StoredFlags[eventIndex];
                output.Write("modifier",
                    "virtualKey", StoredKeys[eventIndex],
                    "down", StoredDowns[eventIndex],
                    "scanCode", StoredScanCodes[eventIndex],
                    "extended", (keyFlags & FlagExtended) != 0,
                    "injected", (keyFlags & FlagInjected) != 0,
                    "lowerIntegrityInjected", (keyFlags & FlagLowerIntegrityInjected) != 0,
                    "unixMilliseconds", StoredTimes[eventIndex]);
            }
            output.Write("hookSummary", "stored", storedCount, "overflow", overflowCount, "altGrControlSkipped", altGrControlSkippedCount, "unixMilliseconds", ProbeClock.UnixMilliseconds());
        }

        private static IntPtr OnKey(int hookCode, IntPtr messageKind, IntPtr keyInformation)
        {
            if (hookCode >= 0)
            {
                // KBDLLHOOKSTRUCT: key code, scan code, flags, time.
                int virtualKey = Marshal.ReadInt32(keyInformation, 0);
                if (Array.IndexOf(ModifierKeys, virtualKey) >= 0)
                {
                    int scanCode = Marshal.ReadInt32(keyInformation, 4);
                    int keyFlags = Marshal.ReadInt32(keyInformation, 8);
                    // On AltGr layouts Windows sends a synthetic Left Control
                    // with each Right Alt event; it is not a key the author
                    // pressed, and it would sit between two Right Alt taps.
                    if (virtualKey == LeftControlKey && (scanCode == AltGrControlScanCode || (keyFlags & FlagInjected) != 0))
                    {
                        altGrControlSkippedCount += 1;
                    }
                    else if (storedCount < EventCapacity)
                    {
                        long messageValue = messageKind.ToInt64();
                        StoredKeys[storedCount] = virtualKey;
                        StoredDowns[storedCount] = messageValue == NativeMethods.WindowMessageKeyDown || messageValue == NativeMethods.WindowMessageSystemKeyDown;
                        StoredScanCodes[storedCount] = scanCode;
                        StoredFlags[storedCount] = keyFlags;
                        StoredTimes[storedCount] = ProbeClock.UnixMilliseconds();
                        storedCount += 1;
                    }
                    else
                    {
                        overflowCount += 1;
                    }
                }
            }
            return NativeMethods.CallNextHookEx(keyboardHook, hookCode, messageKind, keyInformation);
        }

        // Each chord argument is identifier:modifiers:virtual key, in decimal,
        // with the modifiers as RegisterHotKey takes them.
        internal static void RegisterChords(ProbeOutput output, ProbeArguments probeArguments)
        {
            long timeLimitSeconds = probeArguments.Number("seconds", 300);
            List<int> registeredIds = new List<int>();
            foreach (string chordText in probeArguments.All("chord"))
            {
                string[] chordParts = chordText.Split(':');
                int chordId;
                uint chordModifiers;
                uint chordKey;
                if (chordParts.Length != 3
                    || !int.TryParse(chordParts[0], NumberStyles.Integer, CultureInfo.InvariantCulture, out chordId)
                    || !uint.TryParse(chordParts[1], NumberStyles.Integer, CultureInfo.InvariantCulture, out chordModifiers)
                    || !uint.TryParse(chordParts[2], NumberStyles.Integer, CultureInfo.InvariantCulture, out chordKey))
                {
                    output.Write("registration", "chordText", chordText, "registered", false, "reasonText", "the chord argument could not be read");
                    continue;
                }
                bool registered = NativeMethods.RegisterHotKey(IntPtr.Zero, chordId, chordModifiers | NoRepeat, chordKey);
                int registerError = registered ? 0 : Marshal.GetLastWin32Error();
                output.Write("registration",
                    "chordId", chordId,
                    "registered", registered,
                    "errorCode", registerError,
                    "errorText", registerError != 0 ? Win32Error.Describe(registerError) : null);
                if (registered)
                {
                    registeredIds.Add(chordId);
                }
            }
            output.Write("ready", "registeredCount", registeredIds.Count);
            List<long> deliveredIds = new List<long>();
            List<long> deliveredTimes = new List<long>();
            try
            {
                MessageLoop.RunUntilStopped(timeLimitSeconds, delegate (ThreadMessage message)
                {
                    if (message.MessageKind == NativeMethods.WindowMessageHotKey && deliveredIds.Count < DeliveryCapacity)
                    {
                        deliveredIds.Add(message.WordParameter.ToInt64());
                        deliveredTimes.Add(ProbeClock.UnixMilliseconds());
                    }
                });
            }
            finally
            {
                foreach (int registeredId in registeredIds)
                {
                    NativeMethods.UnregisterHotKey(IntPtr.Zero, registeredId);
                }
            }
            for (int deliveryIndex = 0; deliveryIndex < deliveredIds.Count; deliveryIndex += 1)
            {
                output.Write("delivery", "chordId", deliveredIds[deliveryIndex], "unixMilliseconds", deliveredTimes[deliveryIndex]);
            }
        }
    }
}
