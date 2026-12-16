using System;
using System.Globalization;
using Tfii.Protocol;

namespace Tfii.PanelCore.ViewModel;

/// <summary>What the panel tells the user in place of results, as the macOS panel words it.</summary>
public abstract record PanelNotice
{
    private PanelNotice()
    {
    }

    public abstract string Text { get; }

    public sealed record DaemonUnreachable(string Explanation) : PanelNotice
    {
        public override string Text => $"tfiid cannot be reached: {Explanation}";
    }

    public sealed record DaemonCallFailed(string Explanation) : PanelNotice
    {
        public override string Text => $"tfiid did not complete the request: {Explanation}";
    }

    public sealed record QueryTooLong(int MaximumCharacters) : PanelNotice
    {
        public override string Text => string.Create(
            CultureInfo.InvariantCulture,
            $"The search is longer than {MaximumCharacters} characters, so it was not sent.");
    }

    public sealed record QueryRefused(string Message) : PanelNotice
    {
        public override string Text => $"The search was refused: {Message}";
    }

    public sealed record FocusFailed(FocusFailure Reason, string? Detail) : PanelNotice
    {
        public override string Text =>
            $"Could not focus it: {ReasonText.ForFocusFailure(Reason)}." + (string.IsNullOrEmpty(Detail) ? string.Empty : $" {Detail}");
    }

    public sealed record ThingGone : PanelNotice
    {
        public override string Text => "It is no longer open.";
    }

    public sealed record PanelNotFocused : PanelNotice
    {
        public override string Text => "The panel could not take keyboard focus, so typing goes to the window behind it.";
    }
}

/// <summary>The protocol's reasons in words.</summary>
public static class ReasonText
{
    private const string PermissionMissing = "a permission is missing";

    public static string ForFocusFailure(FocusFailure reason) => reason switch
    {
        FocusFailure.TimedOut => "the provider did not answer in time",
        FocusFailure.ApplicationNotActivated => "the application did not come forward",
        FocusFailure.ForegroundRefused => "the system refused to bring it forward",
        FocusFailure.ElevatedTarget => "it belongs to a program running with higher rights",
        FocusFailure.PermissionMissing => PermissionMissing,
        FocusFailure.ProviderUnavailable => "its provider is not running",
        FocusFailure.Other => "its provider could not focus it",
        _ => throw new ArgumentOutOfRangeException(nameof(reason)),
    };

    public static string ForNotFocusable(NotFocusableReason reason) => reason switch
    {
        NotFocusableReason.PermissionMissing => PermissionMissing,
        NotFocusableReason.ProviderDegraded => "its provider is degraded",
        NotFocusableReason.Unsupported => "its provider cannot focus it",
        NotFocusableReason.Other => "its provider says so",
        _ => throw new ArgumentOutOfRangeException(nameof(reason)),
    };
}
