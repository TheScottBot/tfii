using System;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;
using System.Text;
using System.Text.Json;
using System.Threading;
using System.Threading.Tasks;
using Microsoft.VisualStudio.TestTools.UnitTesting;
using Tfii.PanelCore.Daemon;
using Tfii.Protocol;

[assembly: Parallelize(Workers = 0, Scope = ExecutionScope.MethodLevel)]

namespace Tfii.PanelCore.Tests;

/// <summary>What stands behind a wait in a test, only to end one that would otherwise never end.</summary>
internal static class Backstop
{
    public static readonly TimeSpan Time = TimeSpan.FromSeconds(30);
}

/// <summary>
/// A clock moved by hand, recording each delay asked for. A delay ends when
/// the clock is moved to its end, or, when <paramref name="jumps"/>, at
/// once, the clock then jumping to its end.
/// </summary>
internal sealed class ManualClock(bool jumps = false) : IPanelClock
{
    private readonly Lock guard = new();
    private readonly List<(TimeSpan End, TaskCompletionSource Ended)> waiting = [];
    private readonly List<TimeSpan> delays = [];
    private readonly SemaphoreSlim asked = new(0);
    private TimeSpan elapsed;

    public IReadOnlyList<TimeSpan> Delays
    {
        get
        {
            lock (guard)
            {
                return [.. delays];
            }
        }
    }

    public TimeSpan Elapsed
    {
        get
        {
            lock (guard)
            {
                return elapsed;
            }
        }
    }

    public Task Delay(TimeSpan duration, CancellationToken cancellation)
    {
        TaskCompletionSource ended = new(TaskCreationOptions.RunContinuationsAsynchronously);
        lock (guard)
        {
            delays.Add(duration);
            if (jumps)
            {
                elapsed += duration;
                ended.SetResult();
            }
            else
            {
                waiting.Add((elapsed + duration, ended));
            }
        }

        cancellation.Register(() => ended.TrySetCanceled(cancellation));
        asked.Release();
        return ended.Task;
    }

    /// <summary>Waits until <paramref name="duration"/> is the last delay of <paramref name="count"/> asked for.</summary>
    public async Task IsAskedFor(TimeSpan duration, int count)
    {
        while (Delays.Count < count)
        {
            Assert.IsTrue(await asked.WaitAsync(Backstop.Time), $"delay {count} was never asked for");
        }

        Assert.AreEqual(duration, Delays[^1]);
    }

    /// <summary>Moves the clock on; false when that ended no delay still waited for.</summary>
    public bool Advance(TimeSpan by)
    {
        List<TaskCompletionSource> due;
        lock (guard)
        {
            elapsed += by;
            due = waiting.Where(delay => delay.End <= elapsed).Select(delay => delay.Ended).ToList();
            waiting.RemoveAll(delay => delay.End <= elapsed);
        }

        return due.Count(ended => ended.TrySetResult()) > 0;
    }
}

/// <summary>
/// The daemon's end of a pipe, scripted: each line the panel writes is
/// handed to the responder, whose lines are what the panel reads next. With
/// nothing to read and the pipe still open, a read never ends, as a daemon
/// that does not answer.
/// </summary>
internal sealed class ScriptedDaemonPipe(Func<JsonElement, IEnumerable<string>> responder, string? serverUser = ScriptedDaemonPipe.User, string? owner = ScriptedDaemonPipe.User)
    : IDaemonPipe
{
    internal const string User = "S-1-5-21-1-2-3-1001";

    private readonly Queue<byte> incoming = new();

    public List<string> WrittenLines { get; } = [];

    public bool IsDisposed { get; private set; }

    public bool ClosedByDaemon { get; set; }

    /// <summary>Set for a daemon that stops reading, so that a write never ends.</summary>
    public bool NeverReads { get; set; }

    public string? ServerUserSecurityIdentifier() => serverUser;

    public string? OwnerSecurityIdentifier() => owner;

    public List<string> WrittenMethods => WrittenLines
        .Select(line => JsonDocument.Parse(line).RootElement.GetProperty("method").GetString()!)
        .ToList();

    public Task WriteAsync(ReadOnlyMemory<byte> bytes, CancellationToken cancellation)
    {
        if (NeverReads)
        {
            return Never<int>(cancellation);
        }

        string line = Encoding.UTF8.GetString(bytes.Span).TrimEnd('\n');
        WrittenLines.Add(line);
        using JsonDocument request = JsonDocument.Parse(line);
        foreach (string reply in responder(request.RootElement))
        {
            foreach (byte replyByte in Encoding.UTF8.GetBytes(reply + "\n"))
            {
                incoming.Enqueue(replyByte);
            }
        }

        return Task.CompletedTask;
    }

    public Task<int> ReadAsync(Memory<byte> destination, CancellationToken cancellation)
    {
        if (incoming.Count == 0)
        {
            return ClosedByDaemon ? Task.FromResult(0) : Never<int>(cancellation);
        }

        int count = Math.Min(destination.Length, incoming.Count);
        Span<byte> span = destination.Span;
        for (int index = 0; index < count; index++)
        {
            span[index] = incoming.Dequeue();
        }

        return Task.FromResult(count);
    }

    public void Dispose()
    {
        IsDisposed = true;
    }

    /// <summary>A task that ends only by being cancelled.</summary>
    private static Task<T> Never<T>(CancellationToken cancellation)
    {
        TaskCompletionSource<T> never = new();
        cancellation.Register(() => never.TrySetCanceled(cancellation));
        return never.Task;
    }
}

/// <summary>Lines a daemon writes, built by hand so they are independent of the generated writers.</summary>
internal static class DaemonLines
{
    public const string ProviderListing =
        """[{"provider_id":"win32-windows","display_name":"Windows","sessions":[{"instance_label":"main","status":{"state":"healthy"},"process_id":4242}]}]""";

    public static long IdOf(JsonElement request) => request.GetProperty("id").GetInt64();

    public static string Method(JsonElement request) => request.GetProperty("method").GetString()!;

    // Built from plain raw literals joined around the values, never an
    // interpolated raw literal, whose holes and the JSON's own runs of
    // braces would need counting against the number of dollar signs.
    public static string Welcome(long id, string grant = "consumer") =>
        """{"jsonrpc":"2.0","id":""" + Number(id)
        + ""","result":{"method":"hello","protocol":{"major":0,"minor":2},"session":""" + GrantJson(grant)
        + ""","operations":["things.search"],"filter_fields":[],"kinds":[{"kind":"window","continuity":"session","display_name":"Window"}]}}""";

    public static string SearchResults(long id, string title = "Inbox") =>
        """{"jsonrpc":"2.0","id":""" + Number(id)
        + ""","result":{"method":"things.search","results":[""" + SearchResult("t1", title)
        + "]}}";

    public static string SearchResult(string thingId, string title) =>
        """{"thing":{"id":""" + Text(thingId)
        + ""","provider":"win32-windows","details":{"title":""" + Text(title)
        + ""","kind":"window","application":{"bundle_identifier":"outlook.exe","display_name":"Outlook"},"focusable":{"state":"focusable"}}},"context":"Outlook"}""";

    public static string Providers(long id) =>
        """{"jsonrpc":"2.0","id":""" + Number(id)
        + ""","result":{"method":"providers.list","providers":""" + ProviderListing
        + "}}";

    public static string Focused(long id) =>
        """{"jsonrpc":"2.0","id":""" + Number(id)
        + ""","result":{"method":"things.focus","outcome":{"result":"focused"}}}""";

    public static string Refusal(long id, string reason, string message) =>
        """{"jsonrpc":"2.0","id":""" + Number(id)
        + ""","error":{"code":-32602,"message":""" + Text(message)
        + ""","data":{"reason":""" + Text(reason)
        + "}}}";

    public static string ChangeEvent() =>
        """{"jsonrpc":"2.0","method":"changes.event","params":{"sequence":1,"change":{"change":"removed","id":"t1"}}}""";

    /// <summary>A daemon that welcomes the panel and answers each request as a healthy daemon would.</summary>
    public static IEnumerable<string> Healthy(JsonElement request)
    {
        long id = IdOf(request);
        return Method(request) switch
        {
            "hello" => [Welcome(id)],
            "things.search" => [SearchResults(id)],
            "providers.list" => [Providers(id)],
            "things.focus" => [Focused(id)],
            _ => [],
        };
    }

    private static string Number(long value) => value.ToString(CultureInfo.InvariantCulture);

    /// <summary>A JSON string holding <paramref name="value"/>, escaped as JSON requires.</summary>
    private static string Text(string value) => "\"" + JsonEncodedText.Encode(value).ToString() + "\"";

    private static string GrantJson(string grant) => grant == "consumer"
        ? """{"role":"consumer"}"""
        : """{"role":"provider","epoch":1}""";
}

internal sealed class RecordingLending(LendingStatus status) : IForegroundLending
{
    public List<(ProviderId Provider, ProviderSummaryList Providers)> Calls { get; } = [];

    public Action? OnLend { get; set; }

    public LendingOutcome LendTo(ProviderId provider, ProviderSummaryList providers)
    {
        Calls.Add((provider, providers));
        OnLend?.Invoke();
        return new LendingOutcome(status, status is LendingStatus.Lent or LendingStatus.Refused ? 4242u : 0u);
    }
}

/// <summary>Marks every text it shows, so a test sees which texts went through the rule.</summary>
internal sealed class MarkingDisplayableText : IDisplayableText
{
    public string Displayable(string text) => $"[{text}]";
}

internal sealed class RecordingLog : IPanelLog
{
    public List<(string EventName, IReadOnlyDictionary<string, string> Fields)> Events { get; } = [];

    public void Record(string eventName, IReadOnlyDictionary<string, string> fields) => Events.Add((eventName, fields));
}
