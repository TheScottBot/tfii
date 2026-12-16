using System;
using System.Globalization;
using System.Linq;

namespace Tfii.PanelCore.Themes;

/// <summary>Why a theme file was refused, as the macOS panel counts it (datum 0.15).</summary>
public enum ThemeRefusalCategory
{
    FileTooLarge,
    MalformedDocument,
    DuplicateField,
    UnknownField,
    MissingField,
    UnsupportedFormatVersion,
    MalformedValue,
    BuiltInName,
    UnreadableFile,
}

/// <summary>
/// A refused theme file. It names the field and the rule broken, never a
/// value from the file, so it can be logged and shown as it is.
/// </summary>
public sealed class ThemeRefusal : Exception
{
    /// <summary>The longest name a refusal repeats; a name from a hostile file may be as long as the file.</summary>
    public const int MaximumShownNameCharacters = 64;

    public ThemeRefusal()
        : this(ThemeRefusalCategory.MalformedDocument, null, "theme file is not UTF-8 JSON holding one object")
    {
    }

    public ThemeRefusal(string message)
        : this(ThemeRefusalCategory.MalformedDocument, null, message)
    {
    }

    public ThemeRefusal(string message, Exception innerException)
        : base(message, innerException)
    {
        Category = ThemeRefusalCategory.MalformedDocument;
    }

    private ThemeRefusal(ThemeRefusalCategory category, string? field, string explanation)
        : base(explanation)
    {
        Category = category;
        Field = field;
    }

    public ThemeRefusalCategory Category { get; }

    /// <summary>The field refused, as a dotted path such as tokens.dim_text, or null for the whole file.</summary>
    public string? Field { get; }

    internal static ThemeRefusal FileTooLarge(long byteCount, int maximumBytes) => new(
        ThemeRefusalCategory.FileTooLarge,
        null,
        string.Create(CultureInfo.InvariantCulture, $"theme file is {byteCount} bytes, over the limit of {maximumBytes}"));

    internal static ThemeRefusal MalformedDocument() => new();

    internal static ThemeRefusal DuplicateField(string field) => new(
        ThemeRefusalCategory.DuplicateField, field, $"{field} appears more than once");

    internal static ThemeRefusal UnknownField(string field) => new(
        ThemeRefusalCategory.UnknownField, field, $"{field} is not part of the theme format");

    internal static ThemeRefusal MissingField(string field) => new(
        ThemeRefusalCategory.MissingField, field, $"{field} is missing");

    internal static ThemeRefusal UnsupportedFormatVersion(int supported) => new(
        ThemeRefusalCategory.UnsupportedFormatVersion,
        "format_version",
        string.Create(CultureInfo.InvariantCulture, $"format_version is not supported; this panel reads version {supported}"));

    internal static ThemeRefusal MalformedValue(string field, string expectation) => new(
        ThemeRefusalCategory.MalformedValue, field, $"{field} must be {expectation}");

    internal static ThemeRefusal BuiltInName() => new(
        ThemeRefusalCategory.BuiltInName, "name", "name is a built in theme's name; a user theme needs its own");

    internal static ThemeRefusal UnreadableFile() => new(
        ThemeRefusalCategory.UnreadableFile, null, "theme file could not be read");

    /// <summary>
    /// A dotted path naming a field, safe to log: a name that is long, or holds
    /// anything but ASCII letters, digits and underscores, is described by
    /// its length instead of repeated.
    /// </summary>
    internal static string FieldPath(string? parent, string name)
    {
        int scalarCount = name.EnumerateRunes().Count();
        bool isPlain = name.Length > 0
            && scalarCount <= MaximumShownNameCharacters
            && name.All(character => character is (>= 'a' and <= 'z') or (>= 'A' and <= 'Z') or (>= '0' and <= '9') or '_');
        string shown = isPlain
            ? name
            : string.Create(CultureInfo.InvariantCulture, $"(a name of {scalarCount} characters)");
        return parent is null ? shown : $"{parent}.{shown}";
    }
}
