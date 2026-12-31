// The summon trigger on macOS (section 13, WD9). A double tap is seen by
// passive NSEvent monitors of modifier changes alone, which consume nothing
// and from macOS 27.3 need no permission; before it they need Accessibility,
// which is watched, never asked for (specification revision 54); a chord is a Carbon system hot key, which needs
// none either (experiment 8). An event tap is never used, since it needs Input
// Monitoring (WR15).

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

  // Used on the main actor alone, and in `deinit`, when nothing else can.
  private nonisolated(unsafe) var hotKeyReference: EventHotKeyRef?
  private nonisolated(unsafe) var handlerReference: EventHandlerRef?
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

  /// Not `isolated`, which macOS 15 aborts on (AccessibilityTrustWatch).
  /// The panel holds it on the main actor alone, so it is released there.
  deinit {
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

/// The passive monitors feeding the double tap detector. They are given
/// modifier changes alone, never a key that types something.
@MainActor
public final class DoubleTapMonitor {
  public static let accessibilityMissingText =
    "Accessibility is not granted, so the double tap cannot be seen. Grant it in System Settings, Privacy and Security, Accessibility; the tray menu and the tfii://summon link still work"

  typealias Observer = @MainActor (NSEvent) -> Void
  typealias EventSource = @MainActor (NSEvent.EventTypeMask, @escaping Observer) -> Any?
  /// Makes the watch on the permission, which calls the handler when it changes.
  typealias TrustSource =
    @MainActor (@escaping @MainActor (Bool) -> Void) ->
    AccessibilityTrustWatch

  /// Whether macOS gives modifier changes only to an application allowed
  /// Accessibility. Seen on 27.2.1, and no longer on 27.3.1.
  static func needsAccessibility(on version: OperatingSystemVersion) -> Bool {
    !MacOSPermission.isProtectionOverride(on: version)
  }

  /// Where the events and the count of keys pressed come from. The tests give
  /// their own, and so neither listen to the keyboard, read its count nor read
  /// the permission.
  @MainActor
  struct Sources {
    /// Watches other applications' events, or the panel's own, and gives back
    /// what stops it.
    var watchOthers: EventSource
    var watchOwn: EventSource
    /// How many keys were pressed, in any application. Repeats of a held key
    /// and modifiers are not counted (CGEventSource.h).
    var keysPressed: () -> UInt32
    /// The time on the clock of an event's own timestamp.
    var secondsSinceStartup: () -> Double
    var systemVersion: OperatingSystemVersion
    /// Used only where the permission is needed.
    var watchTrust: TrustSource

    static let system = Sources(
      watchOthers: { mask, observe in
        NSEvent.addGlobalMonitorForEvents(matching: mask) { event in
          MainActor.assumeIsolated { observe(event) }
        }
      },
      watchOwn: { mask, observe in
        NSEvent.addLocalMonitorForEvents(matching: mask) { event in
          observe(event)
          return event
        }
      },
      keysPressed: {
        CGEventSource.counterForEventType(.combinedSessionState, eventType: .keyDown)
      },
      secondsSinceStartup: { ProcessInfo.processInfo.systemUptime },
      systemVersion: ProcessInfo.processInfo.operatingSystemVersion,
      watchTrust: { onChange in
        AccessibilityTrustWatch(readTrust: { AXIsProcessTrusted() }, onChange: onChange)
      })
  }

  private var watch: DoubleTapWatch
  private var monitors: [Any] = []
  private let sources: Sources
  private let onSummon: () -> Void
  /// None where no permission is needed.
  private var trustWatch: AccessibilityTrustWatch?
  /// True while the double tap needs a permission the panel does not have.
  public var isAccessibilityMissing: Bool { trustWatch.map { !$0.isTrusted } ?? false }

  public convenience init(
    modifier: ModifierKey, interval: DoubleTapInterval, onSummon: @escaping () -> Void,
    onTrustChange: @escaping () -> Void
  ) {
    self.init(
      modifier: modifier, interval: interval, onSummon: onSummon, onTrustChange: onTrustChange,
      sources: .system)
  }

  init(
    modifier: ModifierKey, interval: DoubleTapInterval, onSummon: @escaping () -> Void,
    onTrustChange: @escaping () -> Void, sources: Sources
  ) {
    let freshWatch = {
      DoubleTapWatch(modifier: modifier, interval: interval, keysPressed: sources.keysPressed())
    }
    watch = freshWatch()
    self.sources = sources
    self.onSummon = onSummon
    let observe: Observer = { [weak self] event in self?.observe(event) }
    // The panel's own events are watched too, so that the trigger dismisses
    // an open panel.
    monitors = [
      sources.watchOthers(.flagsChanged, observe), sources.watchOwn(.flagsChanged, observe),
    ].compactMap { $0 }
    guard Self.needsAccessibility(on: sources.systemVersion) else { return }
    trustWatch = sources.watchTrust { [weak self] _ in
      // Events may have been lost without the permission, so a half seen tap
      // is forgotten.
      self?.watch = freshWatch()
      onTrustChange()
    }
  }

  public func stop() {
    for monitor in monitors {
      NSEvent.removeMonitor(monitor)
    }
    monitors = []
    trustWatch?.stop()
  }

  private func observe(_ event: NSEvent) {
    guard event.type == .flagsChanged else { return }
    let change = MonitoredModifierChange(
      virtualKeyCode: event.keyCode, deviceFlags: UInt(event.modifierFlags.rawValue),
      timestampSeconds: event.timestamp)
    // The time is read after the count, so it is never earlier than it.
    let keysPressed = sources.keysPressed()
    let readAt = sources.secondsSinceStartup()
    if watch.observe(change, keysPressed: keysPressed, readAtSeconds: readAt) == .summon {
      onSummon()
    }
  }
}
