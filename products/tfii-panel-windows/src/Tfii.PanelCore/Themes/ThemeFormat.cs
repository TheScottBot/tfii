// The theme format as shared/theme defines it, read from the files
// themselves, which the project compiles in: the schema gives the size
// bound, the field names, every value's bound and the visible text pattern,
// and name-confusables.json the look alike table. Nothing here restates a
// name or a bound, so the Windows panel reads exactly the format the macOS
// panel does (shared/theme/README.md), and a change to the schema changes
// both panels or fails this one's tests.

using System;
using System.Collections.Generic;
using System.Globalization;
using System.IO;
using System.Linq;
using System.Reflection;
using System.Text;
using System.Text.Json;

namespace Tfii.PanelCore.Themes;

/// <summary>What one field's value may be, read from the schema.</summary>
public sealed record ThemeValueRule(
    ThemeValueKind Kind,
    bool AllowsSystem,
    double Minimum = double.NegativeInfinity,
    double Maximum = double.PositiveInfinity,
    int MaximumLength = int.MaxValue)
{
    /// <summary>What a refusal says the value must be.</summary>
    public string Expectation
    {
        get
        {
            string kindText = Kind switch
            {
                ThemeValueKind.Colour => "a colour written #rrggbb",
                ThemeValueKind.Number => Text($"a number from {Minimum} to {Maximum}"),
                ThemeValueKind.WholeNumber => Text($"a whole number from {Minimum} to {Maximum}"),
                ThemeValueKind.VisibleText => Text($"visible text of at most {MaximumLength} characters"),
                _ => "a value of the theme format",
            };
            return AllowsSystem ? $"{kindText}, or system" : kindText;
        }
    }

    private static string Text(FormattableString text) => text.ToString(CultureInfo.InvariantCulture);
}

public enum ThemeValueKind
{
    Colour,
    Number,
    WholeNumber,
    VisibleText,
}

/// <summary>The theme format, read once from the compiled in shared files.</summary>
public sealed class ThemeFormat
{
    private const string ResourcePrefix = "Tfii.Theme.";
    private const string ColourPattern = "^#[0-9A-Fa-f]{6}$";
    private const string SystemValue = "system";

    private ThemeFormat(JsonElement schema, IReadOnlyDictionary<int, int[]> confusables)
    {
        JsonElement properties = schema.GetProperty("properties");
        JsonElement definitions = schema.GetProperty("$defs");
        MaximumFileBytes = schema.GetProperty("x-tfii-max-file-bytes").GetInt32();
        SupportedFormatVersion = properties.GetProperty("format_version").GetProperty("const").GetInt32();
        TopLevelNames = properties.EnumerateObject().Select(property => property.Name).ToArray();
        RequiredTopLevelNames = StringList(schema.GetProperty("required"));
        JsonElement tokens = properties.GetProperty("tokens");
        TokenNames = tokens.GetProperty("properties").EnumerateObject().Select(property => property.Name).ToArray();
        RequiredTokenNames = StringList(tokens.GetProperty("required"));
        NoteKeyNames = StringList(definitions.GetProperty("token_name").GetProperty("enum"));
        NameRule = Rule(properties.GetProperty("name"), definitions);
        NoteRule = Rule(properties.GetProperty("notes").GetProperty("additionalProperties"), definitions);
        TokenRules = tokens.GetProperty("properties").EnumerateObject()
            .ToDictionary(property => property.Name, property => Rule(property.Value, definitions), StringComparer.Ordinal);
        (ForbiddenScalars, SpaceScalars) = VisibleTextSets(
            definitions.GetProperty("visible_text").GetProperty("pattern").GetString()!);
        Confusables = confusables;
    }

    /// <summary>The format, read from the compiled in schema and table.</summary>
    public static ThemeFormat Shared { get; } = ReadShared();

    public int MaximumFileBytes { get; }

    public int SupportedFormatVersion { get; }

    public IReadOnlyList<string> TopLevelNames { get; }

    public IReadOnlyList<string> RequiredTopLevelNames { get; }

    /// <summary>Every token, in the schema's order.</summary>
    public IReadOnlyList<string> TokenNames { get; }

    public IReadOnlyList<string> RequiredTokenNames { get; }

    public IReadOnlyList<string> NoteKeyNames { get; }

    public ThemeValueRule NameRule { get; }

    public ThemeValueRule NoteRule { get; }

    public IReadOnlyDictionary<string, ThemeValueRule> TokenRules { get; }

    /// <summary>Scalar ranges visible text may never hold.</summary>
    public IReadOnlyList<(int First, int Last)> ForbiddenScalars { get; }

    /// <summary>The spaces: visible text needs one scalar outside these.</summary>
    public IReadOnlyList<(int First, int Last)> SpaceScalars { get; }

    /// <summary>Each look alike scalar and the scalars of its prototype.</summary>
    public IReadOnlyDictionary<int, int[]> Confusables { get; }

    /// <summary>A compiled in shared file's bytes.</summary>
    public static byte[] SharedFile(string fileName)
    {
        using Stream? stream = typeof(ThemeFormat).Assembly.GetManifestResourceStream(ResourcePrefix + fileName)
            ?? throw new InvalidOperationException($"the shared theme file {fileName} is not compiled in");
        using MemoryStream copied = new();
        stream.CopyTo(copied);
        return copied.ToArray();
    }

    /// <summary>Whether the text is visible text of at most that many scalars.</summary>
    public bool IsVisible(string text, int maximumLength)
    {
        ArgumentNullException.ThrowIfNull(text);
        int count = 0;
        bool holdsVisible = false;
        foreach (Rune scalar in text.EnumerateRunes())
        {
            count++;
            if (InRanges(ForbiddenScalars, scalar.Value))
            {
                return false;
            }

            holdsVisible |= !InRanges(SpaceScalars, scalar.Value);
        }

        // A lone surrogate is not a scalar: EnumerateRunes gives it as U+FFFD,
        // so the text is checked to be well formed as well.
        return count >= 1 && count <= maximumLength && holdsVisible && IsWellFormed(text);
    }

    public bool IsSpace(int scalar) => InRanges(SpaceScalars, scalar);

    internal static bool InRanges(IReadOnlyList<(int First, int Last)> ranges, int scalar)
    {
        return ranges.Any(range => scalar >= range.First && scalar <= range.Last);
    }

    private static bool IsWellFormed(string text)
    {
        for (int index = 0; index < text.Length; index++)
        {
            if (char.IsHighSurrogate(text[index]))
            {
                if (index + 1 >= text.Length || !char.IsLowSurrogate(text[index + 1]))
                {
                    return false;
                }

                index++;
            }
            else if (char.IsLowSurrogate(text[index]))
            {
                return false;
            }
        }

        return true;
    }

    private static ThemeFormat ReadShared()
    {
        using JsonDocument schema = JsonDocument.Parse(SharedFile("tfii-theme.schema.json"));
        using JsonDocument table = JsonDocument.Parse(SharedFile("name-confusables.json"));
        Dictionary<int, int[]> confusables = [];
        foreach (JsonElement row in table.RootElement.GetProperty("mappings").EnumerateArray())
        {
            int[] scalars = row.EnumerateArray()
                .Select(cell => int.Parse(cell.GetString()!, NumberStyles.AllowHexSpecifier, CultureInfo.InvariantCulture))
                .ToArray();
            confusables.Add(scalars[0], scalars[1..]);
        }

        return new ThemeFormat(schema.RootElement.Clone(), confusables);
    }

    private static string[] StringList(JsonElement array)
    {
        return array.EnumerateArray().Select(entry => entry.GetString()!).ToArray();
    }

    /// <summary>
    /// The rule a schema node gives. Only the shapes the theme schema uses are
    /// read; any other shape stops the panel's tests, so a schema change is
    /// never read wrongly in silence.
    /// </summary>
    private static ThemeValueRule Rule(JsonElement node, JsonElement definitions)
    {
        int maximumLength = node.TryGetProperty("maxLength", out JsonElement length) ? length.GetInt32() : int.MaxValue;
        if (node.TryGetProperty("$ref", out JsonElement reference))
        {
            string definitionName = reference.GetString()!["#/$defs/".Length..];
            if (definitionName == "visible_text")
            {
                return new ThemeValueRule(ThemeValueKind.VisibleText, AllowsSystem: false, MaximumLength: maximumLength);
            }

            return Rule(definitions.GetProperty(definitionName), definitions);
        }

        if (node.TryGetProperty("oneOf", out JsonElement alternatives))
        {
            bool allowsSystem = false;
            List<ThemeValueRule> others = [];
            foreach (JsonElement alternative in alternatives.EnumerateArray())
            {
                if (alternative.TryGetProperty("const", out JsonElement constant)
                    && constant.ValueKind == JsonValueKind.String
                    && constant.GetString() == SystemValue)
                {
                    allowsSystem = true;
                }
                else
                {
                    others.Add(Rule(alternative, definitions));
                }
            }

            if (others.Count != 1)
            {
                throw new InvalidOperationException("the theme schema has a choice this panel does not read");
            }

            return others[0] with { AllowsSystem = allowsSystem };
        }

        string? type = node.TryGetProperty("type", out JsonElement typeElement) ? typeElement.GetString() : null;
        double minimum = node.TryGetProperty("minimum", out JsonElement low) ? low.GetDouble() : double.NegativeInfinity;
        double maximum = node.TryGetProperty("maximum", out JsonElement high) ? high.GetDouble() : double.PositiveInfinity;
        return type switch
        {
            "number" => new ThemeValueRule(ThemeValueKind.Number, AllowsSystem: false, minimum, maximum),
            "integer" => new ThemeValueRule(ThemeValueKind.WholeNumber, AllowsSystem: false, minimum, maximum),
            "string" when node.TryGetProperty("pattern", out JsonElement pattern) && pattern.GetString() == ColourPattern =>
                new ThemeValueRule(ThemeValueKind.Colour, AllowsSystem: false),
            _ => throw new InvalidOperationException("the theme schema has a value shape this panel does not read"),
        };
    }

    /// <summary>
    /// The forbidden scalars and the spaces, from the visible text pattern:
    /// its first class is every scalar visible text may not hold, and its
    /// middle class those and the spaces, so the spaces are the difference.
    /// </summary>
    private static (IReadOnlyList<(int, int)> Forbidden, IReadOnlyList<(int, int)> Spaces) VisibleTextSets(string pattern)
    {
        List<List<(int First, int Last)>> classes = [];
        int index = 0;
        while ((index = pattern.IndexOf("[^", index, StringComparison.Ordinal)) >= 0)
        {
            index += 2;
            List<(int, int)> ranges = [];
            while (pattern[index] != ']')
            {
                int first = ReadScalar(pattern, ref index);
                int last = first;
                if (pattern[index] == '-')
                {
                    index++;
                    last = ReadScalar(pattern, ref index);
                }

                ranges.Add((first, last));
            }

            classes.Add(ranges);
        }

        if (classes.Count != 3)
        {
            throw new InvalidOperationException("the visible text pattern has a shape this panel does not read");
        }

        List<(int First, int Last)> forbidden = classes[0];
        List<(int First, int Last)> spaces = classes[1].Where(range => !forbidden.Contains(range)).ToList();
        return (forbidden, spaces);
    }

    private static int ReadScalar(string pattern, ref int index)
    {
        if (pattern[index] == '\\' && pattern[index + 1] == 'u')
        {
            int value = int.Parse(pattern.AsSpan(index + 2, 4), NumberStyles.AllowHexSpecifier, CultureInfo.InvariantCulture);
            index += 6;
            return value;
        }

        Rune scalar = Rune.GetRuneAt(pattern, index);
        index += scalar.Utf16SequenceLength;
        return scalar.Value;
    }
}
