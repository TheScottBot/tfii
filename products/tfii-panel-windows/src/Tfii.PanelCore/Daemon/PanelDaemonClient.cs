// What the view model asks of the daemon: a search, with the kinds the
// welcome declared, and a focus preceded by lending the foreground (section
// 9, WD23): list the providers, lend to the one live session of the Thing's
// own provider through the shared Rust decision, and send focus whatever
// lending came to, so the result reports any refusal. A session that has
// ended is replaced by a new one at the next call; T12b's application wires
// the reconnection and change events around it.

using System;
using System.Collections.Generic;
using System.Threading;
using System.Threading.Tasks;
using Tfii.Protocol;

namespace Tfii.PanelCore.Daemon;

/// <summary>A search's results, with the kinds the daemon declared.</summary>
public sealed record DaemonSearchAnswer(IReadOnlyList<SearchResult> Results, IReadOnlyList<KindDeclaration> Kinds);

/// <summary>The daemon as the view model sees it.</summary>
public interface IPanelDaemonClient
{
    Task<DaemonAnswer<DaemonSearchAnswer>> SearchAsync(Query query, CancellationToken cancellation);

    /// <summary>Lends the foreground to the Thing's provider, then focuses the Thing.</summary>
    Task<DaemonAnswer<FocusOutcome>> FocusAsync(ThingId thing, ProviderId provider, CancellationToken cancellation);
}

/// <summary>Logs one event with its fields, never a value from provider text.</summary>
public interface IPanelLog
{
    void Record(string eventName, IReadOnlyDictionary<string, string> fields);
}

public sealed class PanelDaemonClient(
    Func<CancellationToken, Task<DaemonAnswer<DaemonSession>>> connect,
    IForegroundLending lending,
    IPanelLog log) : IPanelDaemonClient
{
    private DaemonSession? session;

    public async Task<DaemonAnswer<DaemonSearchAnswer>> SearchAsync(Query query, CancellationToken cancellation)
    {
        DaemonAnswer<DaemonSession> connected = await SessionAsync(cancellation).ConfigureAwait(false);
        if (connected.Failure is DaemonCallFailure failure)
        {
            return DaemonAnswer<DaemonSearchAnswer>.Failed(failure);
        }

        DaemonSession open = connected.Value!;
        DaemonAnswer<IReadOnlyList<SearchResult>> answer = await open.SearchAsync(
            query,
            new SearchLimit(DaemonContract.SearchResultLimit),
            cancellation).ConfigureAwait(false);
        return answer.Failure is DaemonCallFailure searchFailure
            ? DaemonAnswer<DaemonSearchAnswer>.Failed(searchFailure)
            : DaemonAnswer<DaemonSearchAnswer>.Success(new DaemonSearchAnswer(answer.Value!, open.Welcome.Kinds));
    }

    public async Task<DaemonAnswer<FocusOutcome>> FocusAsync(ThingId thing, ProviderId provider, CancellationToken cancellation)
    {
        DaemonAnswer<DaemonSession> connected = await SessionAsync(cancellation).ConfigureAwait(false);
        if (connected.Failure is DaemonCallFailure failure)
        {
            return DaemonAnswer<FocusOutcome>.Failed(failure);
        }

        DaemonSession open = connected.Value!;
        DaemonAnswer<ProviderSummaryList> providers = await open.ProvidersAsync(cancellation).ConfigureAwait(false);
        if (providers.Value is ProviderSummaryList listed)
        {
            LendingOutcome lent = lending.LendTo(provider, listed);
            log.Record("foreground_lending", new Dictionary<string, string>
            {
                ["outcome"] = lent.Status.ToString(),
                ["process_id"] = lent.ProcessId.ToString(System.Globalization.CultureInfo.InvariantCulture),
            });
        }
        else
        {
            log.Record("foreground_lending", new Dictionary<string, string>
            {
                ["outcome"] = "providers_unavailable",
                ["reason"] = providers.Failure!.Category,
            });
        }

        // Focus is sent whatever lending came to (section 9).
        return await open.FocusAsync(thing, cancellation).ConfigureAwait(false);
    }

    private async Task<DaemonAnswer<DaemonSession>> SessionAsync(CancellationToken cancellation)
    {
        if (session is { HasEnded: false } open)
        {
            return DaemonAnswer<DaemonSession>.Success(open);
        }

        session?.Dispose();
        session = null;
        DaemonAnswer<DaemonSession> connected = await connect(cancellation).ConfigureAwait(false);
        session = connected.Value;
        return connected;
    }
}
