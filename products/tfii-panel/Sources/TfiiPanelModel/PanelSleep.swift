// The one way the panel lets time pass, so a test can give a clock it moves
// by hand to everything that waits.

/// Returns once the time has passed, or at once when its task is cancelled.
public typealias PanelSleep = @Sendable (Duration) async -> Void

/// Sleeps as long as asked.
public let sleepInRealTime: PanelSleep = { duration in try? await Task.sleep(for: duration) }
