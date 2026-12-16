using System;
using System.Globalization;
using System.Linq;
using System.Text.RegularExpressions;
using Microsoft.VisualStudio.TestTools.UnitTesting;
using Tfii.PanelCore.Daemon;
using Tfii.PanelCore.Themes;
using Tfii.PanelCore.Triggers;
using Tfii.PanelTestSupport;

namespace Tfii.PanelCore.Tests;

/// <summary>
/// The values the Windows panel copies from the macOS panel and from
/// shared/theme, checked against where they are stated, so neither changes
/// alone (datum 0.7).
/// </summary>
[TestClass]
public sealed class CopiedValueTests
{
    [TestMethod]
    public void TheDoubleTapIntervalAndItsRangeAreTheMacOsPanels()
    {
        string source = Repository.Text("products/tfii-panel/Sources/TfiiPanelCore/DoubleTapInterval.swift");
        StringAssert.Contains(
            source,
            Invariant($"public static let configurableMilliseconds: ClosedRange<Int> = {DoubleTapInterval.MinimumMilliseconds}...{DoubleTapInterval.MaximumMilliseconds}"));
        StringAssert.Contains(
            source,
            Invariant($"public static let standard = DoubleTapInterval(checkedMilliseconds: {DoubleTapInterval.Standard.Milliseconds})"));
    }

    [TestMethod]
    public void TheClientNameIsTheMacOsPanels()
    {
        StringAssert.Contains(
            Repository.Text("products/tfii-panel/Sources/TfiiPanelInterface/PanelApplication.swift"),
            "ClientName(\"" + DaemonContract.ClientName + "\")");
    }

    [TestMethod]
    public void TheContrastThresholdsAreTheThemeReadmes()
    {
        string readme = Repository.Text("shared/theme/README.md");
        StringAssert.Contains(
            readme,
            Invariant($"A text pair needs {ThemeContrast.MinimumRatio(ThemeContrastRequirement.NormalText)}:1, or {ThemeContrast.MinimumRatio(ThemeContrastRequirement.LargeText)}:1 when every size it is drawn at is large text."));
        StringAssert.Contains(readme, Invariant($"Large text is {ThemeContrast.LargeTextMinimumSize} units or more"));

        // Each non text row states its own ratio.
        string nonText = Invariant($"non text, {ThemeContrast.MinimumRatio(ThemeContrastRequirement.NonText)}:1");
        Assert.AreEqual(
            ThemeContrast.Pairs.Count(pair => pair.TextSizes.Count == 0),
            Regex.Matches(readme, @"^\|.*\| " + Regex.Escape(nonText) + @" \|\r?$", RegexOptions.Multiline).Count);
    }

    [TestMethod]
    public void TheContrastPairsAreTheThemeReadmes()
    {
        MatchCollection rows = Regex.Matches(
            Repository.Text("shared/theme/README.md"),
            @"^\| `(?<foreground>\w+)` \| `(?<background>\w+)` \| (?<sizes>[^|]*)\| (?:text|non text, [\d.]+:1) \|\r?$",
            RegexOptions.Multiline);
        string[] stated = rows
            .Select(row => row.Groups["foreground"].Value + " on " + row.Groups["background"].Value + " at "
                + string.Join(",", Regex.Matches(row.Groups["sizes"].Value, @"`(\w+)`").Select(size => size.Groups[1].Value)))
            .ToArray();
        string[] copied = ThemeContrast.Pairs
            .Select(pair => pair.Foreground + " on " + pair.Background + " at " + string.Join(",", pair.TextSizes))
            .ToArray();
        CollectionAssert.AreEqual(stated, copied);
    }

    private static string Invariant(FormattableString text) => text.ToString(CultureInfo.InvariantCulture);
}
