using System;
using System.Collections.Generic;
using System.Linq;
using System.Text;
using System.Text.Json.Nodes;
using Microsoft.VisualStudio.TestTools.UnitTesting;
using Tfii.PanelCore.Themes;
using Tfii.PanelTestSupport;

namespace Tfii.PanelCore.Tests;

[TestClass]
public sealed class ThemeLoaderTests
{
    [TestMethod]
    public void TheBuiltInThemesReadByTheFormatAlone()
    {
        LoadedTheme thyme = ThemeLoader.LoadBuiltIn("thyme.json");
        Assert.AreEqual("Thyme", thyme.Theme.Name);
        Assert.AreEqual(new ThemeColour(0x12, 0x13, 0x1C), thyme.Theme.Colour("panel_fill"));
        Assert.AreEqual(8.0, thyme.Theme.Number("visible_rows"));
        LoadedTheme system = ThemeLoader.LoadBuiltIn("system.json");
        Assert.AreEqual("System", system.Theme.Name);
        Assert.IsInstanceOfType(system.Theme.Tokens["panel_fill"], typeof(ThemeValue.PlatformValue));
    }

    [TestMethod]
    public void EveryTokenOfTheSchemaHasARuleAndIsRead()
    {
        ThemeFormat format = ThemeFormat.Shared;
        Assert.AreEqual(16_384, format.MaximumFileBytes);
        Assert.AreEqual(31, format.TokenNames.Count);
        CollectionAssert.AreEquivalent(format.TokenNames.ToList(), format.TokenRules.Keys.ToList());
        CollectionAssert.AreEquivalent(format.TokenNames.ToList(), ThemeLoader.LoadBuiltIn("thyme.json").Theme.Tokens.Keys.ToList());
        Assert.AreEqual(ThemeValueKind.WholeNumber, format.TokenRules["glow_passes"].Kind);
        Assert.IsFalse(format.TokenRules["glow_radius"].AllowsSystem);
        Assert.IsTrue(format.TokenRules["corner_radius"].AllowsSystem);
        Assert.AreEqual(128, format.TokenRules["font_family"].MaximumLength);
    }

    [TestMethod]
    public void TheVisibleTextSetsAreThePatternsAndTheConfusablesAreBounded()
    {
        ThemeFormat format = ThemeFormat.Shared;
        Assert.AreEqual((0x0000, 0x001F), format.ForbiddenScalars[0]);
        Assert.AreEqual((0xE0000, 0xE0FFF), format.ForbiddenScalars[^1]);
        Assert.AreEqual(29, format.ForbiddenScalars.Count);
        CollectionAssert.AreEqual(
            new[] { (0x20, 0x20), (0xA0, 0xA0), (0x1680, 0x1680), (0x2000, 0x200A), (0x202F, 0x202F), (0x205F, 0x205F), (0x3000, 0x3000) },
            format.SpaceScalars.ToArray());
        Assert.IsTrue(format.Confusables.Count <= ThemeNameSkeleton.MaximumMappings);
        CollectionAssert.AreEqual(new[] { 0x72, 0x6E }, format.Confusables[0x6D]);
    }

    [TestMethod]
    public void EachFileRuleRefusesWithItsCategoryAndField()
    {
        List<(byte[] File, ThemeRefusalCategory Category, string? Field)> cases =
        [
            (Encoding.UTF8.GetBytes(new string(' ', 16_385)), ThemeRefusalCategory.FileTooLarge, null),
            ([0xEF, 0xBB, 0xBF, .. Thyme()], ThemeRefusalCategory.MalformedDocument, null),
            (Encoding.Unicode.GetBytes(Encoding.UTF8.GetString(Thyme())), ThemeRefusalCategory.MalformedDocument, null),
            ([.. Thyme()[..^1], 0xC3, 0x28, (byte)'}'], ThemeRefusalCategory.MalformedDocument, null),
            (Encoding.UTF8.GetBytes("[1]"), ThemeRefusalCategory.MalformedDocument, null),
            (Edited(theme => { theme["format_version"] = 2; theme["unknown"] = true; }), ThemeRefusalCategory.UnsupportedFormatVersion, "format_version"),
            (Edited(theme => theme["format_version"] = "1"), ThemeRefusalCategory.UnsupportedFormatVersion, "format_version"),
            (Encoding.UTF8.GetBytes("{\"format_version\":1,\"format\\u005fversion\":1}"), ThemeRefusalCategory.DuplicateField, "format_version"),
            (Edited(theme => theme.Remove("format_version")), ThemeRefusalCategory.MissingField, "format_version"),
            (DuplicatedToken(), ThemeRefusalCategory.DuplicateField, "tokens.dim_text"),
            (EscapedName(), ThemeRefusalCategory.UnknownField, "tokens.dim_text"),
            (Edited(theme => theme["colour"] = "#000000"), ThemeRefusalCategory.UnknownField, "colour"),
            (Edited(theme => theme["tokens"]!["glow_colour_2"] = "#000000"), ThemeRefusalCategory.UnknownField, "tokens.glow_colour_2"),
            (Edited(theme => theme["notes"]!["not_a_token"] = "note"), ThemeRefusalCategory.UnknownField, "notes.not_a_token"),
            (Edited(theme => theme["tokens"]!.AsObject().Remove("dim_text")), ThemeRefusalCategory.MissingField, "tokens.dim_text"),
            (Edited(theme => theme["tokens"]!["dim_text"] = "#12345"), ThemeRefusalCategory.MalformedValue, "tokens.dim_text"),
            (Edited(theme => theme["tokens"]!["glow_passes"] = 2.5), ThemeRefusalCategory.MalformedValue, "tokens.glow_passes"),
            (Edited(theme => theme["tokens"]!["glow_passes"] = 5), ThemeRefusalCategory.MalformedValue, "tokens.glow_passes"),
            (Edited(theme => theme["tokens"]!["glow_radius"] = "system"), ThemeRefusalCategory.MalformedValue, "tokens.glow_radius"),
            (Edited(theme => theme["name"] = "Th​yme two"), ThemeRefusalCategory.MalformedValue, "name"),
            (Edited(theme => theme["name"] = "   "), ThemeRefusalCategory.MalformedValue, "name"),
        ];
        foreach ((byte[] file, ThemeRefusalCategory category, string? field) in cases)
        {
            ThemeRefusal refusal = Assert.ThrowsException<ThemeRefusal>(() => ThemeLoader.Load(file), $"{category} {field}");
            Assert.AreEqual(category, refusal.Category, $"{field}: {refusal.Message}");
            Assert.AreEqual(field, refusal.Field, refusal.Message);
        }
    }

    [TestMethod]
    public void AWholeNumberMayBeWrittenWithAPointZero()
    {
        LoadedTheme loaded = ThemeLoader.Load(Edited(theme => theme["tokens"]!["glow_passes"] = 2.0));
        Assert.AreEqual(2.0, loaded.Theme.Number("glow_passes"));
    }

    [TestMethod]
    public void ARefusalNeverRepeatsALongOrUnusualName()
    {
        string longName = new('x', 200);
        ThemeRefusal refusal = Assert.ThrowsException<ThemeRefusal>(() => ThemeLoader.Load(Edited(theme => theme[longName] = 1)));
        Assert.AreEqual("(a name of 200 characters)", refusal.Field);
        Assert.IsFalse(refusal.Message.Contains(longName, StringComparison.Ordinal));
    }

    [TestMethod]
    public void AUserThemeCannotTakeABuiltInNameInAnySpelling()
    {
        foreach (string name in new[] { "Thyme", "thyme", "SYSTEM", "Th yme", "Ｔｈｙｍｅ", "Thymé", "Ѕystem", "Thyᴍe" })
        {
            ThemeRefusal refusal = Assert.ThrowsException<ThemeRefusal>(
                () => ThemeLoader.LoadUserTheme(Edited(theme => theme["name"] = name)), name);
            Assert.AreEqual(ThemeRefusalCategory.BuiltInName, refusal.Category, name);
        }

        Assert.AreEqual("Thyme two", ThemeLoader.LoadUserTheme(Edited(theme => theme["name"] = "Thyme two")).Theme.Name);
    }

    [TestMethod]
    public void AFileThatCannotBeReadIsRefusedAsUnreadable()
    {
        ThemeRefusal refusal = Assert.ThrowsException<ThemeRefusal>(
            () => ThemeLoader.LoadUserTheme(System.IO.Path.Combine(System.IO.Path.GetTempPath(), Guid.NewGuid().ToString("N"))));
        Assert.AreEqual(ThemeRefusalCategory.UnreadableFile, refusal.Category);
    }

    private static byte[] Thyme() => ThemeFormat.SharedFile("thyme.json");

    private static byte[] Edited(Action<JsonObject> edit)
    {
        JsonObject theme = JsonNode.Parse(Thyme())!.AsObject();
        edit(theme);
        return Encoding.UTF8.GetBytes(theme.ToJsonString());
    }

    private static byte[] DuplicatedToken()
    {
        string text = Encoding.UTF8.GetString(Thyme());
        return Encoding.UTF8.GetBytes(text.Replace("\"dim_text\": \"#d583d7\",", "\"dim_text\": \"#d583d7\", \"dim_text\": \"#000000\",", StringComparison.Ordinal));
    }

    private static byte[] EscapedName()
    {
        string text = Encoding.UTF8.GetString(Thyme());
        return Encoding.UTF8.GetBytes(text.Replace("\"dim_text\": \"#d583d7\"", "\"dim\\u005ftext\": \"#d583d7\"", StringComparison.Ordinal));
    }
}

[TestClass]
public sealed class ThemeContrastTests
{
    [TestMethod]
    public void TheRatioIsWcags()
    {
        ThemeColour black = new(0, 0, 0);
        ThemeColour white = new(255, 255, 255);
        Assert.AreEqual(21.0, ThemeContrast.Ratio(black, white), 1e-9);
        Assert.AreEqual(1.0, ThemeContrast.Ratio(white, white), 1e-9);
    }

    [TestMethod]
    public void ThymeMeetsEveryPairAndSystemIsSkippedUntilResolved()
    {
        ThemeContrastReport thyme = ThemeLoader.LoadBuiltIn("thyme.json").Contrast;
        Assert.AreEqual(ThemeContrast.Pairs.Count, thyme.Findings.Count);
        Assert.AreEqual(0, thyme.Warnings.Count, string.Join("; ", thyme.Warnings.Select(finding => finding.Description)));
        ThemeContrastReport system = ThemeLoader.LoadBuiltIn("system.json").Contrast;
        Assert.AreEqual(ThemeContrast.Pairs.Count, system.Skipped.Count);
    }

    [TestMethod]
    public void AShortfallIsWarnedWithBothTokensAndTheRatioCut()
    {
        byte[] file = Encoding.UTF8.GetBytes(
            Encoding.UTF8.GetString(ThemeFormat.SharedFile("thyme.json"))
                .Replace("\"dim_text\": \"#d583d7\"", "\"dim_text\": \"#3a3b44\"", StringComparison.Ordinal));
        ThemeContrastFinding warning = ThemeLoader.Load(file).Warnings.Single();
        Assert.AreEqual("dim_text", warning.Foreground);
        double ratio = ((ThemeContrastVerdict.Below)warning.Verdict).Ratio;
        string cut = (Math.Floor(ratio * 100) / 100).ToString("0.00", System.Globalization.CultureInfo.InvariantCulture);
        Assert.AreEqual($"dim_text on panel_fill is {cut}:1, below 4.5:1 for normal text", warning.Description);
    }

    [TestMethod]
    public void TextDrawnOnlyLargeNeedsThreeToOne()
    {
        Theme theme = ThemeLoader.LoadBuiltIn("thyme.json").Theme;
        Dictionary<string, ThemeValue> tokens = new(theme.Tokens)
        {
            ["detail_font_size"] = new ThemeValue.Number(24),
            ["query_font_size"] = new ThemeValue.Number(30),
        };
        ThemeContrastReport report = ThemeContrast.Check(theme with { Tokens = tokens });
        Assert.AreEqual(ThemeContrastRequirement.LargeText, report.Findings.Single(finding => finding.Foreground == "dim_text").Requirement);
        Assert.AreEqual(ThemeContrastRequirement.NormalText, report.Findings.Single(finding => finding.Foreground == "primary_text").Requirement);
        Assert.AreEqual(ThemeContrastRequirement.NonText, report.Findings.Single(finding => finding.Foreground == "outline_colour").Requirement);
    }

    [TestMethod]
    public void ThePairsAreTheReadmesTable()
    {
        List<ThemeContrastPair> table = [];
        foreach (string row in Repository.Text("shared/theme/README.md").Split('\n')
            .SkipWhile(line => !line.StartsWith("| Foreground |", StringComparison.Ordinal))
            .Skip(2)
            .TakeWhile(line => line.StartsWith('|')))
        {
            string[] cells = row.Split('|').Select(cell => cell.Trim()).ToArray();
            string[] sizes = cells[3].Split(',', StringSplitOptions.RemoveEmptyEntries | StringSplitOptions.TrimEntries)
                .Select(size => size.Trim('`'))
                .ToArray();
            table.Add(new ThemeContrastPair(cells[1].Trim('`'), cells[2].Trim('`'), sizes));
        }

        CollectionAssert.AreEqual(table, ThemeContrast.Pairs.ToList());
    }
}
