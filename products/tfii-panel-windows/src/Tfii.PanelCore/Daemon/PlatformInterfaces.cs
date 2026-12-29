// The Win32 calls the daemon client makes, each behind a small interface so
// the core is tested with doubles. The real implementations are in
// Tfii.PanelWin32 and decide nothing.

using System;
using System.Threading;
using System.Threading.Tasks;
using Tfii.Protocol;

namespace Tfii.PanelCore.Daemon;

/// <summary>A connected pipe to the daemon, or to whatever holds its name.</summary>
public interface IDaemonPipe : IDisposable
{
    /// <summary>
    /// The SID, in its string form, of the user of the process at the other
    /// end (GetNamedPipeServerProcessId, then that process's token), or null
    /// when it cannot be read.
    /// </summary>
    string? ServerUserSecurityIdentifier();

    /// <summary>
    /// The SID, in its string form, of the owner of the pipe itself, or null
    /// when it cannot be read. Unlike a process id it cannot come to mean
    /// another process once the server has ended.
    /// </summary>
    string? OwnerSecurityIdentifier();

    Task WriteAsync(ReadOnlyMemory<byte> bytes, CancellationToken cancellation);

    /// <summary>Reads what has arrived; 0 when the other end has closed.</summary>
    Task<int> ReadAsync(Memory<byte> destination, CancellationToken cancellation);
}

/// <summary>How opening the pipe went.</summary>
public enum PipeOpenStatus
{
    Opened,

    /// <summary>No pipe of that name: the daemon is not running (ERROR_FILE_NOT_FOUND).</summary>
    Missing,

    /// <summary>Every instance is connected to another client for the moment (ERROR_PIPE_BUSY).</summary>
    Busy,

    /// <summary>Anything else, which waiting will not mend.</summary>
    Other,
}

public sealed record PipeOpening(PipeOpenStatus Status, IDaemonPipe? Pipe, int SystemErrorCode);

/// <summary>
/// Opens the pipe with CreateFile at identification level
/// (SECURITY_SQOS_PRESENT with SECURITY_IDENTIFICATION), so whatever holds
/// the instance can learn who the panel is but never act as it.
/// </summary>
public interface IPipeOpener
{
    PipeOpening Open(string pipeName);
}

/// <summary>The panel's own user and session, read from its process token.</summary>
public interface IAccountIdentity
{
    /// <summary>The user's SID in its string form, or null when it cannot be read.</summary>
    string? OwnUserSecurityIdentifier();

    /// <summary>The Remote Desktop Services session id of this process, or null.</summary>
    uint? SessionId();
}

/// <summary>Time, so waits and timeouts are tested without waiting.</summary>
public interface IPanelClock
{
    TimeSpan Elapsed { get; }

    Task Delay(TimeSpan duration, CancellationToken cancellation);
}

/// <summary>The real clock.</summary>
public sealed class SystemPanelClock : IPanelClock
{
    private readonly System.Diagnostics.Stopwatch started = System.Diagnostics.Stopwatch.StartNew();

    public TimeSpan Elapsed => started.Elapsed;

    public Task Delay(TimeSpan duration, CancellationToken cancellation) => Task.Delay(duration, cancellation);
}

/// <summary>What lending the foreground came to (section 9, WD23).</summary>
public enum LendingStatus
{
    Lent,

    /// <summary>Windows refused, most often because the panel is not in front.</summary>
    Refused,

    /// <summary>The provider has no single live session with a process id; nothing was lent.</summary>
    NoProcessKnown,

    /// <summary>The platform has no foreground lock to lend through.</summary>
    NoLender,

    InvalidArgument,

    InternalFailure,
}

public sealed record LendingOutcome(LendingStatus Status, uint ProcessId);

/// <summary>
/// The lending decision of shared/rust/tfii-foreground-lending and its one
/// AllowSetForegroundWindow call, reached through tfii-drawn-panel-ffi's C
/// ABI so the rule is written once. It never lends to every process
/// (ASFW_ANY) nor to process 0.
/// </summary>
public interface IForegroundLending
{
    LendingOutcome LendTo(ProviderId provider, ProviderSummaryList providers);
}

/// <summary>
/// The displayable text rule every tfii consumer shows provider text by
/// (shared/rust/tfii-displayable-text), reached through the C ABI.
/// </summary>
public interface IDisplayableText
{
    string Displayable(string text);
}
