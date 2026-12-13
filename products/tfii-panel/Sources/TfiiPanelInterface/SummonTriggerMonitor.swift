// The summon trigger on macOS (section 13, WD9). A double tap is seen by
// passive NSEvent monitors, which need only Accessibility (experiment 7)
// and never consume a key; a chord is a Carbon system hot key, which needs
// no permission (experiment 8). An event tap is never used, since it needs
// Input Monitoring (WR15).

import AppKit
import ApplicationServices
import Carbon.HIToolbox
import TfiiPanelCore
import TfiiPanelModel

/// A registered chord, unregistered when released.
@MainActor
public final class ChordHotKey {
  /// The four character signature Carbon files the hot key under: "tfii".
  private static let signature: OSType = 0x7466_6969

  private var hotKeyReference: EventHotKeyRef?
  private var handlerReference: EventHandlerRef?
  private let onPressed: () -> Void

  /// Carbon's modifier bits and virtual key code for a chord.
  public static func carbonRegistration(for chord: KeyChord) -> (modifiers: UInt32, keyCode: UInt32)
  {
    var modifiers = 0
    for family in chord.modifiers {
      switch family {
      case .control: modifiers |= controlKey
      case .option: modifiers |= optionKey
      case .shift: modifiers |= shiftKey
      case .command: modifiers |= cmdKey
      }
    }
    return (UInt32(modifiers), UInt32(chord.key.macOSVirtualKeyCode))
  }

  /// Registers the chord, or throws the explanation to show, naming it.
  public init(chord: KeyChord, configurationText: String, onPressed: @escaping () -> Void)
    throws(TriggerRegistrationFailure)
  {
    self.onPressed = onPressed
    let (modifiers, keyCode) = Self.carbonRegistration(for: chord)
    var eventType = EventTypeSpec(
      eventClass: OSType(kEventClassKeyboard), eventKind: UInt32(kEventHotKeyPressed))
    let unmanagedSelf = Unmanaged.passUnretained(self).toOpaque()
    let handlerStatus = InstallEventHandler(
      GetApplicationEventTarget(),
      { _, _, userData in
        // Carbon calls back on the main thread, where the hot key was
        // registered; the controller outlives its handler, which `deinit`
        // removes first.
        guard let userData else { return OSStatus(eventNotHandledErr) }
        let hotKey = Unmanaged<ChordHotKey>.fromOpaque(userData).takeUnretainedValue()
        MainActor.assumeIsolated {
          hotKey.onPressed()
        }
        return noErr
      }, 1, &eventType, unmanagedSelf, &handlerReference)
    guard handlerStatus == noErr else {
      throw TriggerRegistrationFailure(
        text: "The chord \(configurationText) could not be registered (status \(handlerStatus))")
    }
    let hotKeyId = EventHotKeyID(signature: Self.signature, id: 1)
    let registrationStatus = RegisterEventHotKey(
      keyCode, modifiers, hotKeyId, GetApplicationEventTarget(), 0, &hotKeyReference)
    guard registrationStatus == noErr else {
      if let handlerReference {
        RemoveEventHandler(handlerReference)
      }
      handlerReference = nil
      throw TriggerRegistrationFailure(
        text:
          "The chord \(configurationText) could not be registered (status \(registrationStatus))")
    }
  }

  isolated deinit {
    if let hotKeyReference {
      UnregisterEventHotKey(hotKeyReference)
    }
    if let handlerReference {
      RemoveEventHandler(handlerReference)
    }
  }
}

public struct TriggerRegistrationFailure: Error, Sendable {
  public let text: String
}

/// The passive monitors feeding the double tap detector.
@MainActor
public final class DoubleTapMonitor {
  /// How often Accessibility trust is read while the panel runs: the grant
  /// can be given or taken away at any time, and an untrusted monitor
  /// installs without error yet receives almost nothing (experiment 7).
  static let trustCheckInterval: TimeInterval = 5
  public static let accessibilityMissingText =
    "Accessibility is not granted, so the double tap cannot be seen. Grant it in System Settings, Privacy and Security, Accessibility; the tray menu and the tfii://summon link still work"

  private var detector: DoubleTapDetector
  private var monitors: [Any] = []
  private var trustTimer: Timer?
  private let onSummon: () -> Void
  private let onTrustChange: (Bool) -> Void
  public private(set) var isTrusted: Bool

  public init(
    modifier: ModifierKey, interval: DoubleTapInterval, onSummon: @escaping () -> Void,
    onTrustChange: @escaping (Bool) -> Void
  ) {
    detector = DoubleTapDetector(modifier: modifier, interval: interval)
    self.onSummon = onSummon
    self.onTrustChange = onTrustChange
    isTrusted = AXIsProcessTrusted()
    let mask: NSEvent.EventTypeMask = [.flagsChanged, .keyDown]
    // The global monitor sees other applications' events; the local one
    // sees the panel's own, so the trigger dismisses an open panel too.
    if let globalMonitor = NSEvent.addGlobalMonitorForEvents(
      matching: mask,
      handler: { [weak self] event in
        MainActor.assumeIsolated {
          self?.observe(event)
        }
      })
    {
      monitors.append(globalMonitor)
    }
    if let localMonitor = NSEvent.addLocalMonitorForEvents(
      matching: mask,
      handler: { [weak self] event in
        self?.observe(event)
        return event
      })
    {
      monitors.append(localMonitor)
    }
    trustTimer = Timer.scheduledTimer(withTimeInterval: Self.trustCheckInterval, repeats: true) {
      [weak self] _ in
      MainActor.assumeIsolated {
        self?.checkTrust()
      }
    }
  }

  public func stop() {
    for monitor in monitors {
      NSEvent.removeMonitor(monitor)
    }
    monitors = []
    trustTimer?.invalidate()
    trustTimer = nil
  }

  private func checkTrust() {
    let trusted = AXIsProcessTrusted()
    guard trusted != isTrusted else { return }
    isTrusted = trusted
    // Events may have been lost while untrusted, so a half seen tap is
    // forgotten.
    detector.reset()
    onTrustChange(trusted)
  }

  private func observe(_ event: NSEvent) {
    let monitored: MonitoredKeyEvent
    let deviceFlags = UInt(event.modifierFlags.rawValue)
    switch event.type {
    case .flagsChanged:
      monitored = .flagsChanged(
        virtualKeyCode: event.keyCode, deviceFlags: deviceFlags, timestampSeconds: event.timestamp)
    case .keyDown:
      monitored = .keyDown(deviceFlags: deviceFlags, timestampSeconds: event.timestamp)
    default:
      return
    }
    guard let keyboardEvent = monitored.keyboardEvent else { return }
    if detector.observe(keyboardEvent) == .summon {
      onSummon()
    }
  }
}
