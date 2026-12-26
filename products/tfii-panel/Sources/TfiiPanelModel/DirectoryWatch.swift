// Being told by macOS when the socket's directory changes, for the wait for
// the daemon (TRANSPORT.md, section 3). The Swift counterpart of
// tfii-client's directory_watch.rs.

import Foundation

/// One watch on a directory, from its making until it is cancelled.
final class DirectoryWatch: DaemonWatch, @unchecked Sendable {
  private static let queue = DispatchQueue(label: "tfii-panel.directory-watch")

  // Unchecked only for the source, whose cancel is safe from any thread.
  private let source: any DispatchSourceFileSystemObject
  private let changes: AsyncStream<Void>
  private let toldOfChange: AsyncStream<Void>.Continuation
  /// Empty once the descriptor is closed.
  private let descriptorOpen = DispatchGroup()

  /// Watches `directory` or, until it exists, its nearest existing parent.
  /// Nil when no watch can be made.
  static func nearest(to directory: String) async -> DirectoryWatch? {
    // A nearer directory made while the parent's watch was being set up
    // would go unseen, so it is looked for again after. Each pass follows
    // such a change, so there are at most about as many as there are
    // directories to make.
    for _ in 0...URL(fileURLWithPath: directory).pathComponents.count {
      let nearest = nearestExisting(to: directory)
      // Opened for events only, so it does not hold up an unmount.
      let descriptor = open(nearest, O_EVTONLY | O_DIRECTORY | O_CLOEXEC)
      guard descriptor >= 0 else {
        // Removed since it was found: look again. Any other failure lasts.
        if errno == ENOENT { continue }
        return nil
      }
      let watch = await DirectoryWatch(owning: descriptor)
      if nearestExisting(to: directory) == nearest { return watch }
      await watch.cancel()
    }
    return nil
  }

  /// Watches the directory open at `descriptor`, and closes it at the end.
  private init(owning descriptor: Int32) async {
    // A rename into the directory is a write to it. The directory itself
    // removed or renamed is a change too: the path then leads elsewhere.
    let source = DispatchSource.makeFileSystemObjectSource(
      fileDescriptor: descriptor, eventMask: [.write, .delete, .rename], queue: Self.queue)
    let (changes, toldOfChange) = AsyncStream.makeStream(
      of: Void.self, bufferingPolicy: .bufferingNewest(1))
    self.source = source
    self.changes = changes
    self.toldOfChange = toldOfChange
    source.setEventHandler { toldOfChange.yield() }
    // Dispatch may still use the descriptor until this handler runs.
    descriptorOpen.enter()
    source.setCancelHandler { [descriptorOpen] in
      close(descriptor)
      descriptorOpen.leave()
    }
    // Dispatch may register the source after activate() returns, so the
    // watch counts as started only once it says it has.
    await withCheckedContinuation { (registered: CheckedContinuation<Void, Never>) in
      source.setRegistrationHandler { registered.resume() }
      source.activate()
    }
  }

  deinit {
    source.cancel()
  }

  func changed() async -> Bool {
    for await _ in changes { return true }
    return false
  }

  func cancel() async {
    source.cancel()
    toldOfChange.finish()
    await withCheckedContinuation { (closed: CheckedContinuation<Void, Never>) in
      descriptorOpen.notify(queue: Self.queue) { closed.resume() }
    }
  }

  /// `directory`, or the nearest directory above it that exists.
  private static func nearestExisting(to directory: String) -> String {
    var candidate = URL(fileURLWithPath: directory, isDirectory: true)
    while candidate.path != "/" {
      var isDirectory: ObjCBool = false
      if FileManager.default.fileExists(atPath: candidate.path, isDirectory: &isDirectory),
        isDirectory.boolValue
      {
        break
      }
      candidate.deleteLastPathComponent()
    }
    return candidate.path
  }
}
