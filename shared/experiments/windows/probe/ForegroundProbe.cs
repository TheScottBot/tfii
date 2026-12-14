// Experiment 10's focus attempt from a windowless background process: after
// a delay in which the author makes another application active, it calls the
// public functions once, records what they return, and after a short wait
// records what is actually in front. No input is injected and no thread
// input is attached; a refusal is recorded as it comes.

using System;
using System.Runtime.InteropServices;
using System.Threading;

namespace TfiiExperimentProbe
{
    internal static class ForegroundProbe
    {
        private const uint RootOwner = 3;

        [DllImport("kernel32.dll")]
        private static extern void SetLastError(uint errorCode);

        internal static void TryFocus(ProbeOutput output, ProbeArguments probeArguments)
        {
            IntPtr targetWindow = WindowSurvey.ParseWindowHandle(probeArguments);
            string methodText = probeArguments.Text("method", "alone");
            long delayMilliseconds = probeArguments.Number("delay", 0);
            long settleMilliseconds = probeArguments.Number("settle", 500);
            output.Write("started", "methodText", methodText, "delayMilliseconds", delayMilliseconds, "settleMilliseconds", settleMilliseconds, "unixMilliseconds", ProbeClock.UnixMilliseconds());
            Thread.Sleep(TimeSpan.FromMilliseconds(delayMilliseconds));
            WriteState(output, "before", targetWindow);

            bool restoreCalled = false;
            bool restoreReturned = false;
            int restoreError = 0;
            // Restoring only a minimised window, so a maximised one stays so.
            if (methodText == "restore" && NativeMethods.IsIconic(targetWindow))
            {
                restoreCalled = true;
                SetLastError(0);
                restoreReturned = NativeMethods.ShowWindow(targetWindow, NativeMethods.ShowWindowRestore);
                restoreError = Marshal.GetLastWin32Error();
            }
            SetLastError(0);
            bool setForegroundReturned = NativeMethods.SetForegroundWindow(targetWindow);
            int setForegroundError = Marshal.GetLastWin32Error();
            output.Write("attempt",
                "restoreCalled", restoreCalled,
                "restoreReturned", restoreReturned,
                "restoreError", restoreError,
                "setForegroundReturned", setForegroundReturned,
                "setForegroundError", setForegroundError,
                "unixMilliseconds", ProbeClock.UnixMilliseconds());
            Thread.Sleep(TimeSpan.FromMilliseconds(settleMilliseconds));
            WriteState(output, "after", targetWindow);
        }

        private static void WriteState(ProbeOutput output, string momentText, IntPtr targetWindow)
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
