// The thin Win32 side of each interface the core declares. Each makes the
// system call and reports what it said; every decision is the core's, and
// is tested there with doubles.

using System;
using System.Diagnostics;
using System.IO;
using System.Runtime.InteropServices;
using System.Runtime.Versioning;
using System.Security.Principal;
using System.Text;
using System.Text.Json;
using System.Threading;
using System.Threading.Tasks;
using Microsoft.Win32.SafeHandles;
using Tfii.PanelCore.Daemon;
using Tfii.PanelCore.Triggers;
using Tfii.Protocol;

namespace Tfii.PanelWin32;

/// <summary>The panel's own user and session, from its process token.</summary>
[SupportedOSPlatform("windows")]
public sealed class Win32AccountIdentity : IAccountIdentity
{
    public string? OwnUserSecurityIdentifier()
    {
        using WindowsIdentity current = WindowsIdentity.GetCurrent();
        return current.User?.Value;
    }

    public uint? SessionId()
    {
        using Process current = Process.GetCurrentProcess();
        return current.SessionId >= 0 ? (uint)current.SessionId : null;
    }
}

/// <summary>Opens the daemon's pipe at identification level.</summary>
[SupportedOSPlatform("windows")]
public sealed class Win32PipeOpener : IPipeOpener
{
    public PipeOpening Open(string pipeName)
    {
        SafeFileHandle handle = NativeMethods.CreateFile(
            pipeName,
            NativeMethods.GenericRead | NativeMethods.GenericWrite,
            shareMode: 0,
            IntPtr.Zero,
            NativeMethods.OpenExisting,
            NativeMethods.FileFlagOverlapped | NativeMethods.SecuritySqosPresent | NativeMethods.SecurityIdentification,
            IntPtr.Zero);
        if (handle.IsInvalid)
        {
            int systemErrorCode = Marshal.GetLastPInvokeError();
            handle.Dispose();
            PipeOpenStatus status = systemErrorCode switch
            {
                NativeMethods.ErrorFileNotFound => PipeOpenStatus.Missing,
                NativeMethods.ErrorPipeBusy => PipeOpenStatus.Busy,
                _ => PipeOpenStatus.Other,
            };
            return new PipeOpening(status, null, systemErrorCode);
        }

        return new PipeOpening(PipeOpenStatus.Opened, new Win32DaemonPipe(handle), 0);
    }
}

/// <summary>A connected client end of the daemon's pipe.</summary>
[SupportedOSPlatform("windows")]
public sealed class Win32DaemonPipe : IDaemonPipe
{
    private readonly SafeFileHandle handle;
    private readonly FileStream stream;

    internal Win32DaemonPipe(SafeFileHandle handle)
    {
        this.handle = handle;
        stream = new FileStream(handle, FileAccess.ReadWrite, bufferSize: 0, isAsync: true);
    }

    public string? ServerUserSecurityIdentifier()
    {
        if (!NativeMethods.GetNamedPipeServerProcessId(handle, out uint serverProcessId))
        {
            return null;
        }

        using SafeProcessHandle process = NativeMethods.OpenProcess(
            NativeMethods.ProcessQueryLimitedInformation,
            inheritHandle: false,
            serverProcessId);
        if (process.IsInvalid)
        {
            return null;
        }

        if (!NativeMethods.OpenProcessToken(process, NativeMethods.TokenQuery, out SafeAccessTokenHandle token))
        {
            token.Dispose();
            return null;
        }

        using (token)
        {
            using WindowsIdentity server = new(token.DangerousGetHandle());
            return server.User?.Value;
        }
    }

    public string? OwnerSecurityIdentifier()
    {
        uint status = NativeMethods.GetSecurityInfo(
            handle,
            NativeMethods.KernelObject,
            NativeMethods.OwnerSecurityInformation,
            out IntPtr owner,
            IntPtr.Zero,
            IntPtr.Zero,
            IntPtr.Zero,
            out IntPtr descriptor);
        if (status != 0)
        {
            return null;
        }

        // The owner points into the descriptor, which is freed once copied from.
        try
        {
            return owner == IntPtr.Zero ? null : new SecurityIdentifier(owner).Value;
        }
        finally
        {
            _ = NativeMethods.LocalFree(descriptor);
        }
    }

    public Task WriteAsync(ReadOnlyMemory<byte> bytes, CancellationToken cancellation)
    {
        return stream.WriteAsync(bytes, cancellation).AsTask();
    }

    public Task<int> ReadAsync(Memory<byte> destination, CancellationToken cancellation)
    {
        return stream.ReadAsync(destination, cancellation).AsTask();
    }

    public void Dispose()
    {
        stream.Dispose();
        handle.Dispose();
    }
}

/// <summary>RegisterHotKey on the calling thread's message queue.</summary>
[SupportedOSPlatform("windows")]
public sealed class Win32HotKeyRegistrar : IHotKeyRegistrar
{
    public int Register(int hotKeyIdentifier, uint modifierFlags, uint virtualKey)
    {
        return NativeMethods.RegisterHotKey(IntPtr.Zero, hotKeyIdentifier, modifierFlags, virtualKey)
            ? 0
            : Marshal.GetLastPInvokeError();
    }

    public void Unregister(int hotKeyIdentifier)
    {
        _ = NativeMethods.UnregisterHotKey(IntPtr.Zero, hotKeyIdentifier);
    }
}

/// <summary>
/// The shared Rust rules through tfii-drawn-panel-ffi's C ABI
/// (include/tfii_panel_rules.h): the lending decision with its one
/// AllowSetForegroundWindow call, and the displayable text rule.
/// </summary>
public sealed class RustPanelRules : IForegroundLending, IDisplayableText
{
    public LendingOutcome LendTo(ProviderId provider, ProviderSummaryList providers)
    {
        ArgumentNullException.ThrowIfNull(provider);
        ArgumentNullException.ThrowIfNull(providers);
        byte[] providerId = Encoding.UTF8.GetBytes(provider.Value);
        byte[] providersJson = ProvidersJson(providers);
        int status = NativeMethods.LendForeground(
            providerId,
            (nuint)providerId.Length,
            providersJson,
            (nuint)providersJson.Length,
            out uint lentProcessId);
        LendingStatus lending = status switch
        {
            PanelRulesAbi.LendingLent => LendingStatus.Lent,
            PanelRulesAbi.LendingRefused => LendingStatus.Refused,
            PanelRulesAbi.LendingNoProcessKnown => LendingStatus.NoProcessKnown,
            PanelRulesAbi.LendingNoLender => LendingStatus.NoLender,
            PanelRulesAbi.LendingInvalidArgument => LendingStatus.InvalidArgument,
            _ => LendingStatus.InternalFailure,
        };
        return new LendingOutcome(lending, lentProcessId);
    }

    /// <summary>The text as the shared rule shows it; on any refusal, nothing, so no unchecked text is shown.</summary>
    public string Displayable(string text)
    {
        ArgumentNullException.ThrowIfNull(text);
        byte[] source = Encoding.UTF8.GetBytes(text);
        byte[] destination = new byte[source.Length];
        int status = NativeMethods.DisplayableText(
            source,
            (nuint)source.Length,
            destination,
            (nuint)destination.Length,
            out nuint writtenLength);
        return status == PanelRulesAbi.DisplayableTextOk
            ? Encoding.UTF8.GetString(destination, 0, (int)writtenLength)
            : string.Empty;
    }

    internal static byte[] ProvidersJson(ProviderSummaryList providers)
    {
        using MemoryStream encoded = new();
        using (Utf8JsonWriter writer = new(encoded))
        {
            providers.WriteJson(writer);
        }

        return encoded.ToArray();
    }
}
