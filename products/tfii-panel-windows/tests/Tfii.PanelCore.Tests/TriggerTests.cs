using System.Collections.Generic;
using System.Linq;
using Microsoft.VisualStudio.TestTools.UnitTesting;
using Tfii.PanelCore.Triggers;

namespace Tfii.PanelCore.Tests;

[TestClass]
public sealed class DoubleTapDetectorTests
{
    private const uint LeftShiftKey = 0xA0;
    private const uint RightAltKey = 0xA5;
    private const uint LetterA = 0x41;

    [TestMethod]
    public void TwoQuickTapsOfRightShiftSummonOnTheSecondRelease()
    {
        DoubleTapDetector detector = new(DoubleTapInterval.Standard);
        Assert.IsFalse(detector.Observe(RightShift(press: true, 0)));
        Assert.IsFalse(detector.Observe(RightShift(press: false, 60)));
        Assert.IsFalse(detector.Observe(RightShift(press: true, 150)));
        Assert.IsTrue(detector.Observe(RightShift(press: false, 210)));
    }

    [TestMethod]
    public void OnlyRightShiftCounts()
    {
        DoubleTapDetector detector = new(DoubleTapInterval.Standard);
        bool summoned = Taps(detector, LeftShiftKey).Any(decision => decision);
        Assert.IsFalse(summoned);
    }

    [TestMethod]
    public void TheLeftControlWindowsSendsWithAltGrNeverResetsTheDetector()
    {
        foreach (HookKeyEvent synthetic in new[]
        {
            new HookKeyEvent(DoubleTapDetector.LeftControlKey, 0x1D, IsPress: true, IsInjected: true, 100),
            new HookKeyEvent(DoubleTapDetector.LeftControlKey, DoubleTapDetector.AltGrLeftControlScanCode, IsPress: true, IsInjected: false, 100),
        })
        {
            DoubleTapDetector detector = new(DoubleTapInterval.Standard);
            detector.Observe(RightShift(press: true, 0));
            detector.Observe(RightShift(press: false, 60));
            Assert.IsFalse(detector.Observe(synthetic));
            Assert.IsFalse(detector.Observe(synthetic with { IsPress = false, Milliseconds = 110 }));
            detector.Observe(RightShift(press: true, 150));
            Assert.IsTrue(detector.Observe(RightShift(press: false, 210)), $"{synthetic}");
        }
    }

    [TestMethod]
    public void ALeftControlTheUserPressesResetsTheDetector()
    {
        DoubleTapDetector detector = new(DoubleTapInterval.Standard);
        detector.Observe(RightShift(press: true, 0));
        detector.Observe(RightShift(press: false, 60));
        detector.Observe(new HookKeyEvent(DoubleTapDetector.LeftControlKey, 0x1D, IsPress: true, IsInjected: false, 100));
        detector.Observe(new HookKeyEvent(DoubleTapDetector.LeftControlKey, 0x1D, IsPress: false, IsInjected: false, 110));
        detector.Observe(RightShift(press: true, 150));
        Assert.IsFalse(detector.Observe(RightShift(press: false, 210)));
    }

    [TestMethod]
    public void AnyOtherKeyBetweenTheTapsResetsTheDetector()
    {
        foreach (uint otherKey in new[] { LetterA, RightAltKey, LeftShiftKey })
        {
            DoubleTapDetector detector = new(DoubleTapInterval.Standard);
            detector.Observe(RightShift(press: true, 0));
            detector.Observe(RightShift(press: false, 60));
            detector.Observe(Key(otherKey, press: true, 90));
            detector.Observe(Key(otherKey, press: false, 100));
            detector.Observe(RightShift(press: true, 150));
            Assert.IsFalse(detector.Observe(RightShift(press: false, 210)));
        }
    }

    [TestMethod]
    public void AKeyHeldThroughTheTapsStopsThem()
    {
        DoubleTapDetector detector = new(DoubleTapInterval.Standard);
        detector.Observe(Key(LetterA, press: true, 0));
        bool summoned = Taps(detector, DoubleTapDetector.RightShiftKey, startAt: 10).Any(decision => decision);
        Assert.IsFalse(summoned);
    }

    [TestMethod]
    public void TheIntervalBoundsTheSecondPressAndEachHold()
    {
        DoubleTapDetector slowSecondPress = new(DoubleTapInterval.Standard);
        slowSecondPress.Observe(RightShift(press: true, 0));
        slowSecondPress.Observe(RightShift(press: false, 60));
        slowSecondPress.Observe(RightShift(press: true, 351));
        Assert.IsFalse(slowSecondPress.Observe(RightShift(press: false, 400)));

        DoubleTapDetector longHold = new(DoubleTapInterval.Standard);
        longHold.Observe(RightShift(press: true, 0));
        Assert.IsFalse(longHold.Observe(RightShift(press: false, 351)));
        longHold.Observe(RightShift(press: true, 400));
        Assert.IsFalse(longHold.Observe(RightShift(press: false, 450)));

        DoubleTapDetector atTheBound = new(DoubleTapInterval.Standard);
        atTheBound.Observe(RightShift(press: true, 0));
        atTheBound.Observe(RightShift(press: false, 100));
        atTheBound.Observe(RightShift(press: true, 350));
        Assert.IsTrue(atTheBound.Observe(RightShift(press: false, 700)));
    }

    [TestMethod]
    public void TheSecondPressHeldPastTheIntervalSummonsNothing()
    {
        DoubleTapDetector heldOneMillisecondTooLong = new(DoubleTapInterval.Standard);
        heldOneMillisecondTooLong.Observe(RightShift(press: true, 0));
        heldOneMillisecondTooLong.Observe(RightShift(press: false, 60));
        heldOneMillisecondTooLong.Observe(RightShift(press: true, 150));
        Assert.IsFalse(heldOneMillisecondTooLong.Observe(RightShift(press: false, 501)));

        DoubleTapDetector heldForASecond = new(DoubleTapInterval.Standard);
        heldForASecond.Observe(RightShift(press: true, 0));
        heldForASecond.Observe(RightShift(press: false, 60));
        heldForASecond.Observe(RightShift(press: true, 150));
        Assert.IsFalse(heldForASecond.Observe(RightShift(press: false, 1150)));
    }

    [TestMethod]
    public void ARepeatedPressWhileHeldIsTheSamePress()
    {
        DoubleTapDetector detector = new(DoubleTapInterval.Standard);
        detector.Observe(RightShift(press: true, 0));
        detector.Observe(RightShift(press: true, 30));
        detector.Observe(RightShift(press: false, 60));
        detector.Observe(RightShift(press: true, 150));
        detector.Observe(RightShift(press: true, 180));
        Assert.IsTrue(detector.Observe(RightShift(press: false, 210)));
    }

    [TestMethod]
    public void TimeRunningBackwardsStartsAgain()
    {
        DoubleTapDetector detector = new(DoubleTapInterval.Standard);
        detector.Observe(RightShift(press: true, 1000));
        detector.Observe(RightShift(press: false, 1060));
        detector.Observe(RightShift(press: true, 10));
        Assert.IsFalse(detector.Observe(RightShift(press: false, 60)));
    }

    [TestMethod]
    public void TheIntervalIsRefusedOutsideItsRangeNeverClamped()
    {
        Assert.AreEqual(350, DoubleTapInterval.Standard.Milliseconds);
        Assert.AreEqual(100, new DoubleTapInterval(100).Milliseconds);
        Assert.AreEqual(1000, new DoubleTapInterval(1000).Milliseconds);
        Assert.ThrowsException<System.ArgumentOutOfRangeException>(() => new DoubleTapInterval(99));
        Assert.ThrowsException<System.ArgumentOutOfRangeException>(() => new DoubleTapInterval(1001));
    }

    private static HookKeyEvent RightShift(bool press, long milliseconds) =>
        Key(DoubleTapDetector.RightShiftKey, press, milliseconds);

    private static HookKeyEvent Key(uint virtualKey, bool press, long milliseconds) =>
        new(virtualKey, 0x36, press, IsInjected: false, milliseconds);

    private static List<bool> Taps(DoubleTapDetector detector, uint virtualKey, long startAt = 0) =>
    [
        detector.Observe(Key(virtualKey, press: true, startAt)),
        detector.Observe(Key(virtualKey, press: false, startAt + 60)),
        detector.Observe(Key(virtualKey, press: true, startAt + 150)),
        detector.Observe(Key(virtualKey, press: false, startAt + 210)),
    ];
}

[TestClass]
public sealed class SummonTriggerTests
{
    [TestMethod]
    public void TheDefaultIsControlAltSpace()
    {
        Assert.AreEqual("control+alt+space", SummonTrigger.Standard.ConfigurationText);
        SummonTrigger.Chord chord = (SummonTrigger.Chord)SummonTrigger.Standard;
        Assert.AreEqual(0x0003u, chord.KeyChord.HotKeyModifierFlags);
        Assert.AreEqual(0x20u, chord.KeyChord.Key.VirtualKey);
    }

    [TestMethod]
    public void ConfigurationTextIsReadCaseFoldedAndWrittenInOneForm()
    {
        Assert.AreEqual("control+alt+space", SummonTrigger.Parse("  Alt + CONTROL+space ").ConfigurationText);
        Assert.AreEqual("control+shift+windows+f12", SummonTrigger.Parse("windows+shift+control+F12").ConfigurationText);
        Assert.AreEqual("double right-shift", SummonTrigger.Parse("Double  Right-Shift").ConfigurationText);
        Assert.AreEqual(SummonTrigger.Standard, SummonTrigger.Parse("control+alt+space"));
    }

    [TestMethod]
    public void RightShiftIsTheOnlyDoubleTapOffered()
    {
        foreach (string text in new[] { "double left-shift", "double right-control", "double left-alt", "double right-windows" })
        {
            Assert.AreEqual(SummonTriggerRefusalCategory.DoubleTapNotOffered, Refusal(text).Category, text);
        }

        StringAssert.Contains(Refusal("double shift").Explanation, "double right-shift");
        StringAssert.Contains(Refusal("double control").Explanation, "not offered");
    }

    [TestMethod]
    public void EachMalformedTriggerIsRefusedWithItsCategory()
    {
        Dictionary<string, SummonTriggerRefusalCategory> expected = new()
        {
            [""] = SummonTriggerRefusalCategory.Empty,
            ["   "] = SummonTriggerRefusalCategory.Empty,
            [new string('a', 65)] = SummonTriggerRefusalCategory.TooLong,
            ["control+\talt+space"] = SummonTriggerRefusalCategory.DisallowedWhiteSpace,
            ["control +space"] = SummonTriggerRefusalCategory.DisallowedWhiteSpace,
            ["double"] = SummonTriggerRefusalCategory.MalformedDoubleTap,
            ["double right-shift twice"] = SummonTriggerRefusalCategory.MalformedDoubleTap,
            ["right-shift"] = SummonTriggerRefusalCategory.MalformedDoubleTap,
            ["double hyper"] = SummonTriggerRefusalCategory.UnknownName,
            ["control++space"] = SummonTriggerRefusalCategory.MalformedChord,
            ["left-control+space"] = SummonTriggerRefusalCategory.MalformedChord,
            ["control+control+space"] = SummonTriggerRefusalCategory.MalformedChord,
            ["control+alt"] = SummonTriggerRefusalCategory.MalformedChord,
            ["control+a+b"] = SummonTriggerRefusalCategory.MalformedChord,
            ["control+hyper"] = SummonTriggerRefusalCategory.UnknownName,
            ["space"] = SummonTriggerRefusalCategory.ChordWithoutModifier,
            ["shift+a"] = SummonTriggerRefusalCategory.ShiftOnlyCharacterChord,
            ["shift+space"] = SummonTriggerRefusalCategory.ShiftOnlyCharacterChord,
        };
        foreach ((string text, SummonTriggerRefusalCategory category) in expected)
        {
            Assert.AreEqual(category, Refusal(text).Category, text);
        }

        Assert.AreEqual("shift+f5", SummonTrigger.Parse("shift+f5").ConfigurationText);
    }

    [TestMethod]
    public void ARefusalRepeatsOnlyPrintableAsciiNames()
    {
        StringAssert.Contains(Refusal("control+hyper").Explanation, "hyper");
        string explanation = Refusal("control+‮space").Explanation;
        Assert.IsFalse(explanation.Contains('‮', System.StringComparison.Ordinal));
        StringAssert.Contains(explanation, "A name of 6 characters");
    }

    private static SummonTriggerRefusal Refusal(string text) =>
        Assert.ThrowsException<SummonTriggerRefusal>(() => SummonTrigger.Parse(text));
}

[TestClass]
public sealed class TriggerClashTableTests
{
    [TestMethod]
    public void TheDefaultWarnsThatAltGrAndSpaceAlsoSummons()
    {
        SummonTriggerConfiguration configuration = SummonTriggerConfiguration.Parse("control+alt+space");
        Assert.AreEqual(1, configuration.Warnings.Count);
        StringAssert.Contains(configuration.Warnings[0], "AltGr");
        StringAssert.Contains(configuration.Warnings[0], "control+alt+space");
    }

    [TestMethod]
    public void SectionThirteensClashesAreWarnedAndAccepted()
    {
        Dictionary<string, string> boundBy = new()
        {
            ["alt+space"] = "window menu",
            ["control+space"] = "input method",
            ["control+shift+space"] = "taken from every application",
            ["double right-shift"] = "JetBrains",
        };
        foreach ((string text, string named) in boundBy)
        {
            SummonTriggerConfiguration configuration = SummonTriggerConfiguration.Parse(text);
            Assert.AreEqual(1, configuration.Warnings.Count, text);
            StringAssert.Contains(configuration.Warnings[0], named, text);
            StringAssert.Contains(configuration.Warnings[0], "It is accepted", text);
        }
    }

    [TestMethod]
    public void AChordNothingBindsHasNoWarning()
    {
        Assert.AreEqual(0, SummonTriggerConfiguration.Parse("control+alt+k").Warnings.Count);
    }

    [TestMethod]
    public void AWarningIsShownOnceForTheSameTrigger()
    {
        SummonTriggerConfiguration configuration = SummonTriggerConfiguration.Parse("alt+space");
        Assert.AreEqual(1, configuration.WarningsToShow(null).Count);
        Assert.AreEqual(1, configuration.WarningsToShow("control+alt+space").Count);
        Assert.AreEqual(0, configuration.WarningsToShow("alt+space").Count);
    }

    [TestMethod]
    public void EveryEntryNamesItsSource()
    {
        foreach (TriggerClash entry in TriggerClashTable.Entries)
        {
            StringAssert.Contains(entry.Source, "section 13");
        }
    }
}

[TestClass]
public sealed class HotKeyRegistrationTests
{
    [TestMethod]
    public void TheChordIsRegisteredWithItsFlagsAndNoRepeat()
    {
        RecordingRegistrar registrar = new(0);
        HotKeyRegistrationResult result = SummonHotKey.Register(registrar, Chord("control+alt+space"));
        Assert.IsTrue(result is HotKeyRegistrationResult.Registered);
        Assert.AreEqual((SummonHotKey.Identifier, 0x4003u, 0x20u), registrar.Calls.Single());
    }

    [TestMethod]
    public void AChordAlreadyRegisteredIsReportedByNameAndNoOtherIsRegistered()
    {
        RecordingRegistrar registrar = new(SummonHotKey.HotKeyAlreadyRegistered);
        HotKeyRegistrationResult result = SummonHotKey.Register(registrar, Chord("windows+space"));
        HotKeyRegistrationResult.AlreadyRegistered refused = (HotKeyRegistrationResult.AlreadyRegistered)result;
        Assert.AreEqual("windows+space", refused.ChordText);
        StringAssert.Contains(refused.Explanation, "windows+space");
        Assert.AreEqual(1, registrar.Calls.Count);
    }

    [TestMethod]
    public void AnotherFailureIsReportedWithItsError()
    {
        RecordingRegistrar registrar = new(5);
        HotKeyRegistrationResult.Failed failed = (HotKeyRegistrationResult.Failed)SummonHotKey.Register(registrar, Chord("control+alt+k"));
        StringAssert.Contains(failed.Explanation, "control+alt+k");
        StringAssert.Contains(failed.Explanation, "error 5");
        Assert.AreEqual(1, registrar.Calls.Count);
    }

    private static KeyChord Chord(string text) => ((SummonTrigger.Chord)SummonTrigger.Parse(text)).KeyChord;

    private sealed class RecordingRegistrar(int answer) : IHotKeyRegistrar
    {
        public List<(int Identifier, uint Modifiers, uint VirtualKey)> Calls { get; } = [];

        public int Register(int hotKeyIdentifier, uint modifierFlags, uint virtualKey)
        {
            Calls.Add((hotKeyIdentifier, modifierFlags, virtualKey));
            return answer;
        }

        public void Unregister(int hotKeyIdentifier)
        {
        }
    }
}
