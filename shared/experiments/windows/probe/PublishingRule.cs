// The kit's publishing rule (Get-PublishingRuleReasons in
// ExperimentKitCommon.ps1) as a yes or no, repeated here on purpose: the
// event watch of the rerun of experiment 9 applies it to every window at
// every poll inside the probe, where the kit's PowerShell cannot run, while
// the survey's results keep the kit's version with its named reasons. The
// survey writes this verdict beside each window, and the rerun and the
// continuous integration test count the windows where the two disagree, so
// a change to one that misses the other shows.

using System;

namespace TfiiExperimentProbe
{
    internal static class PublishingRule
    {
        internal static bool Publishes(WindowState state)
        {
            if (!state.Visible || (state.Style & WindowSurvey.StyleChild) != 0)
            {
                return false;
            }
            // An application window style overrides being a tool window,
            // owned or never activated, as it does for the taskbar.
            bool appWindow = (state.ExtendedStyle & WindowSurvey.ExtendedAppWindow) != 0;
            bool toolWindow = (state.ExtendedStyle & WindowSurvey.ExtendedToolWindow) != 0;
            bool neverActivated = (state.ExtendedStyle & WindowSurvey.ExtendedNoActivate) != 0;
            if (!appWindow && (toolWindow || neverActivated || state.OwnerHandle != IntPtr.Zero))
            {
                return false;
            }
            if (string.IsNullOrEmpty(state.TitleText))
            {
                return false;
            }
            if (!state.Minimised && (state.Width <= 0 || state.Height <= 0))
            {
                return false;
            }
            return state.CloakedValue <= 0 || OnOtherVirtualDesktop(state.WindowHandle);
        }

        // Asked only of cloaked windows, as the desktop query is the slow part.
        private static bool OnOtherVirtualDesktop(IntPtr windowHandle)
        {
            int onCurrentDesktop;
            int desktopNumber;
            int queryResult;
            WindowSurvey.ReadDesktopPlacement(windowHandle, out onCurrentDesktop, out desktopNumber, out queryResult);
            return onCurrentDesktop == 0 && desktopNumber > 0;
        }
    }
}
