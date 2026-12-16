using System;
using System.Collections.Generic;

namespace Tfii.PanelCore.Triggers;

/// <summary>
/// A modifier as a chord names it, either side alike, since RegisterHotKey
/// cannot tell left from right. Declared in the order a chord is written.
/// </summary>
public enum ModifierFamily
{
    Control,
    Alt,
    Shift,
    Windows,
}

/// <summary>The names and RegisterHotKey flags of the modifier families.</summary>
public static class ModifierFamilies
{
    /// <summary>Every family, in the order a chord is written.</summary>
    public static IReadOnlyList<ModifierFamily> InChordOrder { get; } =
        [ModifierFamily.Control, ModifierFamily.Alt, ModifierFamily.Shift, ModifierFamily.Windows];

    /// <summary>The family's name in configuration text.</summary>
    public static string Name(this ModifierFamily family)
    {
        return family switch
        {
            ModifierFamily.Control => "control",
            ModifierFamily.Alt => "alt",
            ModifierFamily.Shift => "shift",
            ModifierFamily.Windows => "windows",
            _ => throw new ArgumentOutOfRangeException(nameof(family)),
        };
    }

    /// <summary>The family of that name, or null.</summary>
    public static ModifierFamily? Named(string name)
    {
        foreach (ModifierFamily family in InChordOrder)
        {
            if (string.Equals(family.Name(), name, StringComparison.Ordinal))
            {
                return family;
            }
        }

        return null;
    }

    /// <summary>
    /// The family's RegisterHotKey flag: MOD_CONTROL, MOD_ALT, MOD_SHIFT or
    /// MOD_WIN.
    /// </summary>
    public static uint HotKeyFlag(this ModifierFamily family)
    {
        return family switch
        {
            ModifierFamily.Alt => 0x0001,
            ModifierFamily.Control => 0x0002,
            ModifierFamily.Shift => 0x0004,
            ModifierFamily.Windows => 0x0008,
            _ => throw new ArgumentOutOfRangeException(nameof(family)),
        };
    }
}

/// <summary>
/// A modifier with its side, as a double tap names it. Windows offers one
/// alone for the double tap: Right Shift (section 13, WD18).
/// </summary>
public enum SidedModifier
{
    LeftShift,
    RightShift,
    LeftControl,
    RightControl,
    LeftAlt,
    RightAlt,
    LeftWindows,
    RightWindows,
}

/// <summary>The names of the sided modifiers.</summary>
public static class SidedModifiers
{
    public static IReadOnlyList<SidedModifier> All { get; } = Enum.GetValues<SidedModifier>();

    public static string Name(this SidedModifier modifier)
    {
        return modifier switch
        {
            SidedModifier.LeftShift => "left-shift",
            SidedModifier.RightShift => "right-shift",
            SidedModifier.LeftControl => "left-control",
            SidedModifier.RightControl => "right-control",
            SidedModifier.LeftAlt => "left-alt",
            SidedModifier.RightAlt => "right-alt",
            SidedModifier.LeftWindows => "left-windows",
            SidedModifier.RightWindows => "right-windows",
            _ => throw new ArgumentOutOfRangeException(nameof(modifier)),
        };
    }

    public static ModifierFamily Family(this SidedModifier modifier)
    {
        return modifier switch
        {
            SidedModifier.LeftShift or SidedModifier.RightShift => ModifierFamily.Shift,
            SidedModifier.LeftControl or SidedModifier.RightControl => ModifierFamily.Control,
            SidedModifier.LeftAlt or SidedModifier.RightAlt => ModifierFamily.Alt,
            SidedModifier.LeftWindows or SidedModifier.RightWindows => ModifierFamily.Windows,
            _ => throw new ArgumentOutOfRangeException(nameof(modifier)),
        };
    }

    public static SidedModifier? Named(string name)
    {
        foreach (SidedModifier modifier in All)
        {
            if (string.Equals(modifier.Name(), name, StringComparison.Ordinal))
            {
                return modifier;
            }
        }

        return null;
    }
}
