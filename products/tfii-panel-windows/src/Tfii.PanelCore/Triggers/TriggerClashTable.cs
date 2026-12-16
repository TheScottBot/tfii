// The Windows clash table (section 13, WF5): the bindings Windows or a
// common application is known to hold that a summon trigger may also be.
// The macOS panel's TriggerClashTable.swift holds the macOS table and says it
// has none for Windows; this is that table. A trigger in it is accepted, with
// a warning naming the clash, because the user may have turned that binding
// off. Every entry comes from section 13 and experiment 12; its rerun may
// change the table (section 17).

using System;
using System.Collections.Generic;
using System.Linq;

namespace Tfii.PanelCore.Triggers;

/// <summary>What a clash entry matches.</summary>
public abstract record TriggerClashPattern
{
    private TriggerClashPattern()
    {
    }

    /// <summary>A double tap of either side of a modifier.</summary>
    public sealed record DoubleTapOfEitherSide(ModifierFamily Family) : TriggerClashPattern;

    /// <summary>Exactly this chord.</summary>
    public sealed record ChordPattern(KeyChord Chord) : TriggerClashPattern;
}

/// <summary>One known binding a summon trigger may clash with.</summary>
/// <param name="Pattern">The triggers it matches.</param>
/// <param name="BoundBy">What holds the binding.</param>
/// <param name="HowBound">How it is bound, and whether it can be turned off.</param>
/// <param name="Consequence">What happens when the panel's trigger is that binding too.</param>
/// <param name="Source">Where the entry comes from.</param>
public sealed record TriggerClash(
    TriggerClashPattern Pattern,
    string BoundBy,
    string HowBound,
    string Consequence,
    string Source)
{
    public bool Matches(SummonTrigger trigger)
    {
        return (Pattern, trigger) switch
        {
            (TriggerClashPattern.DoubleTapOfEitherSide eitherSide, SummonTrigger.DoubleTap doubleTap) =>
                doubleTap.Modifier.Family() == eitherSide.Family,
            (TriggerClashPattern.ChordPattern clashing, SummonTrigger.Chord chord) =>
                clashing.Chord.Equals(chord.KeyChord),
            _ => false,
        };
    }

    /// <summary>The warning configuration shows once for this trigger.</summary>
    public string Warning(SummonTrigger trigger)
    {
        ArgumentNullException.ThrowIfNull(trigger);
        return $"The summon trigger {trigger.ConfigurationText} is also bound by {BoundBy} ({HowBound}); {Consequence}. It is accepted, in case that binding is turned off.";
    }
}

/// <summary>The one Windows clash table.</summary>
public static class TriggerClashTable
{
    private const string SectionThirteen = "specification section 13";

    private static readonly ModifierFamily[] ControlAlt = [ModifierFamily.Control, ModifierFamily.Alt];

    /// <summary>Every entry, in the order section 13 names them.</summary>
    public static IReadOnlyList<TriggerClash> Entries { get; } =
    [
        new(
            new TriggerClashPattern.ChordPattern(new KeyChord([ModifierFamily.Alt], ChordKey.Space)),
            "the Windows window menu",
            "built into every window",
            "it registers, and then the window menu no longer opens from the keyboard",
            $"{SectionThirteen}; experiment 12"),
        new(
            new TriggerClashPattern.ChordPattern(new KeyChord([ModifierFamily.Control], ChordKey.Space)),
            "input method switching and editor completion",
            "used by input methods and by many editors",
            "it registers, and is then taken from them",
            $"{SectionThirteen}; experiment 12"),
        new(
            new TriggerClashPattern.ChordPattern(new KeyChord(ControlAlt, ChordKey.Space)),
            "AltGr and Space, on keyboard layouts with AltGr",
            "Windows sends Control and Alt for AltGr",
            "AltGr and Space also summons the panel, so it cannot type what that layout puts there",
            $"{SectionThirteen}; WF19"),
        new(
            new TriggerClashPattern.ChordPattern(
                new KeyChord([ModifierFamily.Control, ModifierFamily.Shift], ChordKey.Space)),
            "common applications, such as code editors showing parameter hints",
            "used inside those applications",
            "a chord that registers is taken from every application, including those",
            $"{SectionThirteen}; experiment 12"),
        new(
            new TriggerClashPattern.DoubleTapOfEitherSide(ModifierFamily.Shift),
            "JetBrains IDEs, Search Everywhere",
            "on by default; JetBrains can turn off double modifier key shortcuts",
            "both may react",
            $"{SectionThirteen}; WF20"),
    ];

    /// <summary>The entries the trigger matches.</summary>
    public static IReadOnlyList<TriggerClash> Clashes(SummonTrigger trigger)
    {
        return Entries.Where(entry => entry.Matches(trigger)).ToArray();
    }
}

/// <summary>A configured trigger with the warnings its clashes give.</summary>
public sealed record SummonTriggerConfiguration
{
    private SummonTriggerConfiguration(SummonTrigger trigger, IReadOnlyList<TriggerClash> clashes)
    {
        Trigger = trigger;
        Clashes = clashes;
        Warnings = clashes.Select(clash => clash.Warning(trigger)).ToArray();
    }

    public SummonTrigger Trigger { get; }

    public IReadOnlyList<TriggerClash> Clashes { get; }

    public IReadOnlyList<string> Warnings { get; }

    /// <exception cref="SummonTriggerRefusal">When the text is not a trigger Windows offers.</exception>
    public static SummonTriggerConfiguration Parse(string configurationText)
    {
        SummonTrigger trigger = SummonTrigger.Parse(configurationText);
        return new SummonTriggerConfiguration(trigger, TriggerClashTable.Clashes(trigger));
    }

    /// <summary>
    /// The warnings to show now: none when the panel last warned about this
    /// same trigger, so a warning is shown once, not at every start.
    /// </summary>
    public IReadOnlyList<string> WarningsToShow(string? lastWarnedTriggerText)
    {
        return lastWarnedTriggerText == Trigger.ConfigurationText ? [] : Warnings;
    }
}
