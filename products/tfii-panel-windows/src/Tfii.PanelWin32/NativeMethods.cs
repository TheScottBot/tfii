// Every Win32 and tfii C ABI declaration the panel's thin layer calls. Plain
// values, arrays and SafeHandle only: the project allows no unsafe code.

using System;
using System.Runtime.InteropServices;
using System.Runtime.Versioning;
using Microsoft.Win32.SafeHandles;

namespace Tfii.PanelWin32;

[SupportedOSPlatform("windows")]
internal static class NativeMethods
{
    internal const uint GenericRead = 0x80000000;
    internal const uint GenericWrite = 0x40000000;
    internal const uint OpenExisting = 3;
    internal const uint FileFlagOverlapped = 0x40000000;

    /// <summary>SECURITY_SQOS_PRESENT.</summary>
    internal const uint SecuritySqosPresent = 0x00100000;

    /// <summary>SECURITY_IDENTIFICATION, SecurityIdentification shifted into place.</summary>
    internal const uint SecurityIdentification = 0x00010000;

    internal const uint ProcessQueryLimitedInformation = 0x1000;
    internal const uint TokenQuery = 0x0008;

    /// <summary>SE_KERNEL_OBJECT, of SE_OBJECT_TYPE: what a pipe is.</summary>
    internal const int KernelObject = 6;

    /// <summary>OWNER_SECURITY_INFORMATION.</summary>
    internal const uint OwnerSecurityInformation = 0x00000001;

    internal const int ErrorFileNotFound = 2;
    internal const int ErrorPipeBusy = 231;

    /// <summary>The tfii C ABI library, built from shared/rust/tfii-drawn-panel-ffi.</summary>
    internal const string PanelRulesLibrary = "tfii_drawn_panel_ffi";

    [DllImport("kernel32.dll", EntryPoint = "CreateFileW", CharSet = CharSet.Unicode, ExactSpelling = true, SetLastError = true)]
    [DefaultDllImportSearchPaths(DllImportSearchPath.System32)]
    internal static extern SafeFileHandle CreateFile(
        string fileName,
        uint desiredAccess,
        uint shareMode,
        IntPtr securityAttributes,
        uint creationDisposition,
        uint flagsAndAttributes,
        IntPtr templateFile);

    [DllImport("kernel32.dll", ExactSpelling = true, SetLastError = true)]
    [DefaultDllImportSearchPaths(DllImportSearchPath.System32)]
    [return: MarshalAs(UnmanagedType.Bool)]
    internal static extern bool GetNamedPipeServerProcessId(SafeFileHandle pipe, out uint serverProcessId);

    [DllImport("kernel32.dll", ExactSpelling = true, SetLastError = true)]
    [DefaultDllImportSearchPaths(DllImportSearchPath.System32)]
    internal static extern SafeProcessHandle OpenProcess(
        uint desiredAccess,
        [MarshalAs(UnmanagedType.Bool)] bool inheritHandle,
        uint processId);

    [DllImport("advapi32.dll", ExactSpelling = true, SetLastError = true)]
    [DefaultDllImportSearchPaths(DllImportSearchPath.System32)]
    [return: MarshalAs(UnmanagedType.Bool)]
    internal static extern bool OpenProcessToken(
        SafeProcessHandle process,
        uint desiredAccess,
        out SafeAccessTokenHandle token);

    /// <summary>Its result is the error itself, 0 for success; the descriptor is freed with LocalFree.</summary>
    [DllImport("advapi32.dll", ExactSpelling = true)]
    [DefaultDllImportSearchPaths(DllImportSearchPath.System32)]
    internal static extern uint GetSecurityInfo(
        SafeFileHandle handle,
        int objectType,
        uint securityInformation,
        out IntPtr owner,
        IntPtr group,
        IntPtr discretionaryList,
        IntPtr systemList,
        out IntPtr descriptor);

    [DllImport("kernel32.dll", ExactSpelling = true)]
    [DefaultDllImportSearchPaths(DllImportSearchPath.System32)]
    internal static extern IntPtr LocalFree(IntPtr memory);

    [DllImport("user32.dll", ExactSpelling = true, SetLastError = true)]
    [DefaultDllImportSearchPaths(DllImportSearchPath.System32)]
    [return: MarshalAs(UnmanagedType.Bool)]
    internal static extern bool RegisterHotKey(IntPtr window, int identifier, uint modifiers, uint virtualKey);

    [DllImport("user32.dll", ExactSpelling = true, SetLastError = true)]
    [DefaultDllImportSearchPaths(DllImportSearchPath.System32)]
    [return: MarshalAs(UnmanagedType.Bool)]
    internal static extern bool UnregisterHotKey(IntPtr window, int identifier);

    [DllImport(PanelRulesLibrary, EntryPoint = "tfii_lend_foreground", ExactSpelling = true, CallingConvention = CallingConvention.Cdecl)]
    [DefaultDllImportSearchPaths(DllImportSearchPath.AssemblyDirectory)]
    internal static extern int LendForeground(
        byte[] providerId,
        nuint providerIdLength,
        byte[] providersJson,
        nuint providersJsonLength,
        out uint lentProcessId);

    [DllImport(PanelRulesLibrary, EntryPoint = "tfii_displayable_text", ExactSpelling = true, CallingConvention = CallingConvention.Cdecl)]
    [DefaultDllImportSearchPaths(DllImportSearchPath.AssemblyDirectory)]
    internal static extern int DisplayableText(
        byte[] text,
        nuint textLength,
        [Out] byte[] destination,
        nuint destinationCapacity,
        out nuint writtenLength);
}

/// <summary>
/// The status numbers of include/tfii_panel_rules.h, each named after its
/// define; a drift test in Tfii.PanelWin32.Tests reads the header and fails
/// on any difference.
/// </summary>
internal static class PanelRulesAbi
{
    internal const int LendingLent = 0;
    internal const int LendingRefused = 1;
    internal const int LendingNoProcessKnown = 2;
    internal const int LendingNoLender = 3;
    internal const int LendingInvalidArgument = 4;
    internal const int LendingInternalFailure = 5;
    internal const uint LendingMaximumProvidersBytes = 4_194_304;
    internal const int DisplayableTextOk = 0;
    internal const int DisplayableTextInvalidArgument = 1;
    internal const int DisplayableTextDestinationTooSmall = 2;
    internal const int DisplayableTextInternalFailure = 3;
}
