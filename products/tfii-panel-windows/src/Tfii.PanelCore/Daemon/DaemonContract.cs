// The values the panel shares with the daemon and with tfii-client, held once
// in C#. Their owner is shared/rust/tfii-client; the panel speaks the
// protocol itself (section 3, WD17), so this is a deliberate copy across
// languages, as the macOS panel's DaemonContract.swift is, and
// DaemonContractTests reads the Rust sources and fails when the two differ
// (datum 0.7).

using System;

namespace Tfii.PanelCore.Daemon;

public static class DaemonContract
{
    /// <summary>The pipe namespace: <c>\\.\pipe\</c>.</summary>
    public const string PipeNamespace = @"\\.\pipe\";

    /// <summary>The start of the daemon's pipe name, before the user's SID and the session id.</summary>
    public const string PipeNamePrefix = "tfii-";

    /// <summary>The client name the panel says hello with.</summary>
    public const string ClientName = "tfii-panel";

    /// <summary>The most results one search asks for, as the macOS panel asks.</summary>
    public const int SearchResultLimit = 50;

    /// <summary>How long the daemon waits for a provider's focus result.</summary>
    public static readonly TimeSpan FocusTimeout = TimeSpan.FromSeconds(2);

    /// <summary>How long a call waits for its answer: three times the focus timeout.</summary>
    public static readonly TimeSpan CallTimeout = FocusTimeout * 3;

    /// <summary>How long the client waits to write one line, the daemon's own write timeout.</summary>
    public static readonly TimeSpan WriteTimeout = TimeSpan.FromSeconds(5);

    /// <summary>The first pause while every pipe instance is busy.</summary>
    public static readonly TimeSpan BusyPipeFirstPause = TimeSpan.FromMilliseconds(5);

    /// <summary>The longest pause while every pipe instance is busy; pauses double up to it.</summary>
    public static readonly TimeSpan BusyPipeLongestPause = TimeSpan.FromMilliseconds(50);

    /// <summary>How long a consumer waits out a busy pipe in all.</summary>
    public static readonly TimeSpan BusyPipeGiveUpAfter = TimeSpan.FromMilliseconds(500);

    /// <summary>The daemon's pipe name for this user in this session.</summary>
    public static string PipeName(string userSecurityIdentifier, uint sessionId)
    {
        return $"{PipeNamespace}{PipeNamePrefix}{userSecurityIdentifier}-{sessionId.ToString(System.Globalization.CultureInfo.InvariantCulture)}";
    }
}
