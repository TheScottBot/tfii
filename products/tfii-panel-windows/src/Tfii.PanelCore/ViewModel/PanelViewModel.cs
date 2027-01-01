// The panel's state, as the macOS panel's PanelViewModel.swift holds it: the
// query, the result rows, the selection and each row's context line, and the
// notice shown in place of results. It knows nothing of WinUI; T12b's window
// draws it and feeds it keys. Every text from a provider is shown through the
// shared displayable text rule. Calls are made on the panel's one UI thread.

using System;
using System.Collections.Generic;
using System.Linq;
using System.Threading;
using System.Threading.Tasks;
using Tfii.PanelCore.Daemon;
using Tfii.Protocol;

namespace Tfii.PanelCore.ViewModel;

public enum SummonOrigin
{
    Trigger,
    Link,
    TrayMenu,
}

public enum SelectionMove
{
    Up,
    Down,
    First,
    Last,
}

public enum DismissReason
{
    Escape,
    LostFocus,
    Trigger,
    Focused,
}

/// <summary>
/// One result as the panel shows it. <c>HasPosition</c> says whether the
/// Thing has a place among its siblings, as a browser tab has. Only such a
/// Thing's line names neighbours (section 7), so an arrow in any other line
/// is part of a parent's title. The text alone could not tell the two apart.
/// </summary>
public sealed record PanelResultRow(
    ThingId ThingId,
    ProviderId Provider,
    string Title,
    string Context,
    string KindLabel,
    string ApplicationName,
    string ApplicationIdentifier,
    Icon? Icon,
    string? UnavailableReason,
    bool HasPosition)
{
    /// <summary>
    /// Shown between the parts of the lines under the title, as the daemon
    /// separates the parts of its context line (section 7).
    /// </summary>
    public const string DetailSeparator = " · ";

    /// <summary>
    /// How the daemon's line begins the part naming the neighbour to the
    /// left of a Thing such as a browser tab (section 7).
    /// </summary>
    private const string LeftNeighbourPart = DetailSeparator + "← ";

    /// <summary>The same for the neighbour to the right.</summary>
    private const string RightNeighbourPart = DetailSeparator + "→ ";

    /// <summary>
    /// Put before each arrow shown. The arrows and separators have no
    /// direction of their own, so without the mark a right to left title
    /// would give the line its direction and take its arrow's or the other
    /// title's place. It is added here because the displayable text rule
    /// removes any that comes with the daemon's line.
    /// </summary>
    private const string LeftToRightMark = "\u200E";

    /// <summary>The left part as shown, its arrow after the mark.</summary>
    private const string ShownLeftNeighbourPart = DetailSeparator + LeftToRightMark + "← ";

    /// <summary>The same for the neighbour to the right.</summary>
    private const string ShownRightNeighbourPart = DetailSeparator + LeftToRightMark + "→ ";

    /// <summary>
    /// The daemon's context line, which already names the application and
    /// the kind (section 7), so the row never puts them in front of it
    /// again. Only when the daemon gave an empty line are the application
    /// and kind named here instead, so the row is still told apart by text.
    /// </summary>
    public string ShownContext => Context.Length > 0
        ? Context
        : string.Join(DetailSeparator, new[] { ApplicationName, KindLabel }.Where(part => part.Length > 0));

    /// <summary>
    /// The line under the title: the context without its neighbours, then why
    /// the Thing cannot be focused, if it cannot.
    /// </summary>
    public string Detail => string.Join(
        DetailSeparator,
        new[] { ContextWithoutNeighbours, UnavailableReason ?? string.Empty }.Where(part => part.Length > 0));

    /// <summary>
    /// The line under the detail line, for a Thing with neighbours: each
    /// neighbour's title after its arrow, kept in its place by a mark that
    /// is not seen.
    /// </summary>
    public string? NeighbourLine => NeighboursSeparator is int separator
        ? ShownContext[separator..]
            .Replace(LeftNeighbourPart, ShownLeftNeighbourPart, StringComparison.Ordinal)
            .Replace(RightNeighbourPart, ShownRightNeighbourPart, StringComparison.Ordinal)[DetailSeparator.Length..]
        : null;

    /// <summary>
    /// What a screen reader reads for the row: the title, the context with
    /// its separators read as pauses rather than as middle dots and the
    /// neighbours' arrows as <c>left:</c> and <c>right:</c>, and why it
    /// cannot be focused.
    /// </summary>
    public string AccessibilityLabel => string.Join(
        ", ",
        new[] { Title, SpokenContext, UnavailableReason ?? string.Empty }.Where(part => part.Length > 0));

    /// <summary>
    /// Where the neighbours' part of the shown context begins, at the
    /// separator before its first arrow, for a Thing that has neighbours.
    /// </summary>
    private int? NeighboursSeparator
    {
        get
        {
            if (!HasPosition)
            {
                return null;
            }

            int left = ShownContext.IndexOf(LeftNeighbourPart, StringComparison.Ordinal);
            int right = ShownContext.IndexOf(RightNeighbourPart, StringComparison.Ordinal);
            if (left < 0 && right < 0)
            {
                return null;
            }

            return left < 0 || (right >= 0 && right < left) ? right : left;
        }
    }

    private string ContextWithoutNeighbours => NeighboursSeparator is int separator
        ? ShownContext[..separator]
        : ShownContext;

    private string NamedContext => HasPosition
        ? ShownContext
            .Replace(LeftNeighbourPart, ", left: ", StringComparison.Ordinal)
            .Replace(RightNeighbourPart, ", right: ", StringComparison.Ordinal)
        : ShownContext;

    private string SpokenContext => NamedContext.Replace(DetailSeparator, ", ", StringComparison.Ordinal);
}

public sealed class PanelViewModel(IPanelDaemonClient client, IDisplayableText displayableText, IPanelLog log)
{
    private int searchGeneration;
    private int? announcedResultCount;

    /// <summary>
    /// The focus in flight that this summon asked for. While there is one,
    /// losing focus is the focus working, so it does not dismiss. A new
    /// summon leaves an earlier one's focus behind, whose answer never
    /// dismisses it.
    /// </summary>
    private int? focusInFlight;
    private int focusCount;

    /// <summary>
    /// Raised by every failed focus shown, so a search begun before it does
    /// not take its notice away.
    /// </summary>
    private int focusFailureCount;

    /// <summary>Whether the query as it now stands still waits for its results.</summary>
    private bool queryUnanswered;

    /// <summary>Return pressed while the query waited: acted on with its results.</summary>
    private bool returnHeld;

    /// <summary>Whether the person moved to the selected row themselves since typing.</summary>
    private bool selectionWasChosen;
    private PanelNotice? noticeBehindFocus;

    public bool IsShown { get; private set; }

    /// <summary>How many times the window should take keyboard focus.</summary>
    public int FocusRequests { get; private set; }

    /// <summary>The query as typed.</summary>
    public string QueryText { get; private set; } = string.Empty;

    public IReadOnlyList<PanelResultRow> Rows { get; private set; } = [];

    public int? SelectedIndex { get; private set; }

    public PanelNotice? Notice { get; private set; }

    /// <summary>The last text for a screen reader to announce.</summary>
    public string? Announcement { get; private set; }

    public int AnnouncementCount { get; private set; }

    public event EventHandler? Changed;

    public static string ResultCountText(int count) => count switch
    {
        0 => "No results",
        1 => "1 result",
        _ => string.Create(System.Globalization.CultureInfo.InvariantCulture, $"{count} results"),
    };

    /// <summary>Shows the panel, empty, and searches; the trigger dismisses a shown panel.</summary>
    public async Task SummonAsync(SummonOrigin origin, CancellationToken cancellation)
    {
        if (IsShown)
        {
            if (origin == SummonOrigin.Trigger)
            {
                Dismiss(DismissReason.Trigger);
            }
            else
            {
                FocusRequests++;
                OnChanged();
            }

            return;
        }

        IsShown = true;
        FocusRequests++;
        QueryText = string.Empty;
        Rows = [];
        SelectedIndex = null;
        Notice = null;
        noticeBehindFocus = null;
        announcedResultCount = null;
        focusInFlight = null;
        QueryNeedsAnswer();
        OnChanged();
        await SearchAsync(cancellation).ConfigureAwait(true);
    }

    public void Dismiss(DismissReason reason)
    {
        if (!IsShown || (reason == DismissReason.LostFocus && focusInFlight is not null))
        {
            return;
        }

        IsShown = false;
        searchGeneration++;
        queryUnanswered = false;
        returnHeld = false;
        Rows = [];
        SelectedIndex = null;
        Notice = null;
        noticeBehindFocus = null;
        OnChanged();
    }

    public async Task QueryChangedAsync(string text, CancellationToken cancellation)
    {
        if (!IsShown)
        {
            return;
        }

        QueryText = text;
        QueryNeedsAnswer();
        await SearchAsync(cancellation).ConfigureAwait(true);
    }

    public void MoveSelection(SelectionMove move)
    {
        if (SelectedIndex is not int current || Rows.Count == 0)
        {
            return;
        }

        SelectedIndex = move switch
        {
            SelectionMove.Up => Math.Max(0, current - 1),
            SelectionMove.Down => Math.Min(Rows.Count - 1, current + 1),
            SelectionMove.First => 0,
            _ => Rows.Count - 1,
        };
        selectionWasChosen = true;
        OnChanged();
    }

    public void Select(int index)
    {
        if (index < 0 || index >= Rows.Count)
        {
            return;
        }

        SelectedIndex = index;
        selectionWasChosen = true;
        OnChanged();
    }

    /// <summary>
    /// Focuses the selected Thing; the panel goes on a success and stays with
    /// a notice otherwise. Until the query has its results, the row selected
    /// for it is not known, so a Return waits for them, unless the person
    /// chose a row they could see.
    /// </summary>
    public async Task ConfirmAsync(CancellationToken cancellation)
    {
        if (focusInFlight is not null || !IsShown)
        {
            return;
        }

        if (queryUnanswered && !selectionWasChosen)
        {
            returnHeld = true;
            return;
        }

        if (SelectedIndex is not int index || index >= Rows.Count)
        {
            return;
        }

        PanelResultRow row = Rows[index];
        returnHeld = false;
        int thisFocus = ++focusCount;
        focusInFlight = thisFocus;
        bool summonedSince;
        DaemonAnswer<FocusOutcome> answer;
        try
        {
            answer = await client.FocusAsync(row.ThingId, row.Provider, cancellation).ConfigureAwait(true);
        }
        finally
        {
            summonedSince = focusInFlight != thisFocus;
            if (!summonedSince)
            {
                focusInFlight = null;
            }
        }

        PanelNotice failure;

        switch (answer.Value)
        {
            case FocusOutcome.Focused:
                Record("focus_result", "focused");
                if (!summonedSince)
                {
                    Dismiss(DismissReason.Focused);
                }

                return;
            case FocusOutcome.NotFound:
                Record("focus_result", "not_found");
                failure = new PanelNotice.ThingGone();
                break;
            case FocusOutcome.Failed failed:
                Record("focus_result", "failed");
                failure = new PanelNotice.FocusFailed(
                    failed.Reason,
                    failed.Detail is Detail detail ? displayableText.Displayable(detail.Value) : null);
                break;
            default:
                failure = FailureNotice(answer.Failure!);
                break;
        }

        await ShowAfterFocusAsync(failure, summonedSince, cancellation).ConfigureAwait(true);
    }

    public void PanelDidNotTakeFocus()
    {
        if (!IsShown)
        {
            return;
        }

        if (Notice is PanelNotice shown and not PanelNotice.PanelNotFocused)
        {
            noticeBehindFocus = shown;
        }

        Notice = new PanelNotice.PanelNotFocused();
        Announce(Notice.Text);
        OnChanged();
    }

    public void PanelTookFocus()
    {
        if (Notice is not PanelNotice.PanelNotFocused)
        {
            return;
        }

        Notice = noticeBehindFocus;
        noticeBehindFocus = null;
        OnChanged();
    }

    /// <summary>
    /// The query is new, so nothing on screen answers it yet, and a Return or
    /// a selection made for the one before it no longer counts.
    /// </summary>
    private void QueryNeedsAnswer()
    {
        queryUnanswered = true;
        returnHeld = false;
        selectionWasChosen = false;
    }

    /// <summary>
    /// Searches for the query. <paramref name="keepingNotice"/> leaves the
    /// notice shown, for a search that only brings back the rows behind a
    /// failed focus.
    /// </summary>
    private async Task SearchAsync(CancellationToken cancellation, bool keepingNotice = false)
    {
        searchGeneration++;
        int generation = searchGeneration;
        int? failuresSeen = keepingNotice ? null : focusFailureCount;
        Query boundedQuery;
        try
        {
            boundedQuery = new Query(QueryText);
        }
        catch (ProtocolBoundException)
        {
            queryUnanswered = false;
            returnHeld = false;
            ShowFailure(new PanelNotice.QueryTooLong(Query.MaximumLength));
            return;
        }

        DaemonAnswer<DaemonSearchAnswer> answer = await client.SearchAsync(boundedQuery, cancellation).ConfigureAwait(true);
        if (!IsShown || generation != searchGeneration)
        {
            return;
        }

        queryUnanswered = false;
        bool returnWaited = returnHeld;
        returnHeld = false;
        if (answer.Value is DaemonSearchAnswer found)
        {
            Apply(found, noticeIsOver: failuresSeen == focusFailureCount);
            if (returnWaited)
            {
                await ConfirmAsync(cancellation).ConfigureAwait(true);
            }

            return;
        }

        if (failuresSeen != focusFailureCount)
        {
            // The focus that failed since is what the person waits to hear of.
            ClearRows();
            OnChanged();
            return;
        }

        PanelNotice notice = answer.Failure is DaemonCallFailure.Refused { Reason: RefusalReason.InvalidQuery } refused
            ? new PanelNotice.QueryRefused(displayableText.Displayable(refused.Message))
            : FailureNotice(answer.Failure!);
        ShowFailure(notice);
    }

    private PanelNotice FailureNotice(DaemonCallFailure failure)
    {
        return failure switch
        {
            DaemonCallFailure.Unreachable or DaemonCallFailure.ServerUserMismatch =>
                new PanelNotice.DaemonUnreachable(failure.Explanation),
            DaemonCallFailure.Refused refused =>
                new PanelNotice.DaemonCallFailed($"tfiid refused the request: {displayableText.Displayable(refused.Message)}"),
            _ => new PanelNotice.DaemonCallFailed(failure.Explanation),
        };
    }

    private void Apply(DaemonSearchAnswer found, bool noticeIsOver)
    {
        Dictionary<string, string> kindLabels = new(StringComparer.Ordinal);
        foreach (KindDeclaration declaration in found.Kinds)
        {
            kindLabels.TryAdd(declaration.Kind.Value, declaration.DisplayName?.Value ?? declaration.Kind.Value);
        }

        ThingId? previouslySelected = SelectedIndex is int index && index < Rows.Count ? Rows[index].ThingId : null;
        Rows = found.Results.Select(result => RowFor(result, kindLabels)).ToArray();
        if (Rows.Count == 0)
        {
            SelectedIndex = null;
        }
        else
        {
            int kept = Rows.ToList().FindIndex(row => row.ThingId.Equals(previouslySelected));
            SelectedIndex = kept >= 0 ? kept : 0;
        }

        if (noticeIsOver)
        {
            if (Notice is not PanelNotice.PanelNotFocused)
            {
                Notice = null;
            }

            noticeBehindFocus = null;
        }

        if (announcedResultCount != Rows.Count)
        {
            announcedResultCount = Rows.Count;
            Announce(ResultCountText(Rows.Count));
        }

        OnChanged();
    }

    private PanelResultRow RowFor(SearchResult result, Dictionary<string, string> kindLabels)
    {
        ThingDetails details = result.Thing.Details;
        string? unavailableReason = details.Focusable is Focusability.NotFocusable notFocusable
            ? $"cannot be focused: {ReasonText.ForNotFocusable(notFocusable.Reason)}"
            : null;
        string kind = kindLabels.TryGetValue(details.Kind.Value, out string? label) ? label : details.Kind.Value;
        return new PanelResultRow(
            result.Thing.Id,
            result.Thing.Provider,
            displayableText.Displayable(details.Title.Value),
            displayableText.Displayable(result.Context.Value),
            displayableText.Displayable(kind),
            displayableText.Displayable(details.Application.DisplayName.Value),
            details.Application.BundleIdentifier.Value,
            details.Icon,
            unavailableReason,
            details.Position is not null);
    }

    private void ClearRows()
    {
        Rows = [];
        SelectedIndex = null;
        announcedResultCount = null;
    }

    private void ShowFailure(PanelNotice failureNotice)
    {
        ClearRows();
        SetNotice(failureNotice);
        Announce(failureNotice.Text);
        OnChanged();
    }

    /// <summary>
    /// A focus failure is shown with the rows kept, so the person can try
    /// another. If the panel was dismissed meanwhile it is shown again with
    /// its query searched again, unless it has been summoned and dismissed
    /// since.
    /// </summary>
    private async Task ShowAfterFocusAsync(PanelNotice failureNotice, bool summonedSince, CancellationToken cancellation)
    {
        bool wasDismissed = !IsShown;
        if (wasDismissed && summonedSince)
        {
            return;
        }

        IsShown = true;
        focusFailureCount++;
        SetNotice(failureNotice);
        Announce(failureNotice.Text);
        if (wasDismissed)
        {
            QueryNeedsAnswer();
        }

        OnChanged();
        if (wasDismissed)
        {
            await SearchAsync(cancellation, keepingNotice: true).ConfigureAwait(true);
        }
    }

    private void SetNotice(PanelNotice failureNotice)
    {
        if (Notice is PanelNotice.PanelNotFocused)
        {
            noticeBehindFocus = failureNotice;
        }
        else
        {
            Notice = failureNotice;
        }
    }

    private void Announce(string text)
    {
        Announcement = text;
        AnnouncementCount++;
    }

    private void Record(string eventName, string outcome)
    {
        log.Record(eventName, new Dictionary<string, string> { ["outcome"] = outcome });
    }

    private void OnChanged()
    {
        Changed?.Invoke(this, EventArgs.Empty);
    }
}
