// Experiment 10's focus attempt from a windowless background process: after
// a delay in which the author makes another application active, it calls the
// public functions once, records what they return, and after a short wait
// records what is actually in front. No input is injected and no thread
// input is attached; a refusal is recorded as it comes.
//
// The rerun's provider mode is the path tfii will use: the probe waits,
// windowless, until the kit, as the foreground consumer, has granted it the
// right to take the foreground and writes go on its input; it then restores
// the window if minimised, calls SetForegroundWindow, and checks for a
// bounded time whether the window is in front and not minimised.

using System;
using System.Diagnostics;
using System.Runtime.InteropServices;
using System.Threading;

namespace TfiiExperimentProbe
{
    internal static class ForegroundProbe
    {
        private const uint RootOwner = 3;

        internal static void TryFocus(ProbeOutput output, ProbeArguments probeArguments)
        {
            IntPtr targetWindow = WindowSurvey.ParseWindowHandle(probeArguments);
            string methodText = probeArguments.Text("method", "alone");
            long delayMilliseconds = probeArguments.Number("delay", 0);
            long settleMilliseconds = probeArguments.Number("settle", 500);
            output.Write("started", "methodText", methodText, "delayMilliseconds", delayMilliseconds, "settleMilliseconds", settleMilliseconds, "unixMilliseconds", ProbeClock.UnixMilliseconds());
            Thread.Sleep(TimeSpan.FromMilliseconds(delayMilliseconds));
            Attempt(output, targetWindow, methodText == "restore");
            Thread.Sleep(TimeSpan.FromMilliseconds(settleMilliseconds));
            WriteState(output, "after", targetWindow);
        }

        // Rerun 10's provider: ready, then go from the kit within a time
        // limit, then one restore and SetForegroundWindow, then a check every
        // 50 ms until the window is in front and not minimised or the settle
        // time is up. The ready record names the probe's own process, which
        // the consumer grants the right to.
        internal static void ServeFocus(ProbeOutput output, ProbeArguments probeArguments)
        {
            IntPtr targetWindow = WindowSurvey.ParseWindowHandle(probeArguments);
            long waitSeconds = probeArguments.Number("wait", 120);
            long settleMilliseconds = probeArguments.Number("settle", 500);
            output.Write("ready", "processId", System.Diagnostics.Process.GetCurrentProcess().Id, "unixMilliseconds", ProbeClock.UnixMilliseconds());
            bool endOfInput;
            string signalLine = StandardInputSignal.ReadLine(waitSeconds, out endOfInput);
            // What arrived, before it is judged, so a signal that never
            // matches shows why.
            output.Write("signalRead",
                "endOfInput", endOfInput,
                "lineLength", signalLine == null ? -1 : signalLine.Length,
                "firstCodeUnits", StandardInputSignal.LeadingCodeUnits(signalLine),
                "unixMilliseconds", ProbeClock.UnixMilliseconds());
            if (!StandardInputSignal.IsCommand(signalLine, "go"))
            {
                output.Write("notSignalled", "timedOut", signalLine == null, "unixMilliseconds", ProbeClock.UnixMilliseconds());
                return;
            }
            Attempt(output, targetWindow, true);
            long settledAfter = -1;
            Stopwatch settleClock = Stopwatch.StartNew();
            while (settleClock.ElapsedMilliseconds <= settleMilliseconds)
            {
                if (IsInFront(targetWindow) && !NativeMethods.IsIconic(targetWindow))
                {
                    settledAfter = settleClock.ElapsedMilliseconds;
                    break;
                }
                Thread.Sleep(50);
            }
            output.Write("settle", "settleMilliseconds", settleMilliseconds, "inFrontAndRestoredAfterMilliseconds", settledAfter);
            WriteState(output, "after", targetWindow);
        }

        // The window itself, or a window it owns such as a dialog, is in front.
        private static bool IsInFront(IntPtr targetWindow)
        {
            IntPtr foregroundWindow = NativeMethods.GetForegroundWindow();
            return foregroundWindow != IntPtr.Zero && (foregroundWindow == targetWindow || NativeMethods.GetAncestor(foregroundWindow, RootOwner) == targetWindow);
        }

        private static void Attempt(ProbeOutput output, IntPtr targetWindow, bool restoreWhenMinimised)
        {
            WriteState(output, "before", targetWindow);
            bool restoreCalled = false;
            bool restoreReturned = false;
            int restoreError = 0;
            // Restoring only a minimised window, so a maximised one stays so.
            if (restoreWhenMinimised && NativeMethods.IsIconic(targetWindow))
            {
                restoreCalled = true;
                NativeMethods.SetLastError(0);
                restoreReturned = NativeMethods.ShowWindow(targetWindow, NativeMethods.ShowWindowRestore);
                restoreError = Marshal.GetLastWin32Error();
            }
            NativeMethods.SetLastError(0);
            bool setForegroundReturned = NativeMethods.SetForegroundWindow(targetWindow);
            int setForegroundError = Marshal.GetLastWin32Error();
            output.Write("attempt",
                "restoreCalled", restoreCalled,
                "restoreReturned", restoreReturned,
                "restoreError", restoreError,
                "setForegroundReturned", setForegroundReturned,
                "setForegroundError", setForegroundError,
                "unixMilliseconds", ProbeClock.UnixMilliseconds());
        }

        internal static void WriteState(ProbeOutput output, string momentText, IntPtr targetWindow)
        {
            IntPtr foregroundWindow = NativeMethods.GetForegroundWindow();
            ProgramFacts foregroundFacts = ProgramFacts.ForProcess(WindowSurvey.ProcessOf(foregroundWindow));
            int onCurrentDesktop;
            int desktopNumber;
            int desktopQueryResult;
            WindowSurvey.ReadDesktopPlacement(targetWindow, out onCurrentDesktop, out desktopNumber, out desktopQueryResult);
            output.Write("state",
                "momentText", momentText,
                "targetExists", NativeMethods.IsWindow(targetWindow),
                "targetIsForeground", foregroundWindow == targetWindow,
                "foregroundOwnedByTarget", foregroundWindow != IntPtr.Zero && NativeMethods.GetAncestor(foregroundWindow, RootOwner) == targetWindow,
                "noForegroundWindow", foregroundWindow == IntPtr.Zero,
                "foregroundProgramText", foregroundFacts.ProgramText,
                "foregroundIntegrityText", foregroundFacts.IntegrityText,
                "targetVisible", NativeMethods.IsWindowVisible(targetWindow),
                "targetMinimised", NativeMethods.IsIconic(targetWindow),
                "targetCloakedValue", WindowSurvey.ReadCloaked(targetWindow),
                "targetOnCurrentDesktop", onCurrentDesktop,
                "targetDesktopNumber", desktopNumber,
                "unixMilliseconds", ProbeClock.UnixMilliseconds());
        }
    }
}
