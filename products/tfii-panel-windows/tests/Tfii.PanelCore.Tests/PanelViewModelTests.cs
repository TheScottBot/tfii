using System;
using System.Collections.Generic;
using System.Linq;
using System.Text.Json;
using System.Threading;
using System.Threading.Tasks;
using Microsoft.VisualStudio.TestTools.UnitTesting;
using Tfii.PanelCore.Daemon;
using Tfii.PanelCore.ViewModel;
using Tfii.Protocol;

namespace Tfii.PanelCore.Tests;

[TestClass]
public sealed class PanelViewModelTests
{
    [TestMethod]
    public async Task SummoningShowsThePanelEmptyAndSearches()
    {
        ScriptedClient client = new();
        PanelViewModel model = Model(client);
        await model.SummonAsync(SummonOrigin.Trigger, CancellationToken.None);
        Assert.IsTrue(model.IsShown);
        Assert.AreEqual(1, model.FocusRequests);
        Assert.AreEqual(string.Empty, client.Queries.Single());
        Assert.AreEqual(2, model.Rows.Count);
        Assert.AreEqual(0, model.SelectedIndex);
        Assert.AreEqual("2 results", model.Announcement);
    }

    [TestMethod]
    public async Task EveryProviderTextIsShownThroughTheSharedRule()
    {
        PanelViewModel model = Model(new ScriptedClient());
        await model.SummonAsync(SummonOrigin.Trigger, CancellationToken.None);
        PanelResultRow row = model.Rows[0];
        Assert.AreEqual("[Inbox]", row.Title);
        Assert.AreEqual("[Outlook context]", row.Context);
        Assert.AreEqual("[Window]", row.KindLabel);
        Assert.AreEqual("[Outlook]", row.ApplicationName);
        // The daemon's line names the application and kind, so they are not put in front of it again.
        Assert.AreEqual("[Outlook context]", row.Detail);
        Assert.AreEqual("[Inbox], [Outlook context]", row.AccessibilityLabel);
    }

    [TestMethod]
    [DataRow(
        " · ← Icons: The Front Buttons · → Your Repositories",
        "\u200E← Icons: The Front Buttons · \u200E→ Your Repositories",
        ", left: Icons: The Front Buttons, right: Your Repositories")]
    [DataRow(" · ← Drafts", "\u200E← Drafts", ", left: Drafts")]
    [DataRow(" · → Sent", "\u200E→ Sent", ", right: Sent")]
    [DataRow("", null, "")]
    public void ATabsNeighboursHaveALineOfTheirOwn(string neighbours, string? shown, string spoken)
    {
        PanelResultRow row = Tab("TheScottBot/the-front-buttons", $"Firefox · Browser tab 24 of 52{neighbours}", null);
        Assert.AreEqual("Firefox · Browser tab 24 of 52", row.Detail);
        Assert.AreEqual(shown, row.NeighbourLine);
        Assert.AreEqual(
            $"TheScottBot/the-front-buttons, Firefox, Browser tab 24 of 52{spoken}",
            row.AccessibilityLabel);
    }

    [TestMethod]
    public async Task OnlyAThingWithAPositionHasALineForItsNeighbours()
    {
        PanelViewModel model = Model(new ScriptedClient { FirstResultHasPosition = true });
        await model.SummonAsync(SummonOrigin.Trigger, CancellationToken.None);
        Assert.IsTrue(model.Rows[0].HasPosition);
        Assert.IsFalse(model.Rows[1].HasPosition);
    }

    [TestMethod]
    public void TheReasonATabCannotBeFocusedStaysOnTheDetailLine()
    {
        PanelResultRow row = Tab(
            "Inbox",
            "Firefox · Browser tab 2 of 3 · ← Drafts · → Sent",
            "cannot be focused: a permission is missing");
        Assert.AreEqual(
            "Firefox · Browser tab 2 of 3 · cannot be focused: a permission is missing", row.Detail);
        Assert.AreEqual("\u200E← Drafts · \u200E→ Sent", row.NeighbourLine);
        Assert.AreEqual(
            "Inbox, Firefox, Browser tab 2 of 3, left: Drafts, right: Sent, cannot be focused: a permission is missing",
            row.AccessibilityLabel);
    }

    /// <summary>
    /// Two right to left titles, and one beside a Latin title that begins
    /// with a combining mark: each arrow, and nothing else, is marked in the
    /// shown line and read as a word in the spoken label.
    /// </summary>
    [TestMethod]
    [DataRow("\u05D0\u05D1 · \u05D2", "\u05E9\u05EA")]
    [DataRow("\u05D0\u05D1", "\u0301x")]
    public void EachArrowIsMarkedInTheShownLineAndReadAsAWord(string left, string right)
    {
        PanelResultRow row = Tab("Inbox", $"Firefox · Browser tab 2 of 3 · ← {left} · → {right}", null);
        Assert.AreEqual("Firefox · Browser tab 2 of 3", row.Detail);
        Assert.AreEqual($"\u200E← {left} · \u200E→ {right}", row.NeighbourLine);
        string spokenLeft = left.Replace(" · ", ", ", StringComparison.Ordinal);
        Assert.AreEqual(
            $"Inbox, Firefox, Browser tab 2 of 3, left: {spokenLeft}, right: {right}",
            row.AccessibilityLabel);
    }

    /// <summary>
    /// A parent's title may hold an arrow of its own. Its Thing has no place
    /// among its siblings, so its line names no neighbours and is not split.
    /// </summary>
    [TestMethod]
    public void AnArrowInAParentsTitleSplitsNoLine()
    {
        const string context = "GoLand · Plan · ← Back · → Next · Editor tab";
        PanelResultRow row = new(
            new ThingId("t1"), new ProviderId("jetbrains"), "main.go", context, "Editor tab", "GoLand",
            "goland64.exe", null, null, false);
        Assert.AreEqual(context, row.Detail);
        Assert.IsNull(row.NeighbourLine);
        Assert.AreEqual("main.go, GoLand, Plan, ← Back, → Next, Editor tab", row.AccessibilityLabel);
    }

    [TestMethod]
    public void AnEmptyContextLineStillNamesTheApplicationAndKind()
    {
        PanelResultRow row = new(
            new ThingId("t1"), new ProviderId("p"), "Bare", string.Empty, "Window", "Outlook",
            "outlook.exe", null, null, false);
        Assert.AreEqual("Outlook · Window", row.Detail);
        Assert.IsNull(row.NeighbourLine);
        Assert.AreEqual("Bare, Outlook, Window", row.AccessibilityLabel);
    }

    [TestMethod]
    public async Task TheSelectionMovesWithinTheRowsAndIsKeptAcrossSearches()
    {
        ScriptedClient client = new();
        PanelViewModel model = Model(client);
        await model.SummonAsync(SummonOrigin.Trigger, CancellationToken.None);
        model.MoveSelection(SelectionMove.Up);
        Assert.AreEqual(0, model.SelectedIndex);
        model.MoveSelection(SelectionMove.Down);
        model.MoveSelection(SelectionMove.Down);
        Assert.AreEqual(1, model.SelectedIndex);
        client.ReversedResults = true;
        await model.QueryChangedAsync("o", CancellationToken.None);
        Assert.AreEqual(0, model.SelectedIndex);
        Assert.AreEqual("t2", model.Rows[0].ThingId.Value);
    }

    [TestMethod]
    public async Task ConfirmingFocusesTheSelectedThingThroughItsProviderAndDismisses()
    {
        ScriptedClient client = new();
        PanelViewModel model = Model(client);
        await model.SummonAsync(SummonOrigin.Trigger, CancellationToken.None);
        model.Select(1);
        await model.ConfirmAsync(CancellationToken.None);
        Assert.AreEqual(("t2", "win32-windows"), client.Focuses.Single());
        Assert.IsFalse(model.IsShown);
    }

    [TestMethod]
    public async Task AFailedFocusKeepsThePanelWithItsReasonAndDetail()
    {
        ScriptedClient client = new() { Outcome = new FocusOutcome.Failed(FocusFailure.ForegroundRefused, new Detail("not in front")) };
        PanelViewModel model = Model(client);
        await model.SummonAsync(SummonOrigin.Trigger, CancellationToken.None);
        await model.ConfirmAsync(CancellationToken.None);
        Assert.IsTrue(model.IsShown);
        Assert.AreEqual("Could not focus it: the system refused to bring it forward. [not in front]", model.Notice!.Text);
    }

    [TestMethod]
    public async Task AnUnreachableDaemonIsShownInPlaceOfResults()
    {
        ScriptedClient client = new() { SearchFailure = new DaemonCallFailure.Unreachable("tfiid is not running") };
        PanelViewModel model = Model(client);
        await model.SummonAsync(SummonOrigin.Trigger, CancellationToken.None);
        Assert.AreEqual(0, model.Rows.Count);
        Assert.AreEqual("tfiid cannot be reached: tfiid is not running", model.Notice!.Text);
    }

    [TestMethod]
    public async Task ARefusedQueryShowsTheDaemonsMessageThroughTheRule()
    {
        ScriptedClient client = new() { SearchFailure = new DaemonCallFailure.Refused(RefusalReason.InvalidQuery, -32602, "unbalanced") };
        PanelViewModel model = Model(client);
        await model.SummonAsync(SummonOrigin.Trigger, CancellationToken.None);
        Assert.AreEqual("The search was refused: [unbalanced]", model.Notice!.Text);
    }

    [TestMethod]
    public async Task AQueryOverTheBoundIsNotSent()
    {
        ScriptedClient client = new();
        PanelViewModel model = Model(client);
        await model.SummonAsync(SummonOrigin.Trigger, CancellationToken.None);
        await model.QueryChangedAsync(new string('q', Query.MaximumLength + 1), CancellationToken.None);
        Assert.AreEqual(1, client.Queries.Count);
        Assert.IsInstanceOfType(model.Notice, typeof(PanelNotice.QueryTooLong));
    }

    [TestMethod]
    public async Task TheTriggerDismissesAShownPanelAndOtherOriginsFocusIt()
    {
        PanelViewModel model = Model(new ScriptedClient());
        await model.SummonAsync(SummonOrigin.Trigger, CancellationToken.None);
        await model.SummonAsync(SummonOrigin.TrayMenu, CancellationToken.None);
        Assert.IsTrue(model.IsShown);
        Assert.AreEqual(2, model.FocusRequests);
        await model.SummonAsync(SummonOrigin.Trigger, CancellationToken.None);
        Assert.IsFalse(model.IsShown);
    }

    [TestMethod]
    public async Task LosingFocusWhileAFocusIsInFlightDoesNotDismiss()
    {
        ScriptedClient client = new();
        PanelViewModel model = Model(client);
        await model.SummonAsync(SummonOrigin.Trigger, CancellationToken.None);
        client.DuringFocus = () => model.Dismiss(DismissReason.LostFocus);
        client.Outcome = new FocusOutcome.NotFound();
        await model.ConfirmAsync(CancellationToken.None);
        Assert.IsTrue(model.IsShown);
        Assert.IsInstanceOfType(model.Notice, typeof(PanelNotice.ThingGone));
    }

    /// <summary>A shown panel whose query was just typed, its results held.</summary>
    private static async Task<(ScriptedClient Client, PanelViewModel Model, Task Typing)> WaitingForResultsAsync(string query)
    {
        ScriptedClient client = new();
        PanelViewModel model = Model(client);
        await model.SummonAsync(SummonOrigin.Trigger, CancellationToken.None);
        client.SearchGate = new TaskCompletionSource();
        return (client, model, model.QueryChangedAsync(query, CancellationToken.None));
    }

    /// <summary>A shown panel with a focus asked for, which the client may hold.</summary>
    private static async Task<(PanelViewModel Model, Task Confirming)> FocusingAsync(ScriptedClient client)
    {
        PanelViewModel model = Model(client);
        await model.SummonAsync(SummonOrigin.Trigger, CancellationToken.None);
        return (model, model.ConfirmAsync(CancellationToken.None));
    }

    [TestMethod]
    public async Task ReturnWaitsForTheResultsOfTheQueryAsTyped()
    {
        (ScriptedClient client, PanelViewModel model, Task typing) = await WaitingForResultsAsync("cal");
        await model.ConfirmAsync(CancellationToken.None);
        Assert.AreEqual(0, client.Focuses.Count);
        client.SearchGate!.SetResult();
        await typing;
        Assert.AreEqual(1, client.Focuses.Count);
        Assert.IsFalse(model.IsShown);
    }

    [TestMethod]
    public async Task TypingOnWithdrawsAReturnThatWaited()
    {
        (ScriptedClient client, PanelViewModel model, Task typing) = await WaitingForResultsAsync("c");
        await model.ConfirmAsync(CancellationToken.None);
        Task typingOn = model.QueryChangedAsync("ca", CancellationToken.None);
        client.SearchGate!.SetResult();
        await Task.WhenAll(typing, typingOn);
        Assert.AreEqual(0, client.Focuses.Count);
        Assert.IsTrue(model.IsShown);
    }

    [TestMethod]
    public async Task ARowThePersonChoseIsFocusedWithoutWaiting()
    {
        (ScriptedClient client, PanelViewModel model, Task typing) = await WaitingForResultsAsync("c");
        model.MoveSelection(SelectionMove.Down);
        await model.ConfirmAsync(CancellationToken.None);
        Assert.AreEqual("t2", client.Focuses.Single().Thing);
        client.SearchGate!.SetResult();
        await typing;
    }

    [TestMethod]
    public async Task WhatIsTypedDuringAFailedFocusIsSearchedAndKeepsTheFailure()
    {
        ScriptedClient client = new() { Outcome = new FocusOutcome.NotFound(), FocusGate = new TaskCompletionSource() };
        (PanelViewModel model, Task confirming) = await FocusingAsync(client);
        client.ReversedResults = true;
        client.SearchGate = new TaskCompletionSource();
        Task typing = model.QueryChangedAsync("c", CancellationToken.None);
        client.FocusGate!.SetResult();
        await confirming;
        client.SearchGate.SetResult();
        await typing;
        Assert.AreEqual("t2", model.Rows[0].ThingId.Value);
        Assert.IsInstanceOfType(model.Notice, typeof(PanelNotice.ThingGone));
        await model.QueryChangedAsync("ca", CancellationToken.None);
        Assert.IsNull(model.Notice);
    }

    [TestMethod]
    public async Task AnEarlierSummonsFocusNeverDismissesANewOne()
    {
        ScriptedClient client = new() { FocusGate = new TaskCompletionSource() };
        (PanelViewModel model, Task confirming) = await FocusingAsync(client);
        model.Dismiss(DismissReason.Escape);
        await model.SummonAsync(SummonOrigin.Trigger, CancellationToken.None);
        await model.QueryChangedAsync("new", CancellationToken.None);
        client.FocusGate!.SetResult();
        await confirming;
        Assert.IsTrue(model.IsShown);
        Assert.AreEqual("new", model.QueryText);
    }

    [TestMethod]
    [DataRow(false)]
    [DataRow(true)]
    public async Task AFailureAfterEscapeShowsThePanelAgainUnlessALaterSummonWasDismissedToo(bool summonedAgain)
    {
        ScriptedClient client = new() { Outcome = new FocusOutcome.NotFound(), FocusGate = new TaskCompletionSource() };
        (PanelViewModel model, Task confirming) = await FocusingAsync(client);
        model.Dismiss(DismissReason.Escape);
        if (summonedAgain)
        {
            await model.SummonAsync(SummonOrigin.Trigger, CancellationToken.None);
            model.Dismiss(DismissReason.Escape);
        }

        client.FocusGate!.SetResult();
        await confirming;
        Assert.AreEqual(!summonedAgain, model.IsShown);
        Assert.AreEqual(summonedAgain ? 0 : 2, model.Rows.Count);
        Assert.AreEqual(!summonedAgain, model.Notice is PanelNotice.ThingGone);
    }

    [TestMethod]
    public async Task ALostFocusWhileAReturnWaitsActsOnNothing()
    {
        (ScriptedClient client, PanelViewModel model, Task typing) = await WaitingForResultsAsync("c");
        await model.ConfirmAsync(CancellationToken.None);
        model.Dismiss(DismissReason.LostFocus);
        client.SearchGate!.SetResult();
        await typing;
        Assert.IsFalse(model.IsShown);
        await model.SummonAsync(SummonOrigin.Trigger, CancellationToken.None);
        Assert.AreEqual(0, client.Focuses.Count);
    }

    [TestMethod]
    public async Task AFailedSearchDropsTheReturn()
    {
        (ScriptedClient client, PanelViewModel model, Task typing) = await WaitingForResultsAsync("c");
        await model.ConfirmAsync(CancellationToken.None);
        client.SearchFailure = new DaemonCallFailure.TimedOut();
        client.SearchGate!.SetResult();
        await typing;
        client.SearchFailure = null;
        await model.QueryChangedAsync("ca", CancellationToken.None);
        Assert.AreEqual(0, client.Focuses.Count);
        Assert.AreEqual(2, model.Rows.Count);
    }

    [TestMethod]
    public async Task AFailingSearchBegunBeforeTheFocusFailureLeavesItShown()
    {
        ScriptedClient client = new() { Outcome = new FocusOutcome.NotFound(), FocusGate = new TaskCompletionSource() };
        (PanelViewModel model, Task confirming) = await FocusingAsync(client);
        client.SearchGate = new TaskCompletionSource();
        Task typing = model.QueryChangedAsync("c", CancellationToken.None);
        client.FocusGate!.SetResult();
        await confirming;
        Assert.IsInstanceOfType(model.Notice, typeof(PanelNotice.ThingGone));
        client.SearchFailure = new DaemonCallFailure.TimedOut();
        client.SearchGate.SetResult();
        await typing;
        Assert.IsInstanceOfType(model.Notice, typeof(PanelNotice.ThingGone));
    }

    [TestMethod]
    public async Task AFailureAfterEscapeKeepsItsReasonWhenItsSearchFails()
    {
        ScriptedClient client = new() { Outcome = new FocusOutcome.NotFound(), FocusGate = new TaskCompletionSource() };
        (PanelViewModel model, Task confirming) = await FocusingAsync(client);
        model.Dismiss(DismissReason.Escape);
        client.SearchFailure = new DaemonCallFailure.TimedOut();
        client.FocusGate!.SetResult();
        await confirming;
        Assert.IsTrue(model.IsShown);
        Assert.IsInstanceOfType(model.Notice, typeof(PanelNotice.ThingGone));
    }

    [TestMethod]
    public async Task TheLaterFocusSucceedsThenTheEarlierFails()
    {
        ScriptedClient client = new() { FocusGate = new TaskCompletionSource() };
        (PanelViewModel model, Task confirming) = await FocusingAsync(client);
        TaskCompletionSource first = client.FocusGate!;
        model.Dismiss(DismissReason.Trigger);
        await model.SummonAsync(SummonOrigin.Trigger, CancellationToken.None);
        client.FocusGate = null;
        await model.ConfirmAsync(CancellationToken.None);
        Assert.IsFalse(model.IsShown);
        client.Outcome = new FocusOutcome.NotFound();
        first.SetResult();
        await confirming;
        Assert.IsFalse(model.IsShown);
    }

    [TestMethod]
    public async Task AnEarlierFailureLeavesALaterFocusInFlightAndIsShown()
    {
        ScriptedClient client = new() { Outcome = new FocusOutcome.NotFound(), FocusGate = new TaskCompletionSource() };
        (PanelViewModel model, Task confirming) = await FocusingAsync(client);
        TaskCompletionSource first = client.FocusGate!;
        model.Dismiss(DismissReason.Escape);
        await model.SummonAsync(SummonOrigin.Trigger, CancellationToken.None);
        client.FocusGate = new TaskCompletionSource();
        Task second = model.ConfirmAsync(CancellationToken.None);
        first.SetResult();
        await confirming;
        Assert.IsInstanceOfType(model.Notice, typeof(PanelNotice.ThingGone));
        model.Dismiss(DismissReason.LostFocus);
        Assert.IsTrue(model.IsShown);
        client.Outcome = new FocusOutcome.Focused();
        client.FocusGate.SetResult();
        await second;
        Assert.IsFalse(model.IsShown);
    }

    [TestMethod]
    public async Task AFailureAfterEscapeWaitsBehindThePanelNotFocusedNotice()
    {
        ScriptedClient client = new() { Outcome = new FocusOutcome.NotFound(), FocusGate = new TaskCompletionSource() };
        (PanelViewModel model, Task confirming) = await FocusingAsync(client);
        model.Dismiss(DismissReason.Escape);
        bool told = false;
        model.Changed += (_, _) =>
        {
            if (model.IsShown && !told)
            {
                told = true;
                model.PanelDidNotTakeFocus();
            }
        };
        client.FocusGate!.SetResult();
        await confirming;
        Assert.IsInstanceOfType(model.Notice, typeof(PanelNotice.PanelNotFocused));
        model.PanelTookFocus();
        Assert.IsInstanceOfType(model.Notice, typeof(PanelNotice.ThingGone));
    }

    [TestMethod]
    public async Task ThePanelNotTakingFocusIsShownAboveAnyOtherNotice()
    {
        ScriptedClient client = new() { SearchFailure = new DaemonCallFailure.TimedOut() };
        PanelViewModel model = Model(client);
        await model.SummonAsync(SummonOrigin.Trigger, CancellationToken.None);
        model.PanelDidNotTakeFocus();
        Assert.IsInstanceOfType(model.Notice, typeof(PanelNotice.PanelNotFocused));
        model.PanelTookFocus();
        Assert.IsInstanceOfType(model.Notice, typeof(PanelNotice.DaemonCallFailed));
    }

    [TestMethod]
    public void TheResultCountIsWords()
    {
        Assert.AreEqual("No results", PanelViewModel.ResultCountText(0));
        Assert.AreEqual("1 result", PanelViewModel.ResultCountText(1));
        Assert.AreEqual("3 results", PanelViewModel.ResultCountText(3));
    }

    /// <summary>A browser tab's row, which has a place among its siblings.</summary>
    private static PanelResultRow Tab(string title, string context, string? unavailableReason) => new(
        new ThingId("t1"), new ProviderId("browser-bridge"), title, context, "Browser tab", "Firefox",
        "firefox.exe", null, unavailableReason, true);

    private static PanelViewModel Model(ScriptedClient client) => new(client, new MarkingDisplayableText(), new RecordingLog());

    private sealed class ScriptedClient : IPanelDaemonClient
    {
        public List<string> Queries { get; } = [];

        public List<(string Thing, string Provider)> Focuses { get; } = [];

        public bool ReversedResults { get; set; }

        public bool FirstResultHasPosition { get; set; }

        public DaemonCallFailure? SearchFailure { get; set; }

        public FocusOutcome Outcome { get; set; } = new FocusOutcome.Focused();

        public System.Action? DuringFocus { get; set; }

        /// <summary>Holds the answers of searches and focuses until completed.</summary>
        public TaskCompletionSource? SearchGate { get; set; }

        public TaskCompletionSource? FocusGate { get; set; }

        public async Task<DaemonAnswer<DaemonSearchAnswer>> SearchAsync(Query query, CancellationToken cancellation)
        {
            Queries.Add(query.Value);
            if (SearchGate is TaskCompletionSource gate)
            {
                await gate.Task;
            }

            if (SearchFailure is not null)
            {
                return DaemonAnswer<DaemonSearchAnswer>.Failed(SearchFailure);
            }

            SearchResult[] results = [Result("t1", "Inbox", FirstResultHasPosition), Result("t2", "Calendar", false)];
            KindDeclaration window = KindDeclaration.FromJson(JsonDocument.Parse("""{"kind":"window","continuity":"session","display_name":"Window"}""").RootElement);
            return DaemonAnswer<DaemonSearchAnswer>.Success(
                new DaemonSearchAnswer(ReversedResults ? Enumerable.Reverse(results).ToArray() : results, [window]));
        }

        public async Task<DaemonAnswer<FocusOutcome>> FocusAsync(ThingId thing, ProviderId provider, CancellationToken cancellation)
        {
            Focuses.Add((thing.Value, provider.Value));
            DuringFocus?.Invoke();
            if (FocusGate is TaskCompletionSource gate)
            {
                await gate.Task;
            }

            return DaemonAnswer<FocusOutcome>.Success(Outcome);
        }

        private static SearchResult Result(string thingId, string title, bool hasPosition)
        {
            string line = DaemonLines.SearchResult(thingId, title)
                .Replace("\"context\":\"Outlook\"", "\"context\":\"Outlook context\"", StringComparison.Ordinal);
            if (hasPosition)
            {
                line = line.Replace("\"kind\":\"window\"", "\"kind\":\"window\",\"position\":4", StringComparison.Ordinal);
            }

            return SearchResult.FromJson(JsonDocument.Parse(line).RootElement);
        }
    }
}
