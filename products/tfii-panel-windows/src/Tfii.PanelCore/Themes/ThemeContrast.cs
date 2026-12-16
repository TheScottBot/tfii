// The token contrast check of shared/theme/README.md: WCAG 2.x relative
// luminance and contrast ratio over the README's pairs, a text pair needing
// 4.5:1, or 3:1 when every size it is drawn at is large text (24 units or
// more), and a non text pair 3:1. A pair with a system colour on either side
// is skipped until the panel resolves it. The tests keep the pairs equal to
// the README's table.

using System;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;

namespace Tfii.PanelCore.Themes;

public enum ThemeContrastRequirement
{
    NormalText,
    LargeText,
    NonText,
}

/// <summary>One pair the check measures.</summary>
/// <param name="Foreground">The token drawn.</param>
/// <param name="Background">The token it is drawn on.</param>
/// <param name="TextSizes">The font size tokens it is drawn at; empty for a non text pair.</param>
public sealed record ThemeContrastPair(string Foreground, string Background, IReadOnlyList<string> TextSizes)
{
    public bool Equals(ThemeContrastPair? other)
    {
        return other is not null
            && Foreground == other.Foreground
            && Background == other.Background
            && TextSizes.SequenceEqual(other.TextSizes);
    }

    public override int GetHashCode() => HashCode.Combine(Foreground, Background, TextSizes.Count);
}

public abstract record ThemeContrastVerdict
{
    private ThemeContrastVerdict()
    {
    }

    public sealed record Meets(double Ratio) : ThemeContrastVerdict;

    public sealed record Below(double Ratio) : ThemeContrastVerdict;

    public sealed record SkippedForSystemValue : ThemeContrastVerdict;
}

public sealed record ThemeContrastFinding(
    string Foreground,
    string Background,
    ThemeContrastRequirement Requirement,
    ThemeContrastVerdict Verdict)
{
    /// <summary>What the panel shows and logs; a ratio is cut, never rounded, to two places.</summary>
    public string Description
    {
        get
        {
            string pairName = $"{Foreground} on {Background}";
            string required = string.Create(
                CultureInfo.InvariantCulture,
                $"{ThemeContrast.MinimumRatio(Requirement):0.##}:1 for {Label(Requirement)}");
            return Verdict switch
            {
                ThemeContrastVerdict.Meets meets => $"{pairName} is {RatioText(meets.Ratio)}:1, meeting {required}",
                ThemeContrastVerdict.Below below => $"{pairName} is {RatioText(below.Ratio)}:1, below {required}",
                _ => $"{pairName} not checked: a system value is known only at run time",
            };
        }
    }

    private static string Label(ThemeContrastRequirement requirement) => requirement switch
    {
        ThemeContrastRequirement.NormalText => "normal text",
        ThemeContrastRequirement.LargeText => "large text",
        _ => "non text",
    };

    private static string RatioText(double ratio)
    {
        return (Math.Floor(ratio * 100) / 100).ToString("0.00", CultureInfo.InvariantCulture);
    }
}

public sealed record ThemeContrastReport(IReadOnlyList<ThemeContrastFinding> Findings)
{
    public IReadOnlyList<ThemeContrastFinding> Warnings =>
        Findings.Where(finding => finding.Verdict is ThemeContrastVerdict.Below).ToArray();

    public IReadOnlyList<ThemeContrastFinding> Skipped =>
        Findings.Where(finding => finding.Verdict is ThemeContrastVerdict.SkippedForSystemValue).ToArray();
}

public static class ThemeContrast
{
    /// <summary>WCAG's 18 point at regular weight, in design units.</summary>
    public const double LargeTextMinimumSize = 24.0;

    /// <summary>The README's pairs, in its order.</summary>
    public static IReadOnlyList<ThemeContrastPair> Pairs { get; } =
    [
        new("primary_text", "panel_fill", ["query_font_size", "title_font_size"]),
        new("secondary_text", "panel_fill", ["detail_font_size"]),
        new("dim_text", "panel_fill", ["query_font_size", "detail_font_size"]),
        new("selection_text", "selection_fill", ["title_font_size", "detail_font_size"]),
        new("outline_colour", "panel_fill", []),
        new("divider_colour", "panel_fill", []),
        new("selection_fill", "panel_fill", []),
    ];

    public static double MinimumRatio(ThemeContrastRequirement requirement)
    {
        return requirement == ThemeContrastRequirement.NormalText ? 4.5 : 3.0;
    }

    public static double RelativeLuminance(ThemeColour colour)
    {
        return (0.2126 * Linear(colour.Red)) + (0.7152 * Linear(colour.Green)) + (0.0722 * Linear(colour.Blue));
    }

    public static double Ratio(ThemeColour first, ThemeColour second)
    {
        double firstLuminance = RelativeLuminance(first);
        double secondLuminance = RelativeLuminance(second);
        return (Math.Max(firstLuminance, secondLuminance) + 0.05) / (Math.Min(firstLuminance, secondLuminance) + 0.05);
    }

    public static ThemeContrastReport Check(Theme theme)
    {
        ArgumentNullException.ThrowIfNull(theme);
        return new ThemeContrastReport(Pairs.Select(pair => Finding(pair, theme)).ToArray());
    }

    private static ThemeContrastFinding Finding(ThemeContrastPair pair, Theme theme)
    {
        ThemeContrastRequirement requirement = Requirement(pair, theme);
        ThemeContrastVerdict verdict;
        if (theme.Colour(pair.Foreground) is ThemeColour foreground && theme.Colour(pair.Background) is ThemeColour background)
        {
            double pairRatio = Ratio(foreground, background);
            verdict = pairRatio >= MinimumRatio(requirement)
                ? new ThemeContrastVerdict.Meets(pairRatio)
                : new ThemeContrastVerdict.Below(pairRatio);
        }
        else
        {
            verdict = new ThemeContrastVerdict.SkippedForSystemValue();
        }

        return new ThemeContrastFinding(pair.Foreground, pair.Background, requirement, verdict);
    }

    /// <summary>A size of system the panel has not resolved counts as normal text, the stricter case.</summary>
    private static ThemeContrastRequirement Requirement(ThemeContrastPair pair, Theme theme)
    {
        if (pair.TextSizes.Count == 0)
        {
            return ThemeContrastRequirement.NonText;
        }

        bool everySizeIsLarge = pair.TextSizes.All(sizeToken =>
            theme.Number(sizeToken) is double size && size >= LargeTextMinimumSize);
        return everySizeIsLarge ? ThemeContrastRequirement.LargeText : ThemeContrastRequirement.NormalText;
    }

    private static double Linear(byte channel)
    {
        double fraction = channel / 255.0;
        return fraction <= 0.04045 ? fraction / 12.92 : Math.Pow((fraction + 0.055) / 1.055, 2.4);
    }
}
