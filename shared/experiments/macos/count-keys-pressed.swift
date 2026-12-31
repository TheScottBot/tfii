// Experiment 7's question for macOS before 27.3 (T82, the panel's DP4): when a
// modifier change reaches a passive monitor, has macOS's count of keys pressed
// already moved for a key pressed before it? It presses keys, so it is for a
// machine nobody is using, and refuses to run outside continuous integration:
//
//     CI=true xcrun swift -swift-version 6 shared/experiments/macos/count-keys-pressed.swift
//
// It presses F20, which types nothing, between two presses of Right Command,
// as the panel's detector would meet a shortcut typed twice. It prints what it
// saw and passes no judgement, so it exits with 0 unless it could not run.
import AppKit

let rightCommandKey: CGKeyCode = 54
let f20Key: CGKeyCode = 90
/// How long to go on listening when no change arrives: an experiment has to
/// report that nothing came.
let longestWait = 5.0

guard ProcessInfo.processInfo.environment["CI"] == "true" else {
  FileHandle.standardError.write(Data("it presses keys, so it runs in CI only\n".utf8))
  exit(2)
}

func keysPressed() -> UInt32 {
  CGEventSource.counterForEventType(.combinedSessionState, eventType: .keyDown)
}

let application = NSApplication.shared
application.setActivationPolicy(.accessory)
var countAtEachChange: [UInt32] = []

@MainActor func press(_ key: CGKeyCode, down: Bool, flags: CGEventFlags) {
  let event = CGEvent(keyboardEventSource: nil, virtualKey: key, keyDown: down)
  event?.flags = flags
  event?.post(tap: .cghidEventTap)
}

/// Lets events in until this many modifier changes have arrived.
@MainActor func listen(untilChanges wanted: Int) {
  let deadline = Date(timeIntervalSinceNow: longestWait)
  while countAtEachChange.count < wanted, Date() < deadline {
    // Monitors are called as the application's own events are taken.
    if let event = application.nextEvent(
      matching: .any, until: deadline, inMode: .default, dequeue: true)
    {
      application.sendEvent(event)
    }
  }
}

let monitor = NSEvent.addGlobalMonitorForEvents(matching: .flagsChanged) { _ in
  MainActor.assumeIsolated { countAtEachChange.append(keysPressed()) }
}
application.finishLaunching()

print("macOS \(ProcessInfo.processInfo.operatingSystemVersionString)")
print("Accessibility granted: \(AXIsProcessTrusted())")
print("may post events: \(CGPreflightPostEventAccess())")
print("monitor made: \(monitor != nil)")
let countAtStart = keysPressed()
press(rightCommandKey, down: true, flags: .maskCommand)
listen(untilChanges: 1)
press(f20Key, down: true, flags: .maskCommand)
press(f20Key, down: false, flags: .maskCommand)
press(rightCommandKey, down: false, flags: [])
listen(untilChanges: 2)
print("count at start: \(countAtStart)")
print("count at each modifier change: \(countAtEachChange)")
print("count at the end: \(keysPressed())")
