using System;
using System.Globalization;
using Tfii.Protocol;

namespace Tfii.PanelCore.Daemon;

/// <summary>Why a call to the daemon gave no result, as the macOS panel's DaemonCallFailure says it.</summary>
public abstract record DaemonCallFailure
{
    private DaemonCallFailure()
    {
    }

    /// <summary>What the panel shows. Text from the daemon has been made displayable by the caller.</summary>
    public abstract string Explanation { get; }

    /// <summary>The category the panel logs.</summary>
    public abstract string Category { get; }

    /// <summary>The daemon could not be reached.</summary>
    public sealed record Unreachable(string Reason) : DaemonCallFailure
    {
        public override string Explanation => Reason;

        public override string Category => "unreachable";
    }

    /// <summary>
    /// The pipe is held by a process that is not the user's own, or whose user
    /// could not be read. Never retried as if the daemon were missing.
    /// </summary>
    public sealed record ServerUserMismatch(bool AnotherUser) : DaemonCallFailure
    {
        public override string Explanation => AnotherUser
            ? "the pipe is held by another user's process, which may be keeping tfii out"
            : "the user holding the pipe could not be read; it may be another user's";

        public override string Category => "server_user_mismatch";
    }

    /// <summary>The daemon refused the request.</summary>
    public sealed record Refused(RefusalReason? Reason, long Code, string Message) : DaemonCallFailure
    {
        public override string Explanation => $"tfiid refused the request: {Message}";

        public override string Category => "refused";
    }

    public sealed record TimedOut : DaemonCallFailure
    {
        public override string Explanation => "the daemon did not answer in time";

        public override string Category => "timed_out";
    }

    public sealed record ConnectionEnded : DaemonCallFailure
    {
        public override string Explanation => "the connection to the daemon ended";

        public override string Category => "connection_ended";
    }

    public sealed record UnexpectedResult : DaemonCallFailure
    {
        public override string Explanation => "the daemon answered a different request";

        public override string Category => "unexpected_result";
    }

    public sealed record WrongGrant : DaemonCallFailure
    {
        public override string Explanation => "the daemon granted the provider role instead of the consumer role";

        public override string Category => "wrong_grant";
    }

    public sealed record RequestUnencodable : DaemonCallFailure
    {
        public override string Explanation => "the request was too large to send";

        public override string Category => "request_unencodable";
    }

    internal static Unreachable OpenFailed(PipeOpenStatus status, int systemErrorCode) => new(status switch
    {
        PipeOpenStatus.Missing => "tfiid is not running",
        PipeOpenStatus.Busy => "tfiid stayed busy with other clients",
        _ => string.Create(CultureInfo.InvariantCulture, $"its pipe could not be opened (Windows error {systemErrorCode})"),
    });
}

/// <summary>A call's value, or why there is none.</summary>
public sealed record DaemonAnswer<TValue>
{
    private DaemonAnswer(TValue? value, DaemonCallFailure? failure)
    {
        Value = value;
        Failure = failure;
    }

    public TValue? Value { get; }

    public DaemonCallFailure? Failure { get; }

    public bool Succeeded => Failure is null;

    public static DaemonAnswer<TValue> Success(TValue value) => new(value, null);

    public static DaemonAnswer<TValue> Failed(DaemonCallFailure failure)
    {
        ArgumentNullException.ThrowIfNull(failure);
        return new(default, failure);
    }
}
