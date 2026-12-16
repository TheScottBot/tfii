// The summon trigger and its configuration text (section 13), as the macOS
// panel's SummonTrigger.swift reads it, with the Windows modifiers: a chord
// of control, alt, shift and windows with one key, registered with
// RegisterHotKey, or a double tap of Right Shift, the one modifier Windows
// offers for it (WD18). The default is control+alt+space.

using System;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;
using System.Text;

namespace Tfii.PanelCore.Triggers;

/// <summary>One or more modifiers with one other key.</summary>
public sealed record KeyChord
{
    private readonly ModifierFamily[] modifiersInChordOrder;

    /// <exception cref="SummonTriggerRefusal">For a chord with no modifier, or Shift alone on a character key.</exception>
    public KeyChord(IEnumerable<ModifierFamily> modifiers, ChordKey key)
    {
        ArgumentNullException.ThrowIfNull(modifiers);
        ArgumentNullException.ThrowIfNull(key);
        HashSet<ModifierFamily> distinct = [.. modifiers];
        if (distinct.Count == 0)
        {
            throw SummonTriggerRefusal.ChordWithoutModifier(key);
        }

        if (distinct.SetEquals([ModifierFamily.Shift]) && key.TypesACharacter)
        {
            throw SummonTriggerRefusal.ShiftOnlyOnCharacterKey(key);
        }

        modifiersInChordOrder = ModifierFamilies.InChordOrder.Where(distinct.Contains).ToArray();
        Key = key;
    }

    /// <summary>The modifiers, in the order a chord is written.</summary>
    public IReadOnlyList<ModifierFamily> Modifiers => modifiersInChordOrder;

    public ChordKey Key { get; }

    /// <summary>The RegisterHotKey modifier flags, without MOD_NOREPEAT.</summary>
    public uint HotKeyModifierFlags =>
        modifiersInChordOrder.Aggregate(0u, (flags, family) => flags | family.HotKeyFlag());

    public bool Equals(KeyChord? other)
    {
        return other is not null
            && Key.Equals(other.Key)
            && modifiersInChordOrder.SequenceEqual(other.modifiersInChordOrder);
    }

    public override int GetHashCode()
    {
        return HashCode.Combine(Key, HotKeyModifierFlags);
    }
}

/// <summary>What summons the panel.</summary>
public abstract record SummonTrigger
{
    /// <summary>The longest configuration text, in UTF-8 bytes, checked before parsing.</summary>
    public const int MaximumConfigurationBytes = 64;

    internal const string DoubleTapWord = "double";
    internal const char ChordSeparator = '+';

    private SummonTrigger()
    {
    }

    /// <summary>The default: the chord control+alt+space (WD18).</summary>
    public static SummonTrigger Standard { get; } =
        new Chord(new KeyChord([ModifierFamily.Control, ModifierFamily.Alt], ChordKey.Space));

    /// <summary>The one double tap Windows offers.</summary>
    public static SummonTrigger StandardDoubleTap { get; } = new DoubleTap(SidedModifier.RightShift);

    /// <summary>The trigger as configuration text writes it.</summary>
    public abstract string ConfigurationText { get; }

    /// <summary>
    /// Reads configuration text: its length in UTF-8 bytes first, then white
    /// space, then the words, ASCII letters folded to lower case.
    /// </summary>
    /// <exception cref="SummonTriggerRefusal">When the text is not a trigger Windows offers.</exception>
    public static SummonTrigger Parse(string configurationText)
    {
        ArgumentNullException.ThrowIfNull(configurationText);
        int utf8ByteCount = Encoding.UTF8.GetByteCount(configurationText);
        if (utf8ByteCount > MaximumConfigurationBytes)
        {
            throw SummonTriggerRefusal.TooLong(utf8ByteCount);
        }

        int position = 0;
        foreach (Rune scalar in configurationText.EnumerateRunes())
        {
            position++;
            if (scalar.Value != ' ' && Rune.IsWhiteSpace(scalar))
            {
                throw SummonTriggerRefusal.WhiteSpaceOtherThanSpace(position);
            }
        }

        string folded = FoldedToAsciiLowerCase(configurationText.Trim(' '));
        if (folded.Length == 0)
        {
            throw SummonTriggerRefusal.Empty();
        }

        string[] words = folded.Split(' ', StringSplitOptions.RemoveEmptyEntries);
        if (words[0] == DoubleTapWord)
        {
            return new DoubleTap(DoubleTapModifier(words[1..]));
        }

        return ChordFrom(folded);
    }

    private static SidedModifier DoubleTapModifier(string[] wordsAfterDouble)
    {
        if (wordsAfterDouble.Length == 0)
        {
            throw SummonTriggerRefusal.DoubleTapWithoutModifier();
        }

        if (wordsAfterDouble.Length > 1)
        {
            throw SummonTriggerRefusal.DoubleTapWithExtraWords();
        }

        string name = wordsAfterDouble[0];
        if (SidedModifiers.Named(name) is SidedModifier modifier)
        {
            if (modifier != SidedModifier.RightShift)
            {
                throw SummonTriggerRefusal.DoubleTapModifierNotOffered(modifier);
            }

            return modifier;
        }

        if (ModifierFamilies.Named(name) is ModifierFamily family)
        {
            throw SummonTriggerRefusal.DoubleTapNeedsSide(family);
        }

        throw SummonTriggerRefusal.UnknownModifier(name);
    }

    private static Chord ChordFrom(string folded)
    {
        string[] parts = folded.Split(ChordSeparator).Select(part => part.Trim(' ')).ToArray();
        if (parts.Length == 1 && SidedModifiers.Named(parts[0]) is SidedModifier alone)
        {
            throw SummonTriggerRefusal.ModifierAlone(alone);
        }

        HashSet<ModifierFamily> modifiers = [];
        List<ChordKey> keys = [];
        foreach (string part in parts)
        {
            if (part.Length == 0)
            {
                throw SummonTriggerRefusal.EmptyChordPart();
            }

            if (ModifierFamilies.Named(part) is ModifierFamily family)
            {
                if (!modifiers.Add(family))
                {
                    throw SummonTriggerRefusal.RepeatedModifier(family);
                }
            }
            else if (ChordKey.Named(part) is ChordKey key)
            {
                keys.Add(key);
            }
            else if (SidedModifiers.Named(part) is SidedModifier sided)
            {
                throw SummonTriggerRefusal.SidedModifierInChord(sided);
            }
            else
            {
                throw SummonTriggerRefusal.UnknownChordPart(part);
            }
        }

        if (keys.Count == 0)
        {
            throw SummonTriggerRefusal.ChordWithoutKey();
        }

        if (keys.Count > 1)
        {
            throw SummonTriggerRefusal.ChordWithMoreThanOneKey();
        }

        return new Chord(new KeyChord(modifiers, keys[0]));
    }

    private static string FoldedToAsciiLowerCase(string text)
    {
        StringBuilder folded = new(text.Length);
        foreach (char character in text)
        {
            folded.Append(character is >= 'A' and <= 'Z' ? (char)(character + 0x20) : character);
        }

        return folded.ToString();
    }

    /// <summary>Two presses and releases of one modifier within the interval.</summary>
    public sealed record DoubleTap(SidedModifier Modifier) : SummonTrigger
    {
        public override string ConfigurationText =>
            string.Create(CultureInfo.InvariantCulture, $"{DoubleTapWord} {Modifier.Name()}");
    }

    /// <summary>A chord registered as a system hot key.</summary>
    public sealed record Chord(KeyChord KeyChord) : SummonTrigger
    {
        public override string ConfigurationText =>
            string.Join(
                ChordSeparator,
                KeyChord.Modifiers.Select(family => family.Name()).Append(KeyChord.Key.Name));
    }
}
