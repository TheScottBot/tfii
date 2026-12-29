using System;
using System.Collections.Generic;
using System.Linq;
using System.Text;
using System.Text.Json;
using System.Text.RegularExpressions;
using System.Threading;
using System.Threading.Tasks;
using Microsoft.VisualStudio.TestTools.UnitTesting;
using Tfii.PanelCore.Daemon;
using Tfii.PanelTestSupport;
using Tfii.Protocol;

namespace Tfii.PanelCore.Tests;

[TestClass]
public sealed class ProtocolLineTests
{
    [TestMethod]
    public void ARequestIsOneLineOfJsonRpc()
    {
        byte[] line = ProtocolLine.Encode(new Request.ProvidersList(new RequestId(7), new EmptyParams()));
        Assert.AreEqual((byte)'\n', line[^1]);
        Assert.AreEqual(
            """{"jsonrpc":"2.0","method":"providers.list","id":7,"params":{}}""",
            Encoding.UTF8.GetString(line, 0, line.Length - 1));
    }

    [TestMethod]
    public void AResponseIsReadIntoTheGeneratedTypes()
    {
        IncomingMessage message = ProtocolLine.Decode(Encoding.UTF8.GetBytes(DaemonLines.Providers(3)));
        Response.Success success = (Response.Success)((IncomingMessage.ResponseLine)message).Response;
        ResultBody.ProvidersList providers = (ResultBody.ProvidersList)success.Result;
        Assert.AreEqual(4242L, providers.Providers.Elements[0].Sessions.Elements[0].ProcessId!.Value);
    }

    [TestMethod]
    public void ALineIsRefusedBeforeItIsParsedWhenTooLongOrNotUtf8()
    {
        byte[] oversized = new byte[ProtocolConstants.MaximumMessageBytes + 1];
        Assert.AreEqual(LineRefusal.Oversized, Assert.ThrowsExactly<LineRefusedException>(() => ProtocolLine.Decode(oversized)).Refusal);
        Assert.AreEqual(LineRefusal.Unparseable, Assert.ThrowsExactly<LineRefusedException>(() => ProtocolLine.Decode(new byte[] { 0x7B, 0xC3, 0x28, 0x7D })).Refusal);
        Assert.AreEqual(LineRefusal.Unparseable, Assert.ThrowsExactly<LineRefusedException>(() => ProtocolLine.Decode("{,}"u8)).Refusal);
    }

    [TestMethod]
    public void AnUnknownFieldOrRepeatedNameIsRefused()
    {
        string unknown = DaemonLines.Focused(1).Replace("\"outcome\"", "\"extra\":1,\"outcome\"", StringComparison.Ordinal);
        string repeated = DaemonLines.Focused(1).Replace("\"id\":1", "\"id\":1,\"id\":2", StringComparison.Ordinal);
        foreach (string line in new[] { unknown, repeated })
        {
            Assert.AreEqual(LineRefusal.Invalid, Assert.ThrowsExactly<LineRefusedException>(() => ProtocolLine.Decode(Encoding.UTF8.GetBytes(line))).Refusal, line);
        }
    }
}

[TestClass]
public sealed class DaemonConnectorTests
{
    private const string OwnUser = "S-1-5-21-1-2-3-1001";

    [TestMethod]
    public async Task ThePanelSaysHelloAsAConsumerAtProtocolZeroThree()
    {
        ScriptedDaemonPipe pipe = new(DaemonLines.Healthy);
        RecordingOpener opener = new(() => new PipeOpening(PipeOpenStatus.Opened, pipe, 0));
        DaemonAnswer<DaemonSession> answer = await Connector(opener).ConnectAsync(CancellationToken.None);
        Assert.IsTrue(answer.Succeeded, answer.Failure?.Explanation);
        Assert.AreEqual(@"\\.\pipe\tfii-S-1-5-21-1-2-3-1001-3", opener.Names.Single());
        JsonElement hello = JsonDocument.Parse(pipe.WrittenLines.Single()).RootElement;
        Assert.AreEqual("consumer", hello.GetProperty("params").GetProperty("role").GetString());
        Assert.AreEqual("tfii-panel", hello.GetProperty("params").GetProperty("client_name").GetString());
        Assert.AreEqual(0, hello.GetProperty("params").GetProperty("protocol").GetProperty("major").GetInt32());
        Assert.AreEqual(3, hello.GetProperty("params").GetProperty("protocol").GetProperty("minor").GetInt32());
        Assert.AreEqual("Window", answer.Value!.Welcome.Kinds.Single().DisplayName!.Value);
    }

    [TestMethod]
    public async Task APipeHeldByAnotherUserIsClosedBeforeAnythingIsWrittenAndNotRetried()
    {
        foreach ((string? serverUser, string? owner) in new[]
        {
            ("S-1-5-21-9-9-9-1002", OwnUser),
            (null, OwnUser),
            (OwnUser, "S-1-5-21-9-9-9-1002"),
            (OwnUser, "S-1-5-32-544"),
            (OwnUser, (string?)null),
        })
        {
            ScriptedDaemonPipe pipe = new(DaemonLines.Healthy, serverUser, owner);
            RecordingOpener opener = new(() => new PipeOpening(PipeOpenStatus.Opened, pipe, 0));
            DaemonAnswer<DaemonSession> answer = await Connector(opener).ConnectAsync(CancellationToken.None);
            DaemonCallFailure.ServerUserMismatch mismatch = (DaemonCallFailure.ServerUserMismatch)answer.Failure!;
            Assert.AreEqual(serverUser is not null && owner is not null, mismatch.AnotherUser);
            Assert.AreEqual(0, pipe.WrittenLines.Count);
            Assert.IsTrue(pipe.IsDisposed);
            Assert.AreEqual(1, opener.Names.Count);
        }
    }

    [TestMethod]
    public async Task ABusyPipeIsWaitedOutWithDoublingPausesForAtMostHalfASecond()
    {
        ManualClock clock = new(jumps: true);
        RecordingOpener opener = new(() => new PipeOpening(PipeOpenStatus.Busy, null, 231));
        DaemonAnswer<DaemonSession> answer = await new DaemonConnector(new FixedIdentity(OwnUser, 3), opener, clock)
            .ConnectAsync(CancellationToken.None);
        Assert.AreEqual("unreachable", answer.Failure!.Category);
        CollectionAssert.AreEqual(
            new[] { 5, 10, 20, 40, 50, 50, 50, 50, 50, 50, 50, 50, 25 },
            clock.Delays.Select(delay => (int)delay.TotalMilliseconds).ToArray());
        Assert.AreEqual(TimeSpan.FromMilliseconds(500), clock.Elapsed);
        Assert.AreEqual(clock.Delays.Count + 1, opener.Names.Count);
    }

    [TestMethod]
    public async Task ABusyPipeThatFreesIsConnected()
    {
        int attempts = 0;
        ScriptedDaemonPipe pipe = new(DaemonLines.Healthy);
        RecordingOpener opener = new(() => ++attempts < 3
            ? new PipeOpening(PipeOpenStatus.Busy, null, 231)
            : new PipeOpening(PipeOpenStatus.Opened, pipe, 0));
        DaemonAnswer<DaemonSession> answer = await Connector(opener).ConnectAsync(CancellationToken.None);
        Assert.IsTrue(answer.Succeeded);
        Assert.AreEqual(3, attempts);
    }

    [TestMethod]
    public async Task AMissingDaemonIsNotWaitedFor()
    {
        ManualClock clock = new();
        RecordingOpener opener = new(() => new PipeOpening(PipeOpenStatus.Missing, null, 2));
        DaemonAnswer<DaemonSession> answer = await new DaemonConnector(new FixedIdentity(OwnUser, 3), opener, clock)
            .ConnectAsync(CancellationToken.None);
        Assert.AreEqual("tfiid is not running", answer.Failure!.Explanation);
        Assert.AreEqual(0, clock.Delays.Count);
        Assert.AreEqual(1, opener.Names.Count);
    }

    [TestMethod]
    public async Task AnUnreadableOwnUserOpensNothing()
    {
        RecordingOpener opener = new(() => throw new AssertFailedException("opened"));
        DaemonAnswer<DaemonSession> answer = await new DaemonConnector(new FixedIdentity(null, 3), opener, new ManualClock())
            .ConnectAsync(CancellationToken.None);
        Assert.AreEqual("unreachable", answer.Failure!.Category);
    }

    [TestMethod]
    public async Task AProviderGrantIsRefused()
    {
        ScriptedDaemonPipe pipe = new(request => [DaemonLines.Welcome(DaemonLines.IdOf(request), grant: "provider")]);
        DaemonAnswer<DaemonSession> answer = await Connector(new RecordingOpener(() => new PipeOpening(PipeOpenStatus.Opened, pipe, 0)))
            .ConnectAsync(CancellationToken.None);
        Assert.IsInstanceOfType(answer.Failure, typeof(DaemonCallFailure.WrongGrant));
        Assert.IsTrue(pipe.IsDisposed);
    }

    private static DaemonConnector Connector(IPipeOpener opener) =>
        new(new FixedIdentity(OwnUser, 3), opener, new ManualClock(jumps: true));

    private sealed class FixedIdentity(string? user, uint? session) : IAccountIdentity
    {
        public string? OwnUserSecurityIdentifier() => user;

        public uint? SessionId() => session;
    }

    private sealed class RecordingOpener(Func<PipeOpening> open) : IPipeOpener
    {
        public List<string> Names { get; } = [];

        public PipeOpening Open(string pipeName)
        {
            Names.Add(pipeName);
            return open();
        }
    }
}

[TestClass]
public sealed class DaemonSessionTests
{
    [TestMethod]
    public async Task ASearchSetsAsideAChangeEventAndReadsItsOwnAnswer()
    {
        ScriptedDaemonPipe pipe = new(request => DaemonLines.Method(request) == "things.search"
            ? [DaemonLines.ChangeEvent(), DaemonLines.SearchResults(DaemonLines.IdOf(request))]
            : DaemonLines.Healthy(request));
        DaemonSession session = await Open(pipe);
        DaemonAnswer<IReadOnlyList<SearchResult>> answer = await session.SearchAsync(new Query("in"), new SearchLimit(50), CancellationToken.None);
        Assert.AreEqual("Inbox", answer.Value!.Single().Thing.Details.Title.Value);
        Assert.AreEqual(0, session.Counters.UnexpectedMessages);
    }

    [TestMethod]
    public async Task RequestIdsCountFromOne()
    {
        ScriptedDaemonPipe pipe = new(DaemonLines.Healthy);
        DaemonSession session = await Open(pipe);
        await session.ProvidersAsync(CancellationToken.None);
        CollectionAssert.AreEqual(
            new long[] { 1, 2 },
            pipe.WrittenLines.Select(line => JsonDocument.Parse(line).RootElement.GetProperty("id").GetInt64()).ToArray());
    }

    [TestMethod]
    public async Task ARefusalCarriesItsReasonAndMessage()
    {
        ScriptedDaemonPipe pipe = new(request => DaemonLines.Method(request) == "things.search"
            ? [DaemonLines.Refusal(DaemonLines.IdOf(request), "invalid_query", "bad query")]
            : DaemonLines.Healthy(request));
        DaemonSession session = await Open(pipe);
        DaemonAnswer<IReadOnlyList<SearchResult>> answer = await session.SearchAsync(new Query("("), new SearchLimit(50), CancellationToken.None);
        DaemonCallFailure.Refused refused = (DaemonCallFailure.Refused)answer.Failure!;
        Assert.AreEqual(RefusalReason.InvalidQuery, refused.Reason);
        Assert.AreEqual("bad query", refused.Message);
    }

    [TestMethod]
    public async Task ACallWithNoAnswerTimesOutAndEndsTheSession()
    {
        ScriptedDaemonPipe pipe = new(request => DaemonLines.Method(request) == "hello" ? DaemonLines.Healthy(request) : []);
        ManualClock clock = new();
        DaemonSession session = await Open(pipe, clock);
        await TimesOutAfter(DaemonContract.CallTimeout, delaysAskedFor: 4, session, clock);
        DaemonAnswer<ProviderSummaryList> after = await session.ProvidersAsync(CancellationToken.None);
        Assert.IsInstanceOfType(after.Failure, typeof(DaemonCallFailure.ConnectionEnded));
    }

    [TestMethod]
    public async Task ARequestTheDaemonNeverReadsTimesOutAndEndsTheSession()
    {
        ScriptedDaemonPipe pipe = new(DaemonLines.Healthy);
        ManualClock clock = new();
        DaemonSession session = await Open(pipe, clock);
        pipe.NeverReads = true;
        await TimesOutAfter(DaemonContract.WriteTimeout, delaysAskedFor: 3, session, clock);
    }

    [TestMethod]
    public async Task TheDaemonClosingEndsTheSession()
    {
        ScriptedDaemonPipe pipe = new(request => DaemonLines.Method(request) == "hello" ? DaemonLines.Healthy(request) : []);
        DaemonSession session = await Open(pipe);
        pipe.ClosedByDaemon = true;
        DaemonAnswer<ProviderSummaryList> answer = await session.ProvidersAsync(CancellationToken.None);
        Assert.IsInstanceOfType(answer.Failure, typeof(DaemonCallFailure.ConnectionEnded));
        Assert.IsTrue(session.HasEnded);
    }

    /// <summary>
    /// A call that nothing but the clock can end fails once the clock has
    /// reached the timeout, and nothing waits for a moment before it. Each
    /// call asks for two delays, one to write and one for the answer, and the
    /// hello was the first.
    /// </summary>
    private static async Task TimesOutAfter(TimeSpan timeout, int delaysAskedFor, DaemonSession session, ManualClock clock)
    {
        Task<DaemonAnswer<ProviderSummaryList>> call = session.ProvidersAsync(CancellationToken.None);
        await clock.IsAskedFor(timeout, delaysAskedFor);
        Assert.IsFalse(clock.Advance(timeout - TimeSpan.FromTicks(1)), "a timeout before its time");
        Assert.IsTrue(clock.Advance(TimeSpan.FromTicks(1)), "nothing waits for the timeout");
        DaemonAnswer<ProviderSummaryList> answer = await call.WaitAsync(Backstop.Time);
        Assert.IsInstanceOfType(answer.Failure, typeof(DaemonCallFailure.TimedOut));
        Assert.IsTrue(session.HasEnded);
    }

    private static async Task<DaemonSession> Open(ScriptedDaemonPipe pipe, ManualClock? clock = null)
    {
        DaemonAnswer<DaemonSession> answer = await DaemonSession.OpenAsync(pipe, new ClientName("tfii-panel"), clock ?? new ManualClock(), CancellationToken.None);
        return answer.Value!;
    }
}

[TestClass]
public sealed class LendingBeforeFocusTests
{
    [TestMethod]
    public async Task TheProvidersAreListedAndLentToBeforeFocusIsSent()
    {
        ScriptedDaemonPipe pipe = new(DaemonLines.Healthy);
        RecordingLending lending = new(LendingStatus.Lent);
        int writtenWhenLent = -1;
        lending.OnLend = () => writtenWhenLent = pipe.WrittenLines.Count;
        DaemonAnswer<FocusOutcome> answer = await Client(pipe, lending).FocusAsync(new ThingId("t1"), new ProviderId("win32-windows"), CancellationToken.None);
        Assert.IsInstanceOfType(answer.Value, typeof(FocusOutcome.Focused));
        CollectionAssert.AreEqual(new[] { "hello", "providers.list", "things.focus" }, pipe.WrittenMethods);
        Assert.AreEqual(2, writtenWhenLent);
        Assert.AreEqual("win32-windows", lending.Calls.Single().Provider.Value);
        Assert.AreEqual(4242L, lending.Calls.Single().Providers.Elements[0].Sessions.Elements[0].ProcessId!.Value);
    }

    [TestMethod]
    public async Task FocusIsSentWhateverLendingCameTo()
    {
        foreach (LendingStatus status in Enum.GetValues<LendingStatus>())
        {
            ScriptedDaemonPipe pipe = new(DaemonLines.Healthy);
            DaemonAnswer<FocusOutcome> answer = await Client(pipe, new RecordingLending(status))
                .FocusAsync(new ThingId("t1"), new ProviderId("win32-windows"), CancellationToken.None);
            Assert.IsTrue(answer.Succeeded, status.ToString());
            Assert.AreEqual("things.focus", pipe.WrittenMethods[^1], status.ToString());
        }
    }

    [TestMethod]
    public async Task FocusIsSentWhenTheProvidersCannotBeListed()
    {
        ScriptedDaemonPipe pipe = new(request => DaemonLines.Method(request) == "providers.list"
            ? [DaemonLines.Refusal(DaemonLines.IdOf(request), "internal_error", "no listing")]
            : DaemonLines.Healthy(request));
        RecordingLending lending = new(LendingStatus.Lent);
        RecordingLog log = new();
        DaemonAnswer<FocusOutcome> answer = await Client(pipe, lending, log).FocusAsync(new ThingId("t1"), new ProviderId("win32-windows"), CancellationToken.None);
        Assert.IsTrue(answer.Succeeded);
        Assert.AreEqual(0, lending.Calls.Count);
        Assert.AreEqual("providers_unavailable", log.Events.Single().Fields["outcome"]);
        Assert.AreEqual("things.focus", pipe.WrittenMethods[^1]);
    }

    private static PanelDaemonClient Client(ScriptedDaemonPipe pipe, RecordingLending lending, RecordingLog? log = null) =>
        new(
            cancellation => DaemonSession.OpenAsync(pipe, new ClientName("tfii-panel"), new ManualClock(), cancellation),
            lending,
            log ?? new RecordingLog());
}

/// <summary>
/// The values DaemonContract copies from shared/rust/tfii-client, checked
/// against the Rust sources, so neither changes alone (datum 0.7).
/// </summary>
[TestClass]
public sealed class DaemonContractTests
{
    [TestMethod]
    public void TheBusyPipeWaitIsTfiiClients()
    {
        string source = Repository.Text("shared/rust/tfii-client/src/daemon_wait.rs");
        Match wait = Regex.Match(
            source,
            @"pub const BUSY_PIPE_WAIT: DaemonWait = DaemonWait \{\s*first_pause: Duration::from_millis\((\d+)\),\s*longest_pause: Duration::from_millis\((\d+)\),\s*give_up_after: Duration::from_millis\((\d+)\),");
        Assert.IsTrue(wait.Success, "BUSY_PIPE_WAIT is no longer written as this test reads it");
        Assert.AreEqual(DaemonContract.BusyPipeFirstPause.TotalMilliseconds, double.Parse(wait.Groups[1].Value, System.Globalization.CultureInfo.InvariantCulture));
        Assert.AreEqual(DaemonContract.BusyPipeLongestPause.TotalMilliseconds, double.Parse(wait.Groups[2].Value, System.Globalization.CultureInfo.InvariantCulture));
        Assert.AreEqual(DaemonContract.BusyPipeGiveUpAfter.TotalMilliseconds, double.Parse(wait.Groups[3].Value, System.Globalization.CultureInfo.InvariantCulture));
    }

    [TestMethod]
    public void TheTimeoutsAreTfiiClients()
    {
        string values = Repository.Text("shared/rust/tfii-client/src/contract_values.rs");
        StringAssert.Contains(values, $"pub const FOCUS_TIMEOUT: Duration = Duration::from_secs({DaemonContract.FocusTimeout.TotalSeconds});");
        StringAssert.Contains(values, $"pub const WRITE_TIMEOUT: Duration = Duration::from_secs({DaemonContract.WriteTimeout.TotalSeconds});");
        StringAssert.Contains(
            Repository.Text("shared/rust/tfii-client/src/connection.rs"),
            "pub const CALL_TIMEOUT: Duration = Duration::from_secs(FOCUS_TIMEOUT.as_secs() * 3);");
        Assert.AreEqual(DaemonContract.FocusTimeout * 3, DaemonContract.CallTimeout);
    }

    [TestMethod]
    public void ThePipeNameIsTfiiClients()
    {
        string source = Repository.Text("shared/rust/tfii-client/src/named_pipe.rs");
        StringAssert.Contains(source, "pub const PIPE_NAMESPACE: &str = r\"" + DaemonContract.PipeNamespace + "\";");
        StringAssert.Contains(source, "pub const PIPE_NAME_PREFIX: &str = \"" + DaemonContract.PipeNamePrefix + "\";");
    }

    [TestMethod]
    public void TheSearchLimitIsTheMacOsPanels()
    {
        StringAssert.Contains(
            Repository.Text("products/tfii-panel/Sources/TfiiPanelModel/ReconnectingDaemonClient.swift"),
            $"public static let searchResultLimit = {DaemonContract.SearchResultLimit}");
    }
}
