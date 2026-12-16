// Theme names compare by their confusable skeletons, after UTS 39, in the
// steps and order shared/theme/README.md gives: spaces removed, NFKD,
// combining marks removed, each look alike replaced by its prototype from
// name-confusables.json, lower cased, and replaced again. The table is the
// shared file itself, compiled in, so no copy of it is kept here.

using System.Globalization;
using System.Text;

namespace Tfii.PanelCore.Themes;

public static class ThemeNameSkeleton
{
    /// <summary>The most rows the table may hold, a bound the tests enforce.</summary>
    public const int MaximumMappings = 512;

    public static string Skeleton(string name)
    {
        System.ArgumentNullException.ThrowIfNull(name);
        ThemeFormat format = ThemeFormat.Shared;
        StringBuilder withoutSpaces = new(name.Length);
        foreach (Rune scalar in name.EnumerateRunes())
        {
            if (!format.IsSpace(scalar.Value))
            {
                withoutSpaces.Append(scalar.ToString());
            }
        }

        StringBuilder withoutMarks = new(withoutSpaces.Length);
        foreach (Rune scalar in withoutSpaces.ToString().Normalize(NormalizationForm.FormKD).EnumerateRunes())
        {
            if (Rune.GetUnicodeCategory(scalar) != UnicodeCategory.NonSpacingMark)
            {
                withoutMarks.Append(scalar.ToString());
            }
        }

        return Mapped(Mapped(withoutMarks.ToString()).ToLowerInvariant());
    }

    private static string Mapped(string text)
    {
        StringBuilder mapped = new(text.Length);
        foreach (Rune scalar in text.EnumerateRunes())
        {
            if (ThemeFormat.Shared.Confusables.TryGetValue(scalar.Value, out int[]? prototype))
            {
                foreach (int prototypeScalar in prototype)
                {
                    mapped.Append(char.ConvertFromUtf32(prototypeScalar));
                }
            }
            else
            {
                mapped.Append(scalar.ToString());
            }
        }

        return mapped.ToString();
    }
}
