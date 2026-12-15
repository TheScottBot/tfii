// The rerun of experiment 12's summon test (WE12): whether a windowless
// process that has just received a hot key, or seen a Right Shift double tap
// through its low level keyboard hook, can bring a window of its own to the
// front. On each summon it creates one small window, shows it, calls
// SetForegroundWindow once, records after a short wait whether the window is
// in front, and destroys it two seconds later.
//
// The hook here reads only whether a key is one of the eight modifiers, as
// experiment 12's does; it keeps the time of the last Right Shift press and
// nothing else, and passes every key on at once. A double tap is two Right
// Shift presses within 350 ms (the specification's default), the first held
// no longer than a tap, with no other modifier pressed between; the summon
// starts on the second press.

using System;
using System.Runtime.InteropServices;

namespace TfiiExperimentProbe
{
    internal static class SummonProbe
    {
        private const string WindowClassName = "TfiiExperimentSummonWindow";
        private const string WindowTitle = "tfii experiment probe window";
        private const uint SummonMessage = NativeMethods.WindowMessageApplication + 1;
        private const uint CaptionAndSystemMenu = 0x00C80000;
        private const int DefaultPosition = unchecked((int)0x80000000);
        private const int WindowWidth = 360;
        private const int WindowHeight = 120;
        private const int SystemWindowColour = 5;
        private const int HotKeyIdentifier = 1;
        private const int RightShiftKey = 0xA1;
        private const long DoubleTapIntervalMilliseconds = 350;
        private const long TapHoldLimitMilliseconds = 400;
        // Bounds the windows one run can show, whatever arrives.
        private const int SummonLimit = 10;

        private static ProbeOutput summonOutput;
        private static uint loopThreadId;
        private static long settleMilliseconds;
        private static long showMilliseconds;
        private static WindowProcedure windowProcedure;
        private static LowLevelKeyboardCallback summonKeyboardCallback;
        private static IntPtr summonHook;
        private static IntPtr summonWindow;
        private static UIntPtr settleTimer;
        private static UIntPtr closeTimer;
        private static long summonedAt;
        private static int summonCount;
        private static int ignoredSummonCount;
        private static int doubleTapCount;
        private static int injectedDoubleTapCount;
        private static bool rightShiftHeld;
        private static long rightShiftDownAt = -1;
        private static long firstTapDownAt = -1;

        // Registers one chord (Ctrl+Alt+Space unless named otherwise, with
        // the modifiers as RegisterHotKey takes them) and summons on each
        // delivery until stopped.
        internal static void SummonOnHotKey(ProbeOutput output, ProbeArguments probeArguments)
        {
            bool classRegistered = Prepare(output, probeArguments);
            uint chordModifiers = (uint)probeArguments.Number("modifiers", 3);
            uint chordKey = (uint)probeArguments.Number("key", 0x20);
            bool registered = NativeMethods.RegisterHotKey(IntPtr.Zero, HotKeyIdentifier, chordModifiers | KeyboardProbe.NoRepeat, chordKey);
            int registerError = registered ? 0 : Marshal.GetLastWin32Error();
            output.Write("ready", "triggerText", "hotKey", "armed", registered && classRegistered, "errorCode", registerError, "windowClassRegistered", classRegistered, "unixMilliseconds", ProbeClock.UnixMilliseconds());
            if (!registered)
            {
                return;
            }
            try
            {
                RunSummonLoop(probeArguments);
            }
            finally
            {
                NativeMethods.UnregisterHotKey(IntPtr.Zero, HotKeyIdentifier);
                CloseSummonWindow("stop");
            }
            WriteSummary("hotKey");
        }

        // Installs the hook and summons on each Right Shift double tap until
        // stopped.
        internal static void SummonOnDoubleTap(ProbeOutput output, ProbeArguments probeArguments)
        {
            bool classRegistered = Prepare(output, probeArguments);
            summonKeyboardCallback = OnSummonKey;
            summonHook = NativeMethods.SetWindowsHookEx(NativeMethods.LowLevelKeyboardHook, summonKeyboardCallback, NativeMethods.GetModuleHandle(null), 0);
            int installError = summonHook == IntPtr.Zero ? Marshal.GetLastWin32Error() : 0;
            output.Write("ready", "triggerText", "doubleTap", "armed", summonHook != IntPtr.Zero && classRegistered, "errorCode", installError, "windowClassRegistered", classRegistered, "unixMilliseconds", ProbeClock.UnixMilliseconds());
            if (summonHook == IntPtr.Zero)
            {
                return;
            }
            try
            {
                RunSummonLoop(probeArguments);
            }
            finally
            {
                NativeMethods.UnhookWindowsHookEx(summonHook);
                CloseSummonWindow("stop");
            }
            WriteSummary("doubleTap");
        }

        private static bool Prepare(ProbeOutput output, ProbeArguments probeArguments)
        {
            summonOutput = output;
            loopThreadId = NativeMethods.GetCurrentThreadId();
            settleMilliseconds = probeArguments.Number("settle", 500);
            showMilliseconds = probeArguments.Number("show", 2000);
            windowProcedure = OnWindowMessage;
            WindowClass windowClass = new WindowClass();
            windowClass.Procedure = windowProcedure;
            windowClass.Instance = NativeMethods.GetModuleHandle(null);
            windowClass.Background = new IntPtr(SystemWindowColour + 1);
            windowClass.ClassName = WindowClassName;
            return NativeMethods.RegisterClassW(ref windowClass) != 0;
        }

        private static void RunSummonLoop(ProbeArguments probeArguments)
        {
            MessageLoop.RunUntilStopped(probeArguments.Number("seconds", 300), delegate (ThreadMessage message)
            {
                if (message.MessageKind == NativeMethods.WindowMessageHotKey || message.MessageKind == SummonMessage)
                {
                    Summon();
                }
                else if (message.MessageKind == NativeMethods.WindowMessageTimer && message.WordParameter.ToInt64() == (long)settleTimer.ToUInt64())
                {
                    RecordActivation();
                }
                else if (message.MessageKind == NativeMethods.WindowMessageTimer && message.WordParameter.ToInt64() == (long)closeTimer.ToUInt64())
                {
                    CloseSummonWindow("timer");
                }
            });
        }

        private static IntPtr OnWindowMessage(IntPtr windowHandle, uint messageKind, IntPtr wordParameter, IntPtr longParameter)
        {
            return NativeMethods.DefWindowProcW(windowHandle, messageKind, wordParameter, longParameter);
        }

        private static IntPtr OnSummonKey(int hookCode, IntPtr messageKind, IntPtr keyInformation)
        {
            if (hookCode >= 0)
            {
                int virtualKey = Marshal.ReadInt32(keyInformation, 0);
                if (Array.IndexOf(KeyboardProbe.ModifierKeys, virtualKey) >= 0)
                {
                    long messageValue = messageKind.ToInt64();
                    bool keyDown = messageValue == NativeMethods.WindowMessageKeyDown || messageValue == NativeMethods.WindowMessageSystemKeyDown;
                    bool injected = (Marshal.ReadInt32(keyInformation, 8) & KeyboardProbe.FlagInjected) != 0;
                    TrackDoubleTap(virtualKey, keyDown, injected, ProbeClock.UnixMilliseconds());
                }
            }
            return NativeMethods.CallNextHookEx(summonHook, hookCode, messageKind, keyInformation);
        }

        // The summon is posted, not shown here: a hook callback must return
        // quickly, or Windows delays every key press and may drop the hook.
        private static void TrackDoubleTap(int virtualKey, bool keyDown, bool injected, long eventAt)
        {
            if (virtualKey != RightShiftKey)
            {
                if (keyDown)
                {
                    firstTapDownAt = -1;
                }
                return;
            }
            if (!keyDown)
            {
                rightShiftHeld = false;
                if (eventAt - rightShiftDownAt > TapHoldLimitMilliseconds)
                {
                    firstTapDownAt = -1;
                }
                return;
            }
            if (rightShiftHeld)
            {
                return;
            }
            rightShiftHeld = true;
            rightShiftDownAt = eventAt;
            if (firstTapDownAt >= 0 && eventAt - firstTapDownAt <= DoubleTapIntervalMilliseconds)
            {
                firstTapDownAt = -1;
                doubleTapCount += 1;
                injectedDoubleTapCount += injected ? 1 : 0;
                NativeMethods.PostThreadMessage(loopThreadId, SummonMessage, IntPtr.Zero, IntPtr.Zero);
                return;
            }
            firstTapDownAt = eventAt;
        }

        private static void Summon()
        {
            if (summonWindow != IntPtr.Zero || summonCount >= SummonLimit)
            {
                ignoredSummonCount += 1;
                return;
            }
            summonCount += 1;
            summonedAt = ProbeClock.UnixMilliseconds();
            ProgramFacts foregroundBefore = ProgramFacts.ForProcess(WindowSurvey.ProcessOf(NativeMethods.GetForegroundWindow()));
            summonWindow = NativeMethods.CreateWindowExW(0, WindowClassName, WindowTitle, CaptionAndSystemMenu, DefaultPosition, DefaultPosition, WindowWidth, WindowHeight, IntPtr.Zero, IntPtr.Zero, NativeMethods.GetModuleHandle(null), IntPtr.Zero);
            int createError = summonWindow == IntPtr.Zero ? Marshal.GetLastWin32Error() : 0;
            bool setForegroundReturned = false;
            int setForegroundError = 0;
            if (summonWindow != IntPtr.Zero)
            {
                NativeMethods.ShowWindow(summonWindow, NativeMethods.ShowWindowShow);
                NativeMethods.SetLastError(0);
                setForegroundReturned = NativeMethods.SetForegroundWindow(summonWindow);
                setForegroundError = Marshal.GetLastWin32Error();
                settleTimer = NativeMethods.SetTimer(IntPtr.Zero, UIntPtr.Zero, (uint)settleMilliseconds, IntPtr.Zero);
            }
            summonOutput.Write("summon",
                "summonNumber", summonCount,
                "windowCreated", summonWindow != IntPtr.Zero,
                "createError", createError,
                "foregroundBeforeProgramText", foregroundBefore.ProgramText,
                "setForegroundReturned", setForegroundReturned,
                "setForegroundError", setForegroundError,
                "unixMilliseconds", summonedAt);
        }

        private static void RecordActivation()
        {
            NativeMethods.KillTimer(IntPtr.Zero, settleTimer);
            settleTimer = UIntPtr.Zero;
            IntPtr foregroundWindow = NativeMethods.GetForegroundWindow();
            summonOutput.Write("activation",
                "summonNumber", summonCount,
                "windowInFront", foregroundWindow != IntPtr.Zero && foregroundWindow == summonWindow,
                "windowMinimised", NativeMethods.IsIconic(summonWindow),
                "windowVisible", NativeMethods.IsWindowVisible(summonWindow),
                "foregroundProgramText", ProgramFacts.ForProcess(WindowSurvey.ProcessOf(foregroundWindow)).ProgramText,
                "millisecondsAfterSummon", ProbeClock.UnixMilliseconds() - summonedAt);
            closeTimer = NativeMethods.SetTimer(IntPtr.Zero, UIntPtr.Zero, (uint)showMilliseconds, IntPtr.Zero);
        }

        // By the close timer after the window's two seconds, or when the kit
        // stops the probe before then, so no window outlives the probe's
        // loop; the record says which, so a close timer that never fires
        // shows.
        private static void CloseSummonWindow(string closedByText)
        {
            foreach (UIntPtr pendingTimer in new[] { settleTimer, closeTimer })
            {
                if (pendingTimer != UIntPtr.Zero)
                {
                    NativeMethods.KillTimer(IntPtr.Zero, pendingTimer);
                }
            }
            settleTimer = UIntPtr.Zero;
            closeTimer = UIntPtr.Zero;
            if (summonWindow == IntPtr.Zero)
            {
                return;
            }
            bool destroyed = NativeMethods.DestroyWindow(summonWindow);
            summonOutput.Write("closed", "summonNumber", summonCount, "closedBy", closedByText, "destroyed", destroyed, "windowGone", !NativeMethods.IsWindow(summonWindow));
            summonWindow = IntPtr.Zero;
        }

        private static void WriteSummary(string triggerText)
        {
            summonOutput.Write("summonSummary",
                "triggerText", triggerText,
                "summons", summonCount,
                "ignoredSummons", ignoredSummonCount,
                "doubleTaps", doubleTapCount,
                "injectedDoubleTaps", injectedDoubleTapCount,
                "unixMilliseconds", ProbeClock.UnixMilliseconds());
        }
    }
}
