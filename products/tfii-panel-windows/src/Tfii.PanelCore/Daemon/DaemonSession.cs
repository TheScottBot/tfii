// One consumer connection to the daemon (TRANSPORT.md, sections 3 and 4):
// hello first, at this build's protocol version (0.3), then one call at a
// time. The daemon answers a connection's requests in order, so a call
// writes its line and reads lines until its own answer, setting aside
// change events, which the panel does not subscribe to here. A call that
// times out, a line that cannot be written in time, and an oversized line
// end the session: the stream is no
// longer known to be at a line boundary, and a late answer would be read as
// the next call's.

using System;
using System.Collections.Generic;
using System.IO;
using System.Threading;
using System.Threading.Tasks;
using Tfii.Protocol;

namespace Tfii.PanelCore.Daemon;

/// <summary>What the daemon said in its welcome.</summary>
public sealed record DaemonWelcome(ProtocolVersion ProtocolVersion, IReadOnlyList<KindDeclaration> Kinds);

/// <summary>Counts of lines the session set aside, for the log.</summary>
public sealed record DaemonSessionCounters(int UndecodableLines, int UnexpectedMessages, int UnexpectedResponses);

public sealed class DaemonSession : IDisposable
{
    private const int ReadChunkBytes = 64 * 1024;

    private readonly IDaemonPipe pipe;
    private readonly IPanelClock clock;
    private readonly SemaphoreSlim oneCallAtATime = new(1, 1);
    private readonly MemoryStream partialLine = new();
    private readonly Queue<byte[]> completeLines = new();
    private readonly byte[] readChunk = new byte[ReadChunkBytes];
    private long lastRequestId;
    private int undecodableLines;
    private int unexpectedMessages;
    private int unexpectedResponses;

    private DaemonSession(IDaemonPipe pipe, IPanelClock clock)
    {
        this.pipe = pipe;
        this.clock = clock;
        Welcome = new DaemonWelcome(ProtocolConstants.ProtocolVersion, []);
    }

    public DaemonWelcome Welcome { get; private set; }

    public bool HasEnded { get; private set; }

    public DaemonSessionCounters Counters => new(undecodableLines, unexpectedMessages, unexpectedResponses);

    /// <summary>Says hello as a consumer. The pipe is the session's from here, and closed on failure.</summary>
    public static async Task<DaemonAnswer<DaemonSession>> OpenAsync(
        IDaemonPipe pipe,
        ClientName clientName,
        IPanelClock clock,
        CancellationToken cancellation)
    {
        ArgumentNullException.ThrowIfNull(pipe);
        ArgumentNullException.ThrowIfNull(clientName);
        ArgumentNullException.ThrowIfNull(clock);
        DaemonSession session = new(pipe, clock);
        DaemonAnswer<ResultBody> answer = await session.CallAsync(
            requestId => new Request.Hello(
                requestId,
                new HelloParams.Consumer(ProtocolConstants.ProtocolVersion, clientName)),
            cancellation).ConfigureAwait(false);
        if (answer.Failure is DaemonCallFailure failure)
        {
            session.Dispose();
            return DaemonAnswer<DaemonSession>.Failed(failure);
        }

        if (answer.Value is not ResultBody.Hello hello)
        {
            session.Dispose();
            return DaemonAnswer<DaemonSession>.Failed(new DaemonCallFailure.UnexpectedResult());
        }

        if (hello.Session is not SessionGrant.Consumer)
        {
            session.Dispose();
            return DaemonAnswer<DaemonSession>.Failed(new DaemonCallFailure.WrongGrant());
        }

        session.Welcome = new DaemonWelcome(hello.Protocol, hello.Kinds.Elements);
        return DaemonAnswer<DaemonSession>.Success(session);
    }

    public async Task<DaemonAnswer<IReadOnlyList<SearchResult>>> SearchAsync(Query query, SearchLimit limit, CancellationToken cancellation)
    {
        DaemonAnswer<ResultBody> answer = await CallAsync(
            requestId => new Request.ThingsSearch(requestId, new ThingsSearchParams(query, limit)),
            cancellation).ConfigureAwait(false);
        return Expect(answer, (ResultBody.ThingsSearch search) => search.Results.Elements);
    }

    public async Task<DaemonAnswer<FocusOutcome>> FocusAsync(ThingId thing, CancellationToken cancellation)
    {
        DaemonAnswer<ResultBody> answer = await CallAsync(
            requestId => new Request.ThingsFocus(requestId, new ThingsFocusParams(thing)),
            cancellation).ConfigureAwait(false);
        return Expect(answer, (ResultBody.ThingsFocus focus) => focus.Outcome);
    }

    public async Task<DaemonAnswer<ProviderSummaryList>> ProvidersAsync(CancellationToken cancellation)
    {
        DaemonAnswer<ResultBody> answer = await CallAsync(
            requestId => new Request.ProvidersList(requestId, new EmptyParams()),
            cancellation).ConfigureAwait(false);
        return Expect(answer, (ResultBody.ProvidersList list) => list.Providers);
    }

    public void Dispose()
    {
        HasEnded = true;
        pipe.Dispose();
        oneCallAtATime.Dispose();
        partialLine.Dispose();
    }

    private static DaemonAnswer<TValue> Expect<TResult, TValue>(DaemonAnswer<ResultBody> answer, Func<TResult, TValue> take)
        where TResult : ResultBody
    {
        if (answer.Failure is DaemonCallFailure failure)
        {
            return DaemonAnswer<TValue>.Failed(failure);
        }

        return answer.Value is TResult result
            ? DaemonAnswer<TValue>.Success(take(result))
            : DaemonAnswer<TValue>.Failed(new DaemonCallFailure.UnexpectedResult());
    }

    private async Task<DaemonAnswer<ResultBody>> CallAsync(Func<RequestId, Request> buildRequest, CancellationToken cancellation)
    {
        await oneCallAtATime.WaitAsync(cancellation).ConfigureAwait(false);
        try
        {
            if (HasEnded)
            {
                return DaemonAnswer<ResultBody>.Failed(new DaemonCallFailure.ConnectionEnded());
            }

            lastRequestId++;
            RequestId requestId = new(lastRequestId);
            byte[] line;
            try
            {
                line = ProtocolLine.Encode(buildRequest(requestId));
            }
            catch (LineRefusedException)
            {
                return DaemonAnswer<ResultBody>.Failed(new DaemonCallFailure.RequestUnencodable());
            }

            if (!await WithinAsync(pipe.WriteAsync(line, cancellation), DaemonContract.WriteTimeout, cancellation).ConfigureAwait(false))
            {
                End();
                return DaemonAnswer<ResultBody>.Failed(new DaemonCallFailure.TimedOut());
            }

            Task<DaemonAnswer<ResultBody>> reading = ReadAnswerAsync(requestId.Value, cancellation);
            if (!await WithinAsync(reading, DaemonContract.CallTimeout, cancellation).ConfigureAwait(false))
            {
                End();
                return DaemonAnswer<ResultBody>.Failed(new DaemonCallFailure.TimedOut());
            }

            return await reading.ConfigureAwait(false);
        }
        catch (Exception failure) when (failure is IOException or ObjectDisposedException)
        {
            End();
            return DaemonAnswer<ResultBody>.Failed(new DaemonCallFailure.ConnectionEnded());
        }
        finally
        {
            ReleaseTurn();
        }
    }

    private void ReleaseTurn()
    {
        try
        {
            oneCallAtATime.Release();
        }
        catch (ObjectDisposedException)
        {
            // The session was disposed while the call ran.
        }
    }

    /// <summary>Whether the task finished within the bound; a write or read past it is abandoned with the session. Only time can say that an answer is not coming.</summary>
    private async Task<bool> WithinAsync(Task work, TimeSpan bound, CancellationToken cancellation)
    {
        using CancellationTokenSource stopTimer = CancellationTokenSource.CreateLinkedTokenSource(cancellation);
        Task timer = clock.Delay(bound, stopTimer.Token);
        Task first = await Task.WhenAny(work, timer).ConfigureAwait(false);
        await stopTimer.CancelAsync().ConfigureAwait(false);
        if (first != work)
        {
            return false;
        }

        await work.ConfigureAwait(false);
        return true;
    }

    private async Task<DaemonAnswer<ResultBody>> ReadAnswerAsync(long requestId, CancellationToken cancellation)
    {
        while (true)
        {
            byte[]? line = await NextLineAsync(cancellation).ConfigureAwait(false);
            if (line is null)
            {
                End();
                return DaemonAnswer<ResultBody>.Failed(new DaemonCallFailure.ConnectionEnded());
            }

            IncomingMessage message;
            try
            {
                message = ProtocolLine.Decode(line);
            }
            catch (LineRefusedException refusal) when (refusal.Refusal == LineRefusal.Oversized)
            {
                End();
                return DaemonAnswer<ResultBody>.Failed(new DaemonCallFailure.ConnectionEnded());
            }
            catch (LineRefusedException)
            {
                undecodableLines++;
                continue;
            }

            switch (message)
            {
                case IncomingMessage.ResponseLine { Response: Response.Success success } when success.Id.Value == requestId:
                    return DaemonAnswer<ResultBody>.Success(success.Result);
                case IncomingMessage.ResponseLine { Response: Response.Failure refusal } when refusal.Id.Value is null || refusal.Id.Value.Value == requestId:
                    return DaemonAnswer<ResultBody>.Failed(new DaemonCallFailure.Refused(
                        refusal.Error.Data?.Reason,
                        refusal.Error.Code.Value,
                        refusal.Error.Message.Value));
                case IncomingMessage.ResponseLine:
                    unexpectedResponses++;
                    break;
                case IncomingMessage.NotificationLine { Notification: Notification.ChangesEvent }:
                    // No subscription is made here; an event is set aside.
                    break;
                default:
                    unexpectedMessages++;
                    break;
            }
        }
    }

    /// <summary>
    /// The next whole line without its line feed, or null when the daemon
    /// has closed. A line longer than the largest message is given back as
    /// soon as it passes the bound, so it is refused before it is kept.
    /// </summary>
    private async Task<byte[]?> NextLineAsync(CancellationToken cancellation)
    {
        while (completeLines.Count == 0)
        {
            int read = await pipe.ReadAsync(readChunk, cancellation).ConfigureAwait(false);
            if (read == 0)
            {
                return null;
            }

            int start = 0;
            for (int index = 0; index < read; index++)
            {
                if (readChunk[index] == (byte)'\n')
                {
                    partialLine.Write(readChunk, start, index - start);
                    completeLines.Enqueue(partialLine.ToArray());
                    partialLine.SetLength(0);
                    start = index + 1;
                }
            }

            partialLine.Write(readChunk, start, read - start);
            if (partialLine.Length > ProtocolConstants.MaximumMessageBytes)
            {
                byte[] oversized = new byte[ProtocolConstants.MaximumMessageBytes + 1];
                completeLines.Enqueue(oversized);
                partialLine.SetLength(0);
            }
        }

        return completeLines.Dequeue();
    }

    private void End()
    {
        HasEnded = true;
    }
}
