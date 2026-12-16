using System;
using System.Collections.Generic;
using System.Globalization;

namespace Tfii.PanelCore.Themes;

/// <summary>An opaque sRGB colour, as a theme writes it.</summary>
public readonly record struct ThemeColour(byte Red, byte Green, byte Blue)
{
    /// <summary>The colour of #rrggbb text, either case, or null.</summary>
    public static ThemeColour? FromHexadecimal(string text)
    {
        ArgumentNullException.ThrowIfNull(text);
        if (text.Length != 7 || text[0] != '#')
        {
            return null;
        }

        for (int index = 1; index < 7; index++)
        {
            if (!char.IsAsciiHexDigit(text[index]))
            {
                return null;
            }
        }

        return new ThemeColour(
            byte.Parse(text.AsSpan(1, 2), NumberStyles.AllowHexSpecifier, CultureInfo.InvariantCulture),
            byte.Parse(text.AsSpan(3, 2), NumberStyles.AllowHexSpecifier, CultureInfo.InvariantCulture),
            byte.Parse(text.AsSpan(5, 2), NumberStyles.AllowHexSpecifier, CultureInfo.InvariantCulture));
    }
}

/// <summary>One token's value: the platform's own, or one the theme gives.</summary>
public abstract record ThemeValue
{
    private ThemeValue()
    {
    }

    /// <summary>The platform's value, resolved at run time.</summary>
    public sealed record PlatformValue : ThemeValue
    {
        public static PlatformValue Instance { get; } = new();
    }

    public sealed record Colour(ThemeColour Specified) : ThemeValue;

    public sealed record Number(double Specified) : ThemeValue;

    public sealed record Text(string Specified) : ThemeValue;
}

/// <summary>A theme that read, by the format's rules.</summary>
/// <param name="Name">The name a user chooses it by.</param>
/// <param name="Tokens">Every token, by its name in the format.</param>
public sealed record Theme(string Name, IReadOnlyDictionary<string, ThemeValue> Tokens)
{
    /// <summary>The token's colour, or null for system or a token that is no colour.</summary>
    public ThemeColour? Colour(string tokenName)
    {
        return Tokens.TryGetValue(tokenName, out ThemeValue? value) && value is ThemeValue.Colour colour
            ? colour.Specified
            : null;
    }

    /// <summary>The token's number, or null for system.</summary>
    public double? Number(string tokenName)
    {
        return Tokens.TryGetValue(tokenName, out ThemeValue? value) && value is ThemeValue.Number number
            ? number.Specified
            : null;
    }
}
