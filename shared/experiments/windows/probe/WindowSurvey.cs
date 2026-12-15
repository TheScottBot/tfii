// Experiment 9's enumeration: every top level window, as Win32 sees it, with
// what a publishing rule could filter on. The program is recorded by its file
// name only, never its folder. Titles go to the kit, which shows them on
// screen and records them only as descriptions unless the author keeps one.

using System;
using System.Collections.Generic;
using System.Text;

namespace TfiiExperimentProbe
{
    internal sealed class WindowState
    {
        internal IntPtr WindowHandle;
        internal string TitleText;
        internal string ClassText;
        internal uint ProcessId;
        internal bool Visible;
        internal bool Minimised;
        internal bool Maximised;
        internal int CloakedValue;
        internal int CloakedQueryResult;
        internal IntPtr OwnerHandle;
        internal long Style;
        internal long ExtendedStyle;
        internal int Width;
        internal int Height;
    }

    internal static class WindowSurvey
    {
        internal const long StyleCaption = 0x00C00000L;
        internal const long StylePopup = 0x80000000L;
        internal const long StyleChild = 0x40000000L;
        internal const long StyleDisabled = 0x08000000L;
        internal const long ExtendedToolWindow = 0x00000080L;
        internal const long ExtendedAppWindow = 0x00040000L;
        internal const long ExtendedNoActivate = 0x08000000L;
        internal const long ExtendedTopmost = 0x00000008L;
        private const int WindowLimit = 5000;
        private const string StoreFrameClass = "ApplicationFrameWindow";
        private const string StoreCoreWindowClass = "Windows.UI.Core.CoreWindow";

        private static IVirtualDesktopManager desktopManager;
        private static string desktopManagerProblem;
        private static bool desktopManagerTried;
        private static readonly List<Guid> SeenDesktopIds = new List<Guid>();

        internal static List<WindowState> TakeSnapshot()
        {
            List<WindowState> windows = new List<WindowState>();
            EnumWindowsCallback collect = delegate (IntPtr windowHandle, IntPtr callbackParameter)
            {
                windows.Add(ReadState(windowHandle));
                return windows.Count < WindowLimit;
            };
            NativeMethods.EnumWindows(collect, IntPtr.Zero);
            GC.KeepAlive(collect);
            return windows;
        }

        internal static WindowState ReadState(IntPtr windowHandle)
        {
            WindowState state = new WindowState();
            state.WindowHandle = windowHandle;
            state.TitleText = ReadTitle(windowHandle);
            StringBuilder className = new StringBuilder(256);
            NativeMethods.GetClassName(windowHandle, className, className.Capacity);
            state.ClassText = className.ToString();
            NativeMethods.GetWindowThreadProcessId(windowHandle, out state.ProcessId);
            state.Visible = NativeMethods.IsWindowVisible(windowHandle);
            state.Minimised = NativeMethods.IsIconic(windowHandle);
            state.Maximised = NativeMethods.IsZoomed(windowHandle);
            int cloakedValue;
            state.CloakedQueryResult = NativeMethods.DwmGetWindowAttribute(windowHandle, NativeMethods.DwmAttributeCloaked, out cloakedValue, 4);
            state.CloakedValue = state.CloakedQueryResult == 0 ? cloakedValue : -1;
            state.OwnerHandle = NativeMethods.GetWindow(windowHandle, NativeMethods.GetWindowOwner);
            state.Style = NativeMethods.GetWindowStyle(windowHandle, NativeMethods.WindowLongStyle) & 0xFFFFFFFFL;
            state.ExtendedStyle = NativeMethods.GetWindowStyle(windowHandle, NativeMethods.WindowLongExtendedStyle) & 0xFFFFFFFFL;
            WindowRectangle rectangle;
            if (NativeMethods.GetWindowRect(windowHandle, out rectangle))
            {
                state.Width = rectangle.Right - rectangle.Left;
                state.Height = rectangle.Bottom - rectangle.Top;
            }
            return state;
        }

        internal static string ReadTitle(IntPtr windowHandle)
        {
            int titleLength = NativeMethods.GetWindowTextLength(windowHandle);
            if (titleLength <= 0)
            {
                return string.Empty;
            }
            StringBuilder title = new StringBuilder(titleLength + 2);
            NativeMethods.GetWindowText(windowHandle, title, title.Capacity);
            return title.ToString();
        }

        // Whether the window is on the current virtual desktop, and which
        // desktop by the order this probe first met it (0 for no desktop),
        // through the documented IVirtualDesktopManager.
        internal static void ReadDesktopPlacement(IntPtr windowHandle, out int onCurrentDesktop, out int desktopNumber, out int queryResult)
        {
            onCurrentDesktop = -1;
            desktopNumber = -1;
            queryResult = 0;
            IVirtualDesktopManager manager = DesktopManager();
            if (manager == null)
            {
                return;
            }
            int onCurrent;
            queryResult = manager.IsWindowOnCurrentVirtualDesktop(windowHandle, out onCurrent);
            if (queryResult == 0)
            {
                onCurrentDesktop = onCurrent != 0 ? 1 : 0;
            }
            Guid desktopId;
            int idResult = manager.GetWindowDesktopId(windowHandle, out desktopId);
            if (idResult != 0)
            {
                if (queryResult == 0)
                {
                    queryResult = idResult;
                }
                return;
            }
            if (desktopId == Guid.Empty)
            {
                desktopNumber = 0;
                return;
            }
            int knownIndex = SeenDesktopIds.IndexOf(desktopId);
            if (knownIndex < 0)
            {
                SeenDesktopIds.Add(desktopId);
                knownIndex = SeenDesktopIds.Count - 1;
            }
            desktopNumber = knownIndex + 1;
        }

        internal static string DesktopManagerProblem()
        {
            DesktopManager();
            return desktopManagerProblem;
        }

        private static IVirtualDesktopManager DesktopManager()
        {
            if (!desktopManagerTried)
            {
                desktopManagerTried = true;
                try
                {
                    desktopManager = (IVirtualDesktopManager)new VirtualDesktopManagerObject();
                }
                catch (Exception caughtException)
                {
                    desktopManagerProblem = caughtException.GetType().FullName + ": " + caughtException.Message;
                }
            }
            return desktopManager;
        }

        internal static void WriteSurvey(ProbeOutput output)
        {
            List<WindowState> windows = TakeSnapshot();
            IntPtr foregroundWindow = NativeMethods.GetForegroundWindow();
            ProgramFacts ownFacts = ProgramFacts.ForProcess((uint)System.Diagnostics.Process.GetCurrentProcess().Id);
            output.Write("survey",
                "windowCount", windows.Count,
                "windowLimit", WindowLimit,
                "virtualDesktopManagerAvailable", DesktopManagerProblem() == null,
                "virtualDesktopManagerProblemText", DesktopManagerProblem(),
                "probeIntegrityText", ownFacts.IntegrityText,
                "probeElevated", ownFacts.Elevated,
                "unixMilliseconds", ProbeClock.UnixMilliseconds());
            foreach (WindowState state in windows)
            {
                ProgramFacts programFacts = ProgramFacts.ForProcess(state.ProcessId);
                int onCurrentDesktop;
                int desktopNumber;
                int desktopQueryResult;
                ReadDesktopPlacement(state.WindowHandle, out onCurrentDesktop, out desktopNumber, out desktopQueryResult);
                output.Write("window",
                    "windowHandle", state.WindowHandle,
                    "titleText", state.TitleText,
                    "classText", state.ClassText,
                    "processId", state.ProcessId,
                    "programText", programFacts.ProgramText,
                    "programReadError", programFacts.ProgramReadError,
                    "integrityText", programFacts.IntegrityText,
                    "elevated", programFacts.Elevated,
                    "tokenReadError", programFacts.TokenReadError,
                    "visible", state.Visible,
                    "minimised", state.Minimised,
                    "maximised", state.Maximised,
                    "cloakedValue", state.CloakedValue,
                    "cloakedQueryResult", state.CloakedQueryResult,
                    "onCurrentDesktop", onCurrentDesktop,
                    "desktopNumber", desktopNumber,
                    "desktopQueryResult", desktopQueryResult,
                    "hasOwner", state.OwnerHandle != IntPtr.Zero,
                    "ownerVisible", state.OwnerHandle != IntPtr.Zero && NativeMethods.IsWindowVisible(state.OwnerHandle),
                    "caption", (state.Style & StyleCaption) == StyleCaption,
                    "popup", (state.Style & StylePopup) != 0,
                    "child", (state.Style & StyleChild) != 0,
                    "disabled", (state.Style & StyleDisabled) != 0,
                    "toolWindow", (state.ExtendedStyle & ExtendedToolWindow) != 0,
                    "appWindow", (state.ExtendedStyle & ExtendedAppWindow) != 0,
                    "noActivate", (state.ExtendedStyle & ExtendedNoActivate) != 0,
                    "topmost", (state.ExtendedStyle & ExtendedTopmost) != 0,
                    "width", state.Width,
                    "height", state.Height,
                    "isForeground", state.WindowHandle == foregroundWindow,
                    "probePublishes", PublishingRule.Publishes(state));
                if (state.ClassText == StoreFrameClass)
                {
                    WriteStoreFrame(output, state);
                }
            }
        }

        // A Store application's frame belongs to ApplicationFrameHost; the
        // application itself owns the core window the frame hosts as a child,
        // so that child's program is the one a published window must name.
        // A suspended or minimised application's core window can leave the
        // frame, which is recorded as not found.
        private static void WriteStoreFrame(ProbeOutput output, WindowState frameState)
        {
            IntPtr coreWindow = IntPtr.Zero;
            EnumWindowsCallback findCoreWindow = delegate (IntPtr childWindow, IntPtr callbackParameter)
            {
                StringBuilder childClass = new StringBuilder(256);
                NativeMethods.GetClassName(childWindow, childClass, childClass.Capacity);
                if (childClass.ToString() == StoreCoreWindowClass && ProcessOf(childWindow) != frameState.ProcessId)
                {
                    coreWindow = childWindow;
                    return false;
                }
                return true;
            };
            NativeMethods.EnumChildWindows(frameState.WindowHandle, findCoreWindow, IntPtr.Zero);
            GC.KeepAlive(findCoreWindow);
            ProgramFacts hostedFacts = coreWindow == IntPtr.Zero ? null : ProgramFacts.ForProcess(ProcessOf(coreWindow));
            output.Write("storeFrame",
                "windowHandle", frameState.WindowHandle,
                "coreWindowFound", coreWindow != IntPtr.Zero,
                "hostedProgramText", hostedFacts == null ? null : hostedFacts.ProgramText,
                "hostedIntegrityText", hostedFacts == null ? null : hostedFacts.IntegrityText);
        }

        internal static IntPtr ParseWindowHandle(ProbeArguments probeArguments)
        {
            return new IntPtr(probeArguments.Number("window", 0));
        }

        internal static int ReadCloaked(IntPtr windowHandle)
        {
            int cloakedValue;
            return NativeMethods.DwmGetWindowAttribute(windowHandle, NativeMethods.DwmAttributeCloaked, out cloakedValue, 4) == 0 ? cloakedValue : -1;
        }

        internal static uint ProcessOf(IntPtr windowHandle)
        {
            uint processId;
            NativeMethods.GetWindowThreadProcessId(windowHandle, out processId);
            return processId;
        }
    }
}
