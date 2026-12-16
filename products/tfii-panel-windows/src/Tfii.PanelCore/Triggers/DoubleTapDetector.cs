// The double tap of Right Shift as a pure state machine (section 13), fed
// the events a low level keyboard hook (WH_KEYBOARD_LL) sees, so its timing
// rules are tested without a keyboard. It follows the macOS panel's
// DoubleTapDetector.swift: two presses and releases within the interval,
// counted from the first press to the second and bounding how long each is
// held, with no other key pressed or held at any point between, and the
// summon on the second release. Two things are Windows' own: Right Shift is
// the only modifier, and the Left Control press Windows itself sends with
// each AltGr press (injected, or scan code 0x21D) is not a key the user
// pressed, so it never resets the detector.

using System;
using System.Collections.Generic;
using System.Globalization;

namespace Tfii.PanelCore.Triggers;

/// <summary>One key event as the low level hook reports it.</summary>
/// <param name="VirtualKey">KBDLLHOOKSTRUCT.vkCode.</param>
/// <param name="ScanCode">KBDLLHOOKSTRUCT.scanCode, with 0x200 added for an extended key, as Windows writes AltGr's Left Control.</param>
/// <param name="IsPress">A key down; false for a key up.</param>
/// <param name="IsInjected">LLKHF_INJECTED was set.</param>
/// <param name="Milliseconds">KBDLLHOOKSTRUCT.time.</param>
public readonly record struct HookKeyEvent(
    uint VirtualKey,
    uint ScanCode,
    bool IsPress,
    bool IsInjected,
    long Milliseconds);

/// <summary>The double tap interval, 350 milliseconds by default, from 100 to 1000 inclusive.</summary>
public sealed record DoubleTapInterval
{
    public const int MinimumMilliseconds = 100;
    public const int MaximumMilliseconds = 1000;

    /// <exception cref="ArgumentOutOfRangeException">Outside the range; a value is refused, never clamped.</exception>
    public DoubleTapInterval(int milliseconds)
    {
        if (milliseconds is < MinimumMilliseconds or > MaximumMilliseconds)
        {
            throw new ArgumentOutOfRangeException(
                nameof(milliseconds),
                string.Create(
                    CultureInfo.InvariantCulture,
                    $"A double tap interval of {milliseconds} milliseconds is outside the allowed range, {MinimumMilliseconds} to {MaximumMilliseconds} milliseconds."));
        }

        Milliseconds = milliseconds;
    }

    public static DoubleTapInterval Standard { get; } = new(350);

    public int Milliseconds { get; }
}

/// <summary>Watches for two taps of Right Shift.</summary>
public sealed class DoubleTapDetector
{
    /// <summary>VK_RSHIFT.</summary>
    public const uint RightShiftKey = 0xA1;

    /// <summary>VK_LCONTROL.</summary>
    public const uint LeftControlKey = 0xA2;

    /// <summary>The scan code Windows gives the Left Control it sends with AltGr.</summary>
    public const uint AltGrLeftControlScanCode = 0x21D;

    private readonly HashSet<uint> otherKeysDown = [];
    private Progress progress = Progress.Waiting;
    private long startedAt;
    private long? latestEventAt;
    private bool rightShiftDown;

    public DoubleTapDetector(DoubleTapInterval interval)
    {
        ArgumentNullException.ThrowIfNull(interval);
        Interval = interval;
    }

    private enum Progress
    {
        Waiting,
        FirstHeld,
        FirstReleased,
        SecondHeld,
    }

    public DoubleTapInterval Interval { get; }

    /// <summary>Whether the event is the Left Control Windows sends with AltGr.</summary>
    public static bool IsAltGrLeftControl(HookKeyEvent keyEvent)
    {
        return keyEvent.VirtualKey == LeftControlKey
            && (keyEvent.IsInjected || keyEvent.ScanCode == AltGrLeftControlScanCode);
    }

    /// <summary>Takes one event; true when it completes a double tap.</summary>
    public bool Observe(HookKeyEvent keyEvent)
    {
        if (IsAltGrLeftControl(keyEvent))
        {
            return false;
        }

        if (latestEventAt is long latest && keyEvent.Milliseconds < latest)
        {
            progress = Progress.Waiting;
        }

        latestEventAt = keyEvent.Milliseconds;
        if (keyEvent.VirtualKey != RightShiftKey)
        {
            if (keyEvent.IsPress)
            {
                otherKeysDown.Add(keyEvent.VirtualKey);
            }
            else
            {
                otherKeysDown.Remove(keyEvent.VirtualKey);
            }

            progress = Progress.Waiting;
            return false;
        }

        if (keyEvent.IsPress)
        {
            // A key held down repeats its press; only the first counts.
            if (rightShiftDown)
            {
                return false;
            }

            rightShiftDown = true;
            if (otherKeysDown.Count > 0)
            {
                progress = Progress.Waiting;
                return false;
            }

            AfterPress(keyEvent.Milliseconds);
            return false;
        }

        rightShiftDown = false;
        if (otherKeysDown.Count > 0)
        {
            progress = Progress.Waiting;
            return false;
        }

        return AfterRelease(keyEvent.Milliseconds);
    }

    /// <summary>Forgets everything, as after the hook is reinstalled.</summary>
    public void Reset()
    {
        progress = Progress.Waiting;
        latestEventAt = null;
        rightShiftDown = false;
        otherKeysDown.Clear();
    }

    private void AfterPress(long pressedAt)
    {
        if (progress == Progress.FirstReleased && IsWithinInterval(startedAt, pressedAt))
        {
            progress = Progress.SecondHeld;
            startedAt = pressedAt;
            return;
        }

        progress = Progress.FirstHeld;
        startedAt = pressedAt;
    }

    private bool AfterRelease(long releasedAt)
    {
        switch (progress)
        {
            case Progress.FirstHeld when IsWithinInterval(startedAt, releasedAt):
                progress = Progress.FirstReleased;
                return false;
            case Progress.SecondHeld when IsWithinInterval(startedAt, releasedAt):
                progress = Progress.Waiting;
                return true;
            default:
                progress = Progress.Waiting;
                return false;
        }
    }

    private bool IsWithinInterval(long start, long end)
    {
        return end >= start && end - start <= Interval.Milliseconds;
    }
}
