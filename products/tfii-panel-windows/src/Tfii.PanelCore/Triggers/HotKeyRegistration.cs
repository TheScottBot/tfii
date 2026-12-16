// Registering the summon chord (section 13): a chord another program, or
// the system, already holds is refused by RegisterHotKey with
// ERROR_HOTKEY_ALREADY_REGISTERED (1409). The panel reports that plainly,
// naming the chord, and never registers another chord in its place.

using System;
using System.Globalization;

namespace Tfii.PanelCore.Triggers;

/// <summary>
/// The system hot key calls, so registration is tested with a double. The
/// real one is RegisterHotKey and UnregisterHotKey on the panel's thread.
/// </summary>
public interface IHotKeyRegistrar
{
    /// <summary>Registers the chord; gives 0, or the Win32 error RegisterHotKey reported.</summary>
    int Register(int hotKeyIdentifier, uint modifierFlags, uint virtualKey);

    void Unregister(int hotKeyIdentifier);
}

/// <summary>What registering the chord came to.</summary>
public abstract record HotKeyRegistrationResult
{
    private HotKeyRegistrationResult()
    {
    }

    public sealed record Registered(int HotKeyIdentifier) : HotKeyRegistrationResult;

    /// <summary>Another program or the system holds the chord.</summary>
    public sealed record AlreadyRegistered(string ChordText) : HotKeyRegistrationResult
    {
        public string Explanation =>
            $"The summon chord {ChordText} could not be registered: another program or Windows itself already uses it. Choose another chord in settings.";
    }

    /// <summary>Registration failed for another reason.</summary>
    public sealed record Failed(string ChordText, int SystemErrorCode) : HotKeyRegistrationResult
    {
        public string Explanation => string.Create(
            CultureInfo.InvariantCulture,
            $"The summon chord {ChordText} could not be registered (Windows error {SystemErrorCode}).");
    }
}

/// <summary>Registers the one summon chord.</summary>
public static class SummonHotKey
{
    /// <summary>The hot key identifier the panel registers its chord under.</summary>
    public const int Identifier = 1;

    /// <summary>ERROR_HOTKEY_ALREADY_REGISTERED.</summary>
    public const int HotKeyAlreadyRegistered = 1409;

    /// <summary>MOD_NOREPEAT: holding the chord summons once, not once per repeat.</summary>
    public const uint NoRepeat = 0x4000;

    /// <summary>
    /// Registers the chord once. A refusal is reported naming the chord; no
    /// other chord is tried.
    /// </summary>
    public static HotKeyRegistrationResult Register(IHotKeyRegistrar registrar, KeyChord chord)
    {
        ArgumentNullException.ThrowIfNull(registrar);
        ArgumentNullException.ThrowIfNull(chord);
        string chordText = new SummonTrigger.Chord(chord).ConfigurationText;
        int systemErrorCode = registrar.Register(Identifier, chord.HotKeyModifierFlags | NoRepeat, chord.Key.VirtualKey);
        return systemErrorCode switch
        {
            0 => new HotKeyRegistrationResult.Registered(Identifier),
            HotKeyAlreadyRegistered => new HotKeyRegistrationResult.AlreadyRegistered(chordText),
            _ => new HotKeyRegistrationResult.Failed(chordText, systemErrorCode),
        };
    }
}
