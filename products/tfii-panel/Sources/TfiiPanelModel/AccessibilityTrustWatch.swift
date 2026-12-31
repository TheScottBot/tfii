// Whether the panel holds the Accessibility permission, kept up to date.
//
// macOS documents no way to be told of a change. It does post a distributed
// notification when any application's entry in the Accessibility list is
// switched, which many published applications count on (Hammerspoon, Loop and
// MonitorControl among them). It is not enough alone: it says neither whose
// entry changed nor to what, it comes a moment before the permission reads
// as changed, and it is reported not to come when an entry is removed from
// the list. So it brings the look, and a slow look stands behind it.

import Foundation

@MainActor
public final class AccessibilityTrustWatch {
  /// What macOS posts when an entry in the Accessibility list is switched.
  public static let systemChangeName = Notification.Name("com.apple.accessibility.api")
  /// The looks after the one made at once when told of a change, each this
  /// long after the last. Nothing says when the permission reads as changed.
  /// Other applications allow it 0.1 to 0.25 seconds; the second look is for
  /// a busy Mac.
  public static let settlingDelays: [Duration] = [.milliseconds(250), .seconds(1)]
  /// How often the permission is read when nothing is told. A backstop, for a
  /// change macOS does not tell of, or a macOS that posts this no longer.
  public static let slowLook = Duration.seconds(30)

  public private(set) var isTrusted: Bool
  private let readTrust: @MainActor () -> Bool
  private let onChange: @MainActor (Bool) -> Void
  private let sleep: PanelSleep
  private let listener = ChangeListener()
  private var slowLooks: Task<Void, Never>?
  private var settling: Task<Void, Never>?

  /// `changeName` is for the tests, which must not post the system's own.
  public init(
    changeName: Notification.Name = AccessibilityTrustWatch.systemChangeName,
    sleep: @escaping PanelSleep = sleepInRealTime, readTrust: @escaping @MainActor () -> Bool,
    onChange: @escaping @MainActor (Bool) -> Void
  ) {
    self.sleep = sleep
    self.readTrust = readTrust
    self.onChange = onChange
    // An application that is not in front has its notifications held back
    // unless it asks otherwise, and the panel is hardly ever in front.
    DistributedNotificationCenter.default().addObserver(
      listener, selector: #selector(ChangeListener.told), name: changeName, object: nil,
      suspensionBehavior: .deliverImmediately)
    // Read only once listening, so that no change falls in between.
    isTrusted = readTrust()
    listener.onTold = { [weak self] in self?.toldOfChange() }
    slowLooks = Task { [weak self] in
      while !Task.isCancelled {
        await sleep(Self.slowLook)
        guard !Task.isCancelled, let self else { return }
        self.look()
      }
    }
  }

  /// Not `isolated`: macOS 15 aborts when an object with an isolated deinit is
  /// released outside a task (seen on 15.8.3, T82).
  deinit {
    DistributedNotificationCenter.default().removeObserver(listener)
    slowLooks?.cancel()
    settling?.cancel()
  }

  public func stop() {
    DistributedNotificationCenter.default().removeObserver(listener)
    listener.onTold = {}
    slowLooks?.cancel()
    settling?.cancel()
  }

  private func toldOfChange() {
    look()
    settling?.cancel()
    let sleep = self.sleep
    settling = Task { [weak self] in
      for delay in Self.settlingDelays {
        await sleep(delay)
        guard !Task.isCancelled, let self else { return }
        self.look()
      }
    }
  }

  private func look() {
    let trusted = readTrust()
    guard trusted != isTrusted else { return }
    isTrusted = trusted
    onChange(trusted)
  }
}

/// Receives the notification for the watch, which is no Objective-C object.
@MainActor
private final class ChangeListener: NSObject {
  var onTold: @MainActor () -> Void = {}

  @objc nonisolated func told(_ notification: Foundation.Notification) {
    Task { @MainActor in self.onTold() }
  }
}
