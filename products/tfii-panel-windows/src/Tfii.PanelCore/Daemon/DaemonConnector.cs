// How the panel connects to the daemon on Windows (TRANSPORT.md, section 1,
// Windows, "How a client connects"): form the pipe name from its own token
// and session; open it at identification level; before writing anything,
// check that the process holding the pipe is the panel's own user, and
// close it otherwise, never retrying that as if the daemon were missing;
// and, as a consumer, wait out a busy pipe for at most 500 milliseconds, the
// pause doubling from 5 to at most 50, but not wait for a daemon that is not
// there. Then hello, at this build's protocol version, 0.3.

using System;
using System.Threading;
using System.Threading.Tasks;
using Tfii.Protocol;

namespace Tfii.PanelCore.Daemon;

public sealed class DaemonConnector(IAccountIdentity identity, IPipeOpener opener, IPanelClock clock)
{
    /// <summary>The least pause, so a pause can never be zero.</summary>
    private static readonly TimeSpan LeastPause = TimeSpan.FromMilliseconds(1);

    /// <summary>Opens a session with the daemon of this user in this session.</summary>
    public async Task<DaemonAnswer<DaemonSession>> ConnectAsync(CancellationToken cancellation)
    {
        string? ownUser = identity.OwnUserSecurityIdentifier();
        uint? sessionId = identity.SessionId();
        if (ownUser is null || sessionId is null)
        {
            return DaemonAnswer<DaemonSession>.Failed(
                new DaemonCallFailure.Unreachable("this process's own user or session could not be read"));
        }

        DaemonAnswer<IDaemonPipe> opened = await OpenWaitingOutBusyAsync(
            DaemonContract.PipeName(ownUser, sessionId.Value),
            cancellation).ConfigureAwait(false);
        if (opened.Failure is DaemonCallFailure openFailure)
        {
            return DaemonAnswer<DaemonSession>.Failed(openFailure);
        }

        IDaemonPipe pipe = opened.Value!;
        foreach (string? found in new[] { pipe.OwnerSecurityIdentifier(), pipe.ServerUserSecurityIdentifier() })
        {
            if (found is null || !string.Equals(found, ownUser, StringComparison.Ordinal))
            {
                pipe.Dispose();
                return DaemonAnswer<DaemonSession>.Failed(new DaemonCallFailure.ServerUserMismatch(AnotherUser: found is not null));
            }
        }

        return await DaemonSession.OpenAsync(pipe, new ClientName(DaemonContract.ClientName), clock, cancellation)
            .ConfigureAwait(false);
    }

    private async Task<DaemonAnswer<IDaemonPipe>> OpenWaitingOutBusyAsync(string pipeName, CancellationToken cancellation)
    {
        TimeSpan firstAttempt = clock.Elapsed;
        TimeSpan pause = DaemonContract.BusyPipeFirstPause;
        while (true)
        {
            PipeOpening opening = opener.Open(pipeName);
            if (opening.Status == PipeOpenStatus.Opened && opening.Pipe is IDaemonPipe pipe)
            {
                return DaemonAnswer<IDaemonPipe>.Success(pipe);
            }

            if (opening.Status != PipeOpenStatus.Busy)
            {
                return DaemonAnswer<IDaemonPipe>.Failed(DaemonCallFailure.OpenFailed(opening.Status, opening.SystemErrorCode));
            }

            TimeSpan left = DaemonContract.BusyPipeGiveUpAfter - (clock.Elapsed - firstAttempt);
            if (left <= TimeSpan.Zero)
            {
                return DaemonAnswer<IDaemonPipe>.Failed(DaemonCallFailure.OpenFailed(PipeOpenStatus.Busy, opening.SystemErrorCode));
            }

            // The last pause is cut short, so the last attempt falls on the
            // bound rather than up to a whole pause past it. A timer, as in
            // tfii-client: .NET tells of no free instance, and one is free
            // again as soon as the daemon has made it.
            await clock.Delay(pause < left ? pause : left, cancellation).ConfigureAwait(false);
            pause = TimeSpan.FromTicks(Math.Max(
                Math.Min(pause.Ticks * 2, DaemonContract.BusyPipeLongestPause.Ticks),
                LeastPause.Ticks));
        }
    }
}
