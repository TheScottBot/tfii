// The keys a summon chord may use on Windows, each with its name in
// configuration text and its virtual key code for RegisterHotKey. Names are
// lower case ASCII with a hyphen between words, as the macOS panel writes
// them, but they name the keys as Windows keyboards label them: enter,
// backspace and delete, where macOS has return, delete and forward-delete.

using System;
using System.Collections.Generic;
using System.Linq;

namespace Tfii.PanelCore.Triggers;

/// <summary>One key a chord may use besides its modifiers.</summary>
public sealed record ChordKey
{
    private ChordKey(string name, uint virtualKey, bool typesACharacter)
    {
        Name = name;
        VirtualKey = virtualKey;
        TypesACharacter = typesACharacter;
    }

    /// <summary>The key's name in configuration text.</summary>
    public string Name { get; }

    /// <summary>The Windows virtual key code RegisterHotKey takes.</summary>
    public uint VirtualKey { get; }

    /// <summary>
    /// Whether the key types a character: a letter, digit, punctuation or
    /// space. Shift alone on such a key would take that character from every
    /// application, so such a chord is refused.
    /// </summary>
    public bool TypesACharacter { get; }

    public static ChordKey Space { get; } = new("space", 0x20, typesACharacter: true);

    /// <summary>Every key, in the order configuration help lists them.</summary>
    public static IReadOnlyList<ChordKey> All { get; } = BuildAll();

    /// <summary>The key of that name, or null.</summary>
    public static ChordKey? Named(string name)
    {
        return All.FirstOrDefault(key => string.Equals(key.Name, name, StringComparison.Ordinal));
    }

    private static List<ChordKey> BuildAll()
    {
        List<ChordKey> keys = [];
        for (char letter = 'a'; letter <= 'z'; letter++)
        {
            keys.Add(new ChordKey(letter.ToString(), 0x41u + (uint)(letter - 'a'), typesACharacter: true));
        }

        for (char digit = '0'; digit <= '9'; digit++)
        {
            keys.Add(new ChordKey(digit.ToString(), 0x30u + (uint)(digit - '0'), typesACharacter: true));
        }

        for (uint functionNumber = 1; functionNumber <= 20; functionNumber++)
        {
            keys.Add(new ChordKey($"f{functionNumber}", 0x6Fu + functionNumber, typesACharacter: false));
        }

        keys.Add(Space);
        keys.Add(new ChordKey("enter", 0x0D, typesACharacter: false));
        keys.Add(new ChordKey("tab", 0x09, typesACharacter: false));
        keys.Add(new ChordKey("escape", 0x1B, typesACharacter: false));
        keys.Add(new ChordKey("backspace", 0x08, typesACharacter: false));
        keys.Add(new ChordKey("delete", 0x2E, typesACharacter: false));
        keys.Add(new ChordKey("home", 0x24, typesACharacter: false));
        keys.Add(new ChordKey("end", 0x23, typesACharacter: false));
        keys.Add(new ChordKey("page-up", 0x21, typesACharacter: false));
        keys.Add(new ChordKey("page-down", 0x22, typesACharacter: false));
        keys.Add(new ChordKey("left-arrow", 0x25, typesACharacter: false));
        keys.Add(new ChordKey("up-arrow", 0x26, typesACharacter: false));
        keys.Add(new ChordKey("right-arrow", 0x27, typesACharacter: false));
        keys.Add(new ChordKey("down-arrow", 0x28, typesACharacter: false));
        keys.Add(new ChordKey("minus", 0xBD, typesACharacter: true));
        keys.Add(new ChordKey("equals", 0xBB, typesACharacter: true));
        keys.Add(new ChordKey("left-bracket", 0xDB, typesACharacter: true));
        keys.Add(new ChordKey("right-bracket", 0xDD, typesACharacter: true));
        keys.Add(new ChordKey("backslash", 0xDC, typesACharacter: true));
        keys.Add(new ChordKey("semicolon", 0xBA, typesACharacter: true));
        keys.Add(new ChordKey("quote", 0xDE, typesACharacter: true));
        keys.Add(new ChordKey("comma", 0xBC, typesACharacter: true));
        keys.Add(new ChordKey("period", 0xBE, typesACharacter: true));
        keys.Add(new ChordKey("slash", 0xBF, typesACharacter: true));
        keys.Add(new ChordKey("grave", 0xC0, typesACharacter: true));
        return keys;
    }
}
