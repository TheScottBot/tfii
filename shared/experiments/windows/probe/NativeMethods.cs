// The Windows functions the tfii experiment probe calls, declared once for
// every mode. Written for C# 5 and the .NET Framework 4 compiler that ships
// with Windows, so the kit can build the probe on the machine itself.

using System;
using System.Runtime.InteropServices;
using System.Text;

namespace TfiiExperimentProbe
{
    internal delegate bool EnumWindowsCallback(IntPtr windowHandle, IntPtr callbackParameter);

    internal delegate void WinEventCallback(IntPtr eventHook, uint eventType, IntPtr windowHandle, int objectId, int childId, uint eventThread, uint eventTime);

    internal delegate IntPtr LowLevelKeyboardCallback(int hookCode, IntPtr messageKind, IntPtr keyInformation);

    internal delegate IntPtr WindowProcedure(IntPtr windowHandle, uint messageKind, IntPtr wordParameter, IntPtr longParameter);

    // WNDCLASSW, for the one small window of the summon test (rerun 12).
    [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)]
    internal struct WindowClass
    {
        public uint Style;
        public WindowProcedure Procedure;
        public int ClassExtraBytes;
        public int WindowExtraBytes;
        public IntPtr Instance;
        public IntPtr Icon;
        public IntPtr Cursor;
        public IntPtr Background;
        public string MenuName;
        public string ClassName;
    }

    [StructLayout(LayoutKind.Sequential)]
    internal struct ThreadMessage
    {
        public IntPtr WindowHandle;
        public uint MessageKind;
        public IntPtr WordParameter;
        public IntPtr LongParameter;
        public uint Time;
        public int PointerX;
        public int PointerY;
    }

    [StructLayout(LayoutKind.Sequential)]
    internal struct WindowRectangle
    {
        public int Left;
        public int Top;
        public int Right;
        public int Bottom;
    }

    [StructLayout(LayoutKind.Sequential)]
    internal struct SecurityAttributes
    {
        public int Length;
        public IntPtr SecurityDescriptor;
        public int InheritHandle;
    }

    [StructLayout(LayoutKind.Sequential)]
    internal struct SidAndAttributes
    {
        public IntPtr Sid;
        public uint Attributes;
    }

    // The documented virtual desktop interface (shobjidl_core.h).
    [ComImport]
    [Guid("a5cd92ff-29be-454c-8d04-d82879fb3f1b")]
    [InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    internal interface IVirtualDesktopManager
    {
        [PreserveSig]
        int IsWindowOnCurrentVirtualDesktop(IntPtr topLevelWindow, out int onCurrentDesktop);

        [PreserveSig]
        int GetWindowDesktopId(IntPtr topLevelWindow, out Guid desktopId);

        [PreserveSig]
        int MoveWindowToDesktop(IntPtr topLevelWindow, ref Guid desktopId);
    }

    [ComImport]
    [Guid("aa509086-5ca9-4c25-8f95-589d3c07b48a")]
    internal class VirtualDesktopManagerObject
    {
    }

    internal static class NativeMethods
    {
        internal const uint WindowMessageQuit = 0x0012;
        internal const uint WindowMessageTimer = 0x0113;
        internal const uint WindowMessageHotKey = 0x0312;
        internal const uint WindowMessageKeyDown = 0x0100;
        internal const uint WindowMessageKeyUp = 0x0101;
        internal const uint WindowMessageSystemKeyDown = 0x0104;
        internal const uint WindowMessageSystemKeyUp = 0x0105;

        internal const int WindowLongStyle = -16;
        internal const int WindowLongExtendedStyle = -20;
        internal const uint GetWindowOwner = 4;
        internal const uint AncestorRoot = 2;
        internal const int DwmAttributeCloaked = 14;
        internal const int ShowWindowRestore = 9;
        internal const int ShowWindowShow = 5;
        internal const uint WindowMessageApplication = 0x8000;

        internal const uint ProcessQueryLimitedInformation = 0x1000;
        internal const uint TokenQuery = 0x0008;
        internal const uint TokenDuplicate = 0x0002;
        internal const uint TokenImpersonate = 0x0004;
        internal const int TokenInformationUser = 1;
        internal const int TokenInformationImpersonationLevel = 9;
        internal const int TokenInformationElevation = 20;
        internal const int TokenInformationIntegrityLevel = 25;

        internal const uint WinEventOutOfContext = 0x0000;
        internal const uint WinEventSkipOwnProcess = 0x0002;
        internal const int LowLevelKeyboardHook = 13;
        internal const uint PeekNoRemove = 0x0000;

        internal const uint PipeAccessDuplex = 0x00000003;
        internal const uint FileFlagFirstPipeInstance = 0x00080000;
        internal const uint PipeTypeByte = 0x00000000;
        internal const uint PipeWait = 0x00000000;
        internal const uint PipeRejectRemoteClients = 0x00000008;
        internal const uint PipeUnlimitedInstances = 255;
        internal const uint GenericRead = 0x80000000;
        internal const uint GenericWrite = 0x40000000;
        internal const uint OpenExisting = 3;
        internal const uint SecurityQualityOfServicePresent = 0x00100000;
        internal const uint SecurityIdentification = 0x00010000;
        internal const int ErrorPipeBusy = 231;
        internal const int ErrorPipeConnected = 535;
        internal const uint SecurityDescriptorRevision = 1;
        internal const int KernelObjectType = 6;
        internal const uint OwnerSecurityInformation = 0x00000001;
        internal const uint GroupSecurityInformation = 0x00000002;
        internal const uint DaclSecurityInformation = 0x00000004;
        internal const uint LabelSecurityInformation = 0x00000010;

        internal static readonly IntPtr InvalidHandleValue = new IntPtr(-1);

        [DllImport("user32.dll", SetLastError = true)]
        [return: MarshalAs(UnmanagedType.Bool)]
        internal static extern bool EnumWindows(EnumWindowsCallback callback, IntPtr callbackParameter);

        [DllImport("user32.dll", SetLastError = true, CharSet = CharSet.Unicode)]
        internal static extern int GetWindowTextLength(IntPtr windowHandle);

        [DllImport("user32.dll", SetLastError = true, CharSet = CharSet.Unicode)]
        internal static extern int GetWindowText(IntPtr windowHandle, StringBuilder text, int capacity);

        [DllImport("user32.dll", SetLastError = true, CharSet = CharSet.Unicode)]
        internal static extern int GetClassName(IntPtr windowHandle, StringBuilder text, int capacity);

        [DllImport("user32.dll", SetLastError = true)]
        internal static extern uint GetWindowThreadProcessId(IntPtr windowHandle, out uint processId);

        [DllImport("user32.dll")]
        [return: MarshalAs(UnmanagedType.Bool)]
        internal static extern bool IsWindow(IntPtr windowHandle);

        [DllImport("user32.dll")]
        [return: MarshalAs(UnmanagedType.Bool)]
        internal static extern bool IsWindowVisible(IntPtr windowHandle);

        [DllImport("user32.dll")]
        [return: MarshalAs(UnmanagedType.Bool)]
        internal static extern bool IsIconic(IntPtr windowHandle);

        [DllImport("user32.dll")]
        [return: MarshalAs(UnmanagedType.Bool)]
        internal static extern bool IsZoomed(IntPtr windowHandle);

        [DllImport("user32.dll")]
        internal static extern IntPtr GetWindow(IntPtr windowHandle, uint relation);

        [DllImport("user32.dll")]
        internal static extern IntPtr GetAncestor(IntPtr windowHandle, uint relation);

        [DllImport("user32.dll")]
        [return: MarshalAs(UnmanagedType.Bool)]
        internal static extern bool EnumChildWindows(IntPtr parentWindow, EnumWindowsCallback callback, IntPtr callbackParameter);

        [DllImport("user32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
        internal static extern ushort RegisterClassW(ref WindowClass windowClass);

        [DllImport("user32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
        internal static extern IntPtr CreateWindowExW(uint extendedStyle, string className, string windowName, uint style, int left, int top, int width, int height, IntPtr parentWindow, IntPtr menu, IntPtr instance, IntPtr creationParameter);

        [DllImport("user32.dll", CharSet = CharSet.Unicode)]
        internal static extern IntPtr DefWindowProcW(IntPtr windowHandle, uint messageKind, IntPtr wordParameter, IntPtr longParameter);

        [DllImport("user32.dll", SetLastError = true)]
        [return: MarshalAs(UnmanagedType.Bool)]
        internal static extern bool DestroyWindow(IntPtr windowHandle);

        [DllImport("user32.dll", SetLastError = true)]
        [return: MarshalAs(UnmanagedType.Bool)]
        internal static extern bool GetWindowRect(IntPtr windowHandle, out WindowRectangle rectangle);

        [DllImport("user32.dll", EntryPoint = "GetWindowLongPtrW", SetLastError = true)]
        private static extern IntPtr GetWindowLongPointerWide(IntPtr windowHandle, int index);

        [DllImport("user32.dll", EntryPoint = "GetWindowLongW", SetLastError = true)]
        private static extern int GetWindowLongNarrow(IntPtr windowHandle, int index);

        internal static long GetWindowStyle(IntPtr windowHandle, int index)
        {
            if (IntPtr.Size == 8)
            {
                return GetWindowLongPointerWide(windowHandle, index).ToInt64();
            }
            return GetWindowLongNarrow(windowHandle, index);
        }

        [DllImport("dwmapi.dll")]
        internal static extern int DwmGetWindowAttribute(IntPtr windowHandle, int attribute, out int attributeValue, int attributeSize);

        [DllImport("kernel32.dll")]
        internal static extern void SetLastError(uint errorCode);

        [DllImport("user32.dll")]
        internal static extern IntPtr GetForegroundWindow();

        [DllImport("user32.dll", SetLastError = true)]
        [return: MarshalAs(UnmanagedType.Bool)]
        internal static extern bool SetForegroundWindow(IntPtr windowHandle);

        [DllImport("user32.dll", SetLastError = true)]
        [return: MarshalAs(UnmanagedType.Bool)]
        internal static extern bool ShowWindow(IntPtr windowHandle, int showCommand);

        [DllImport("kernel32.dll", SetLastError = true)]
        internal static extern IntPtr OpenProcess(uint desiredAccess, [MarshalAs(UnmanagedType.Bool)] bool inheritHandle, uint processId);

        [DllImport("kernel32.dll", SetLastError = true)]
        [return: MarshalAs(UnmanagedType.Bool)]
        internal static extern bool CloseHandle(IntPtr objectHandle);

        [DllImport("kernel32.dll", SetLastError = true, CharSet = CharSet.Unicode)]
        [return: MarshalAs(UnmanagedType.Bool)]
        internal static extern bool QueryFullProcessImageName(IntPtr processHandle, uint flags, StringBuilder imageName, ref uint imageNameLength);

        [DllImport("kernel32.dll")]
        internal static extern IntPtr GetCurrentProcess();

        [DllImport("kernel32.dll")]
        internal static extern IntPtr GetCurrentThread();

        [DllImport("kernel32.dll")]
        internal static extern uint GetCurrentThreadId();

        [DllImport("kernel32.dll", CharSet = CharSet.Unicode)]
        internal static extern IntPtr GetModuleHandle(string moduleName);

        [DllImport("kernel32.dll")]
        internal static extern IntPtr LocalFree(IntPtr memory);

        [DllImport("advapi32.dll", SetLastError = true)]
        [return: MarshalAs(UnmanagedType.Bool)]
        internal static extern bool OpenProcessToken(IntPtr processHandle, uint desiredAccess, out IntPtr tokenHandle);

        [DllImport("advapi32.dll", SetLastError = true)]
        [return: MarshalAs(UnmanagedType.Bool)]
        internal static extern bool OpenThreadToken(IntPtr threadHandle, uint desiredAccess, [MarshalAs(UnmanagedType.Bool)] bool openAsSelf, out IntPtr tokenHandle);

        [DllImport("advapi32.dll", SetLastError = true)]
        [return: MarshalAs(UnmanagedType.Bool)]
        internal static extern bool GetTokenInformation(IntPtr tokenHandle, int informationClass, IntPtr information, int informationLength, out int returnLength);

        [DllImport("user32.dll", SetLastError = true)]
        internal static extern IntPtr SetWinEventHook(uint eventMinimum, uint eventMaximum, IntPtr moduleHandle, WinEventCallback callback, uint processId, uint threadId, uint flags);

        [DllImport("user32.dll")]
        [return: MarshalAs(UnmanagedType.Bool)]
        internal static extern bool UnhookWinEvent(IntPtr eventHook);

        [DllImport("user32.dll", SetLastError = true)]
        internal static extern IntPtr SetWindowsHookEx(int hookKind, LowLevelKeyboardCallback callback, IntPtr moduleHandle, uint threadId);

        [DllImport("user32.dll")]
        internal static extern IntPtr CallNextHookEx(IntPtr hookHandle, int hookCode, IntPtr messageKind, IntPtr keyInformation);

        [DllImport("user32.dll")]
        [return: MarshalAs(UnmanagedType.Bool)]
        internal static extern bool UnhookWindowsHookEx(IntPtr hookHandle);

        [DllImport("user32.dll")]
        internal static extern int GetMessage(out ThreadMessage message, IntPtr windowHandle, uint filterMinimum, uint filterMaximum);

        [DllImport("user32.dll")]
        [return: MarshalAs(UnmanagedType.Bool)]
        internal static extern bool PeekMessage(out ThreadMessage message, IntPtr windowHandle, uint filterMinimum, uint filterMaximum, uint removeMessage);

        [DllImport("user32.dll")]
        [return: MarshalAs(UnmanagedType.Bool)]
        internal static extern bool TranslateMessage(ref ThreadMessage message);

        [DllImport("user32.dll")]
        internal static extern IntPtr DispatchMessage(ref ThreadMessage message);

        [DllImport("user32.dll", SetLastError = true)]
        [return: MarshalAs(UnmanagedType.Bool)]
        internal static extern bool PostThreadMessage(uint threadId, uint messageKind, IntPtr wordParameter, IntPtr longParameter);

        [DllImport("user32.dll", SetLastError = true)]
        internal static extern UIntPtr SetTimer(IntPtr windowHandle, UIntPtr timerId, uint elapse, IntPtr timerCallback);

        [DllImport("user32.dll")]
        [return: MarshalAs(UnmanagedType.Bool)]
        internal static extern bool KillTimer(IntPtr windowHandle, UIntPtr timerId);

        [DllImport("user32.dll", SetLastError = true)]
        [return: MarshalAs(UnmanagedType.Bool)]
        internal static extern bool RegisterHotKey(IntPtr windowHandle, int hotKeyId, uint modifiers, uint virtualKey);

        [DllImport("user32.dll", SetLastError = true)]
        [return: MarshalAs(UnmanagedType.Bool)]
        internal static extern bool UnregisterHotKey(IntPtr windowHandle, int hotKeyId);

        [DllImport("kernel32.dll", SetLastError = true, CharSet = CharSet.Unicode)]
        internal static extern IntPtr CreateNamedPipe(string pipeName, uint openMode, uint pipeMode, uint maximumInstances, uint outputBufferSize, uint inputBufferSize, uint defaultTimeout, ref SecurityAttributes securityAttributes);

        [DllImport("kernel32.dll", SetLastError = true, CharSet = CharSet.Unicode, EntryPoint = "CreateNamedPipe")]
        internal static extern IntPtr CreateNamedPipeWithDefaultSecurity(string pipeName, uint openMode, uint pipeMode, uint maximumInstances, uint outputBufferSize, uint inputBufferSize, uint defaultTimeout, IntPtr securityAttributes);

        [DllImport("kernel32.dll", SetLastError = true)]
        [return: MarshalAs(UnmanagedType.Bool)]
        internal static extern bool ConnectNamedPipe(IntPtr pipeHandle, IntPtr overlapped);

        [DllImport("kernel32.dll", SetLastError = true)]
        [return: MarshalAs(UnmanagedType.Bool)]
        internal static extern bool DisconnectNamedPipe(IntPtr pipeHandle);

        [DllImport("kernel32.dll", SetLastError = true, CharSet = CharSet.Unicode)]
        [return: MarshalAs(UnmanagedType.Bool)]
        internal static extern bool WaitNamedPipe(string pipeName, uint timeout);

        [DllImport("kernel32.dll", SetLastError = true)]
        [return: MarshalAs(UnmanagedType.Bool)]
        internal static extern bool GetNamedPipeClientProcessId(IntPtr pipeHandle, out uint clientProcessId);

        [DllImport("kernel32.dll", SetLastError = true)]
        [return: MarshalAs(UnmanagedType.Bool)]
        internal static extern bool GetNamedPipeServerProcessId(IntPtr pipeHandle, out uint serverProcessId);

        [DllImport("advapi32.dll", SetLastError = true)]
        [return: MarshalAs(UnmanagedType.Bool)]
        internal static extern bool ImpersonateNamedPipeClient(IntPtr pipeHandle);

        [DllImport("advapi32.dll", SetLastError = true)]
        [return: MarshalAs(UnmanagedType.Bool)]
        internal static extern bool ImpersonateAnonymousToken(IntPtr threadHandle);

        [DllImport("advapi32.dll", SetLastError = true)]
        [return: MarshalAs(UnmanagedType.Bool)]
        internal static extern bool ImpersonateLoggedOnUser(IntPtr tokenHandle);

        [DllImport("advapi32.dll", SetLastError = true)]
        [return: MarshalAs(UnmanagedType.Bool)]
        internal static extern bool RevertToSelf();

        [DllImport("advapi32.dll", SetLastError = true)]
        [return: MarshalAs(UnmanagedType.Bool)]
        internal static extern bool CreateRestrictedToken(IntPtr existingToken, uint flags, uint disableSidCount, SidAndAttributes[] sidsToDisable, uint deletePrivilegeCount, IntPtr privilegesToDelete, uint restrictedSidCount, IntPtr sidsToRestrict, out IntPtr newToken);

        [DllImport("kernel32.dll", SetLastError = true, CharSet = CharSet.Unicode)]
        internal static extern IntPtr CreateFile(string fileName, uint desiredAccess, uint shareMode, IntPtr securityAttributes, uint creationDisposition, uint flagsAndAttributes, IntPtr templateFile);

        [DllImport("kernel32.dll", SetLastError = true)]
        [return: MarshalAs(UnmanagedType.Bool)]
        internal static extern bool ReadFile(IntPtr fileHandle, byte[] buffer, uint bytesToRead, out uint bytesRead, IntPtr overlapped);

        [DllImport("kernel32.dll", SetLastError = true)]
        [return: MarshalAs(UnmanagedType.Bool)]
        internal static extern bool WriteFile(IntPtr fileHandle, byte[] buffer, uint bytesToWrite, out uint bytesWritten, IntPtr overlapped);

        [DllImport("advapi32.dll", SetLastError = true, CharSet = CharSet.Unicode)]
        [return: MarshalAs(UnmanagedType.Bool)]
        internal static extern bool ConvertStringSecurityDescriptorToSecurityDescriptor(string descriptorText, uint revision, out IntPtr securityDescriptor, out uint descriptorSize);

        [DllImport("advapi32.dll", SetLastError = true, CharSet = CharSet.Unicode)]
        [return: MarshalAs(UnmanagedType.Bool)]
        internal static extern bool ConvertSecurityDescriptorToStringSecurityDescriptor(IntPtr securityDescriptor, uint revision, uint securityInformation, out IntPtr descriptorText, out uint descriptorTextLength);

        [DllImport("advapi32.dll")]
        internal static extern uint GetSecurityInfo(IntPtr objectHandle, int objectType, uint securityInformation, out IntPtr owner, out IntPtr group, out IntPtr dacl, out IntPtr sacl, out IntPtr securityDescriptor);
    }
}
