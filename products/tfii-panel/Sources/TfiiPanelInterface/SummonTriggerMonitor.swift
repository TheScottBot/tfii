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
  public static let accessibilityMissingText =
    "Accessibility is not granted, so the double tap cannot be seen. Grant it in System Settings, Privacy and Security, Accessibility; the tray menu and the tfii://summon link still work"

  private var detector: DoubleTapDetector
  private var monitors: [Any] = []
  /// The grant can be given or taken away at any time, and an untrusted
  /// monitor installs without error yet receives almost nothing
  /// (experiment 7).
  private var trustWatch: AccessibilityTrustWatch?
  private let onSummon: () -> Void
  public var isTrusted: Bool { trustWatch?.isTrusted ?? false }

  /// Hands every keyboard event to the handler, and gives back what stops it.
  typealias EventSource = (@escaping @MainActor (NSEvent) -> Void) -> [Any]
  /// Makes the watch on the permission, which calls the handler when it changes.
  typealias TrustSource = (@escaping @MainActor (Bool) -> Void) -> AccessibilityTrustWatch

  public convenience init(
    modifier: ModifierKey, interval: DoubleTapInterval, onSummon: @escaping () -> Void,
    onTrustChange: @escaping (Bool) -> Void
  ) {
    self.init(
      modifier: modifier, interval: interval, onSummon: onSummon, onTrustChange: onTrustChange,
      events: Self.keyboardEvents,
      trust: { onChange in
        AccessibilityTrustWatch(readTrust: { AXIsProcessTrusted() }, onChange: onChange)
      })
  }

  /// `events` and `trust` are for the tests, which neither listen to the
  /// keyboard nor read the permission.
  init(
    modifier: ModifierKey, interval: DoubleTapInterval, onSummon: @escaping () -> Void,
    onTrustChange: @escaping (Bool) -> Void, events: EventSource, trust: TrustSource
  ) {
    detector = DoubleTapDetector(modifier: modifier, interval: interval)
    self.onSummon = onSummon
    monitors = events { [weak self] event in self?.observe(event) }
    trustWatch = trust { [weak self] trusted in
      // Events may have been lost while untrusted, so a half seen tap is
      // forgotten.
      self?.detector.reset()
      onTrustChange(trusted)
    }
  }

  /// The global monitor sees other applications' events; the local one sees
  /// the panel's own, so the trigger dismisses an open panel too.
  private static func keyboardEvents(_ observe: @escaping @MainActor (NSEvent) -> Void) -> [Any] {
    let mask: NSEvent.EventTypeMask = [.flagsChanged, .keyDown]
    let globalMonitor = NSEvent.addGlobalMonitorForEvents(
      matching: mask,
      handler: { event in
        MainActor.assumeIsolated {
          observe(event)
        }
      })
    let localMonitor = NSEvent.addLocalMonitorForEvents(
      matching: mask,
      handler: { event in
        observe(event)
        return event
      })
    return [globalMonitor, localMonitor].compactMap { $0 }
  }

  public func stop() {
    for monitor in monitors {
      NSEvent.removeMonitor(monitor)
    }
    monitors = []
    trustWatch?.stop()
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
