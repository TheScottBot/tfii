using System;
using System.Globalization;
using System.Linq;

namespace Tfii.PanelCore.Triggers;

/// <summary>Why a summon trigger was refused, as a category a caller counts.</summary>
public enum SummonTriggerRefusalCategory
{
    Empty,
    TooLong,
    DisallowedWhiteSpace,
    UnknownName,
    MalformedDoubleTap,
    MalformedChord,
    ChordWithoutModifier,
    ShiftOnlyCharacterChord,
    DoubleTapNotOffered,
}

/// <summary>
/// A refused summon trigger. The explanation says what to write instead, and
/// repeats a name from the text only when it is printable ASCII.
/// </summary>
public sealed class SummonTriggerRefusal : Exception
{
    public SummonTriggerRefusal()
        : this(SummonTriggerRefusalCategory.Empty, "The summon trigger was refused.")
    {
    }

    public SummonTriggerRefusal(string message)
        : this(SummonTriggerRefusalCategory.Empty, message)
    {
    }

    public SummonTriggerRefusal(string message, Exception innerException)
        : base(message, innerException)
    {
        Category = SummonTriggerRefusalCategory.Empty;
    }

    private SummonTriggerRefusal(SummonTriggerRefusalCategory category, string explanation)
        : base(explanation)
    {
        Category = category;
    }

    public SummonTriggerRefusalCategory Category { get; }

    public string Explanation => Message;

    private static string DoubleTapExample => SummonTrigger.StandardDoubleTap.ConfigurationText;

    private static string ChordExample => SummonTrigger.Standard.ConfigurationText;

    internal static SummonTriggerRefusal Empty() => new(
        SummonTriggerRefusalCategory.Empty,
        $"The summon trigger is empty; write a chord such as {ChordExample}, or the double tap {DoubleTapExample}.");

    internal static SummonTriggerRefusal TooLong(int utf8ByteCount) => new(
        SummonTriggerRefusalCategory.TooLong,
        Text($"The summon trigger is {utf8ByteCount} bytes long; at most {SummonTrigger.MaximumConfigurationBytes} are allowed."));

    internal static SummonTriggerRefusal WhiteSpaceOtherThanSpace(int position) => new(
        SummonTriggerRefusalCategory.DisallowedWhiteSpace,
        Text($"Character {position} of the summon trigger is white space other than a plain space, such as a tab, a line break or a non breaking space; only plain spaces may be used."));

    internal static SummonTriggerRefusal DoubleTapWithoutModifier() => new(
        SummonTriggerRefusalCategory.MalformedDoubleTap,
        $"A double tap must name one modifier with its side: {DoubleTapExample}.");

    internal static SummonTriggerRefusal DoubleTapWithExtraWords() => new(
        SummonTriggerRefusalCategory.MalformedDoubleTap,
        $"A double tap names exactly one modifier with its side: {DoubleTapExample}.");

    internal static SummonTriggerRefusal DoubleTapNeedsSide(ModifierFamily family) => new(
        SummonTriggerRefusalCategory.MalformedDoubleTap,
        family == ModifierFamily.Shift
            ? $"A double tap must name a side; on Windows that is {DoubleTapExample}."
            : $"On Windows a double tap of {family.Name()} is not offered; the one double tap is {DoubleTapExample}.");

    internal static SummonTriggerRefusal DoubleTapModifierNotOffered(SidedModifier modifier) => new(
        SummonTriggerRefusalCategory.DoubleTapNotOffered,
        $"On Windows a double tap of {modifier.Name()} is not offered; the one double tap is {DoubleTapExample}.");

    internal static SummonTriggerRefusal UnknownModifier(string word) => new(
        SummonTriggerRefusalCategory.UnknownName,
        $"{Described(word)} is not a modifier a double tap can use; on Windows the one double tap is {DoubleTapExample}.");

    internal static SummonTriggerRefusal ModifierAlone(SidedModifier modifier) => new(
        SummonTriggerRefusalCategory.MalformedDoubleTap,
        modifier == SidedModifier.RightShift
            ? $"{modifier.Name()} on its own is not a trigger; write {DoubleTapExample} for a double tap."
            : $"{modifier.Name()} on its own is not a trigger; write a chord such as {ChordExample}.");

    internal static SummonTriggerRefusal EmptyChordPart() => new(
        SummonTriggerRefusalCategory.MalformedChord,
        $"A chord has an empty part; put exactly one name between each {SummonTrigger.ChordSeparator} sign.");

    internal static SummonTriggerRefusal UnknownChordPart(string part) => new(
        SummonTriggerRefusalCategory.UnknownName,
        $"{Described(part)} is neither a modifier nor a key name a chord can use.");

    internal static SummonTriggerRefusal SidedModifierInChord(SidedModifier modifier) => new(
        SummonTriggerRefusalCategory.MalformedChord,
        $"A chord cannot tell left from right; write {modifier.Family().Name()} instead of {modifier.Name()}.");

    internal static SummonTriggerRefusal RepeatedModifier(ModifierFamily family) => new(
        SummonTriggerRefusalCategory.MalformedChord,
        $"A chord names {family.Name()} more than once.");

    internal static SummonTriggerRefusal ChordWithoutModifier(ChordKey key) => new(
        SummonTriggerRefusalCategory.ChordWithoutModifier,
        $"A chord needs at least one modifier with {key.Name}, such as {ModifierFamily.Alt.Name()}{SummonTrigger.ChordSeparator}{key.Name}.");

    internal static SummonTriggerRefusal ShiftOnlyOnCharacterKey(ChordKey key)
    {
        string shift = ModifierFamily.Shift.Name();
        string control = ModifierFamily.Control.Name();
        char separator = SummonTrigger.ChordSeparator;
        return new(
            SummonTriggerRefusalCategory.ShiftOnlyCharacterChord,
            $"{shift}{separator}{key.Name} would take that character from every application; add another modifier, such as {control}{separator}{shift}{separator}{key.Name}.");
    }

    internal static SummonTriggerRefusal ChordWithoutKey() => new(
        SummonTriggerRefusalCategory.MalformedChord,
        $"A chord needs one key besides its modifiers, such as {ChordExample}.");

    internal static SummonTriggerRefusal ChordWithMoreThanOneKey() => new(
        SummonTriggerRefusalCategory.MalformedChord,
        "A chord takes only one key besides its modifiers.");

    private static string Text(FormattableString text) => text.ToString(CultureInfo.InvariantCulture);

    private static string Described(string part)
    {
        bool printableAscii = part.Length > 0 && part.All(character => character is >= ' ' and <= '~');
        if (printableAscii)
        {
            return part;
        }

        int count = part.EnumerateRunes().Count();
        string noun = count == 1 ? "character" : "characters";
        return Text($"A name of {count} {noun} holding something other than ASCII letters, digits and hyphens");
    }
}
