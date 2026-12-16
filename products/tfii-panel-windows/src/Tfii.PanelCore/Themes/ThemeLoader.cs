// Reads one theme file strictly (datum 0.10), applying the file rules of
// shared/theme/README.md in their order and refusing the file at the first
// one broken: size, encoding, version, duplicates, fields, values. The
// macOS panel's ThemeLoader.swift applies the same rules in the same order.

using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text;
using System.Text.Json;

namespace Tfii.PanelCore.Themes;

/// <summary>A theme that read, with its contrast findings. The theme is applied either way.</summary>
public sealed record LoadedTheme(Theme Theme, ThemeContrastReport Contrast)
{
    /// <summary>The pairs below their requirement, which the panel shows and logs.</summary>
    public IReadOnlyList<ThemeContrastFinding> Warnings => Contrast.Warnings;
}

public static class ThemeLoader
{
    private const string SystemValue = "system";
    private const string FormatVersionName = "format_version";
    private const string NameName = "name";
    private const string TokensName = "tokens";
    private const string NotesName = "notes";

    private static readonly UTF8Encoding StrictUtf8 = new(encoderShouldEmitUTF8Identifier: false, throwOnInvalidBytes: true);

    /// <summary>The built in themes' files, by name in the shared folder.</summary>
    public static IReadOnlyList<string> BuiltInFileNames { get; } = ["thyme.json", "system.json"];

    /// <summary>Reads a built in theme, by the format's rules alone.</summary>
    public static LoadedTheme LoadBuiltIn(string fileName)
    {
        return Load(ThemeFormat.SharedFile(fileName));
    }

    /// <summary>
    /// Reads a user theme: the format's rules, and also no built in theme's
    /// name, so a menu never shows two themes that look alike.
    /// </summary>
    /// <exception cref="ThemeRefusal">When the file breaks a rule.</exception>
    public static LoadedTheme LoadUserTheme(ReadOnlySpan<byte> fileContents)
    {
        LoadedTheme loaded = Load(fileContents);
        string skeleton = ThemeNameSkeleton.Skeleton(loaded.Theme.Name);
        bool takesBuiltInName = BuiltInFileNames.Any(fileName =>
            ThemeNameSkeleton.Skeleton(LoadBuiltIn(fileName).Theme.Name) == skeleton);
        return takesBuiltInName ? throw ThemeRefusal.BuiltInName() : loaded;
    }

    /// <summary>
    /// Reads a user theme file, never more than one byte past the bound, so
    /// an oversized file is refused before it is copied. Only a file that can
    /// be read from start to end in place is read: a pipe, a device or a
    /// folder is refused as unreadable.
    /// </summary>
    /// <exception cref="ThemeRefusal">When the file cannot be read or breaks a rule.</exception>
    public static LoadedTheme LoadUserTheme(string filePath)
    {
        return LoadUserTheme(BoundedContents(filePath, ThemeFormat.Shared.MaximumFileBytes));
    }

    /// <summary>Reads a theme file against the format alone.</summary>
    /// <exception cref="ThemeRefusal">When the file breaks a rule.</exception>
    public static LoadedTheme Load(ReadOnlySpan<byte> fileContents)
    {
        ThemeFormat format = ThemeFormat.Shared;
        if (fileContents.Length > format.MaximumFileBytes)
        {
            throw ThemeRefusal.FileTooLarge(fileContents.Length, format.MaximumFileBytes);
        }

        RefuseAnyEncodingButUtf8(fileContents);
        ThemeDuplicateScan.CheckFormatVersionIsWrittenOnce(fileContents);
        using JsonDocument document = ParseDocument(fileContents);
        JsonElement root = document.RootElement;
        CheckFormatVersion(root, format);
        ThemeDuplicateScan.Check(fileContents);
        CheckFields(root, format);
        Theme theme = ReadValues(root, format);
        return new LoadedTheme(theme, ThemeContrast.Check(theme));
    }

    private static void RefuseAnyEncodingButUtf8(ReadOnlySpan<byte> bytes)
    {
        // JSON text holds no NUL byte, as a control character in a string must
        // be escaped, so a NUL marks UTF-16 or UTF-32.
        if (bytes.StartsWith((ReadOnlySpan<byte>)[0xEF, 0xBB, 0xBF]) || bytes.Contains((byte)0))
        {
            throw ThemeRefusal.MalformedDocument();
        }

        try
        {
            _ = StrictUtf8.GetCharCount(bytes);
        }
        catch (DecoderFallbackException)
        {
            throw ThemeRefusal.MalformedDocument();
        }
    }

    private static JsonDocument ParseDocument(ReadOnlySpan<byte> bytes)
    {
        JsonDocument document;
        try
        {
            document = JsonDocument.Parse(bytes.ToArray(), new JsonDocumentOptions { MaxDepth = 16 });
        }
        catch (JsonException)
        {
            throw ThemeRefusal.MalformedDocument();
        }

        if (document.RootElement.ValueKind != JsonValueKind.Object)
        {
            document.Dispose();
            throw ThemeRefusal.MalformedDocument();
        }

        return document;
    }

    private static void CheckFormatVersion(JsonElement root, ThemeFormat format)
    {
        // Read by its unescaped name, as the duplicate check before it counts
        // the name either way of writing it.
        JsonElement? version = root.EnumerateObject()
            .Where(property => property.Name == FormatVersionName)
            .Select(property => (JsonElement?)property.Value)
            .FirstOrDefault();
        if (version is not JsonElement written)
        {
            throw ThemeRefusal.MissingField(FormatVersionName);
        }

        bool supported = written.ValueKind == JsonValueKind.Number
            && written.TryGetDouble(out double number)
            && number == format.SupportedFormatVersion;
        if (!supported)
        {
            throw ThemeRefusal.UnsupportedFormatVersion(format.SupportedFormatVersion);
        }
    }

    /// <summary>Every object closed and every required name present, at every level, before any value is read.</summary>
    private static void CheckFields(JsonElement root, ThemeFormat format)
    {
        CheckNames(root, parent: null, format.TopLevelNames, format.RequiredTopLevelNames);
        JsonElement tokens = root.GetProperty(TokensName);
        if (tokens.ValueKind != JsonValueKind.Object)
        {
            throw ThemeRefusal.MalformedValue(TokensName, "an object holding every token");
        }

        CheckNames(tokens, TokensName, format.TokenNames, format.RequiredTokenNames);
        if (root.TryGetProperty(NotesName, out JsonElement notes))
        {
            if (notes.ValueKind != JsonValueKind.Object)
            {
                throw ThemeRefusal.MalformedValue(NotesName, "an object whose keys are token names");
            }

            CheckNames(notes, NotesName, format.NoteKeyNames, []);
        }
    }

    private static void CheckNames(JsonElement objectElement, string? parent, IReadOnlyList<string> known, IReadOnlyList<string> required)
    {
        foreach (JsonProperty property in objectElement.EnumerateObject())
        {
            if (!known.Contains(property.Name, StringComparer.Ordinal))
            {
                throw ThemeRefusal.UnknownField(ThemeRefusal.FieldPath(parent, property.Name));
            }
        }

        foreach (string name in required)
        {
            if (!objectElement.TryGetProperty(name, out _))
            {
                throw ThemeRefusal.MissingField(ThemeRefusal.FieldPath(parent, name));
            }
        }
    }

    private static Theme ReadValues(JsonElement root, ThemeFormat format)
    {
        ThemeValue name = ReadValue(root.GetProperty(NameName), format.NameRule, NameName, format);
        Dictionary<string, ThemeValue> tokens = new(StringComparer.Ordinal);
        JsonElement tokensElement = root.GetProperty(TokensName);
        foreach (string tokenName in format.TokenNames)
        {
            tokens[tokenName] = ReadValue(
                tokensElement.GetProperty(tokenName),
                format.TokenRules[tokenName],
                ThemeRefusal.FieldPath(TokensName, tokenName),
                format);
        }

        if (root.TryGetProperty(NotesName, out JsonElement notes))
        {
            foreach (JsonProperty note in notes.EnumerateObject())
            {
                _ = ReadValue(note.Value, format.NoteRule, ThemeRefusal.FieldPath(NotesName, note.Name), format);
            }
        }

        return new Theme(((ThemeValue.Text)name).Specified, tokens);
    }

    private static ThemeValue ReadValue(JsonElement value, ThemeValueRule rule, string field, ThemeFormat format)
    {
        if (value.ValueKind == JsonValueKind.String && rule.AllowsSystem && value.GetString() == SystemValue)
        {
            return ThemeValue.PlatformValue.Instance;
        }

        ThemeValue? read = rule.Kind switch
        {
            ThemeValueKind.Colour when value.ValueKind == JsonValueKind.String =>
                ThemeColour.FromHexadecimal(value.GetString()!) is ThemeColour colour ? new ThemeValue.Colour(colour) : null,
            ThemeValueKind.Number or ThemeValueKind.WholeNumber when value.ValueKind == JsonValueKind.Number =>
                ReadNumber(value, rule),
            ThemeValueKind.VisibleText when value.ValueKind == JsonValueKind.String =>
                format.IsVisible(value.GetString()!, rule.MaximumLength)
                    ? new ThemeValue.Text(value.GetString()!)
                    : null,
            _ => null,
        };
        return read ?? throw ThemeRefusal.MalformedValue(field, rule.Expectation);
    }

    private static ThemeValue.Number? ReadNumber(JsonElement value, ThemeValueRule rule)
    {
        if (!value.TryGetDouble(out double number) || !double.IsFinite(number))
        {
            return null;
        }

        // A whole number may be written 3 or 3.0, and nothing with a fraction.
        if (rule.Kind == ThemeValueKind.WholeNumber && Math.Floor(number) != number)
        {
            return null;
        }

        return number >= rule.Minimum && number <= rule.Maximum ? new ThemeValue.Number(number) : null;
    }

    private static byte[] BoundedContents(string filePath, int maximumBytes)
    {
        try
        {
            using FileStream themeFile = new(filePath, FileMode.Open, FileAccess.Read, FileShare.Read, bufferSize: 1, FileOptions.None);
            if (!themeFile.CanSeek)
            {
                throw ThemeRefusal.UnreadableFile();
            }

            byte[] contents = new byte[maximumBytes + 1];
            int filled = 0;
            int read;
            while (filled < contents.Length && (read = themeFile.Read(contents, filled, contents.Length - filled)) > 0)
            {
                filled += read;
            }

            return contents[..filled];
        }
        catch (Exception failure) when (failure is IOException or UnauthorizedAccessException or ArgumentException or NotSupportedException)
        {
            throw ThemeRefusal.UnreadableFile();
        }
    }
}
