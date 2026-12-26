// The watch on the socket's directory, and the client woken by it, against
// real sockets in a scratch folder. No time passes for the client: its slow
// look never comes, and each connection is made to look like one that lasted,
// whose end has no delays, so only the change can explain a pass.

import Foundation
import TfiiPanelModel
import TfiiProtocol
import XCTest

final class DirectoryWatchTests: XCTestCase {
  private var scratch = ""
  private var daemons: [FakeUnixDaemon] = []
  private let clock = ManualClock()
  private let sleeper = ManualSleeper()

  override func setUpWithError() throws {
    // Resolved, as descriptors report their paths: /tmp is a link.
    scratch = "/private" + (try FakeUnixDaemon.makeShortFolder())
  }

  override func tearDownWithError() throws {
    for daemon in daemons { daemon.kill() }
    sleeper.wakeAll()
    daemons = []
    try FileManager.default.removeItem(atPath: scratch)
  }

  private var folder: String { scratch + "/a/b" }

  private func makeFolder() throws {
    try FileManager.default.createDirectory(atPath: folder, withIntermediateDirectories: true)
  }

  /// A daemon that answers until its connection ends.
  @discardableResult
  private func startDaemon() throws -> FakeUnixDaemon {
    let daemon = try FakeUnixDaemon(folder: folder) { peer in
      while let request = peer.readRequest() {
        switch request {
        case .hello(let id, _): peer.write(DaemonReplies.welcome(to: id))
        case .providersList(let id, _):
          peer.write(
            DaemonReplies.success(id, .providersList(providers: try! ProviderSummaryList([]))))
        case .changesSubscribe(let id, _): peer.write(DaemonReplies.success(id, .changesSubscribe))
        default: break
        }
      }
      peer.close()
    }
    daemons.append(daemon)
    return daemon
  }

  /// `restsBetweenLooks` leaves the least time between attempts to the test.
  private func startedClient(
    _ connector: (any DaemonConnector)? = nil, restsBetweenLooks: Bool = false
  ) async -> (ReconnectingDaemonClient, ClientObservations) {
    let observations = ClientObservations()
    let (clock, sleeper) = (self.clock, self.sleeper)
    let client = ReconnectingDaemonClient(
      connector: connector ?? UnixSocketConnector.patient(folder + "/d.sock"),
      clientName: try! ClientName("directory watch tests"),
      sleep: { delay in
        if restsBetweenLooks || delay != ReconnectingDaemonClient.leastBetweenAttempts {
          await sleeper.sleep(delay)
        }
      },
      log: PanelLog { line in observations.record(line) }, callTimeout: backstop,
      providerRefreshInterval: nil,
      now: { clock.now })
    await client.start(
      onLinkStateChange: { state in observations.record(state) }, onThingsChanged: {})
    return (client, observations)
  }

  private func connections(_ count: Int, _ observations: ClientObservations) async {
    await until("connection \(count)") {
      let connected = observations.linkStates.filter { state in
        if case .connected = state { return true }
        return false
      }
      return connected.count == count
    }
  }

  /// Waits until the client has asked `count` times for its slow look, so it
  /// is waiting and has no attempt under way.
  private func isWaiting(_ count: Int = 1) async {
    let sleeper = self.sleeper
    await until("waiting \(count)") {
      sleeper.requestedDelays.filter { delay in delay == ReconnectingDaemonClient.slowLook }.count
        >= count
    }
  }

  /// The descriptors open on a folder or anything in it.
  private static func descriptors(in scratch: String) -> Int {
    let open = (try? FileManager.default.contentsOfDirectory(atPath: "/dev/fd")) ?? []
    return open.compactMap { name in Int32(name) }.filter { descriptor in
      var storage = [CChar](repeating: 0, count: Int(MAXPATHLEN))
      guard fcntl(descriptor, F_GETPATH, &storage) == 0 else { return false }
      let name = String(
        decoding: storage.prefix { $0 != 0 }.map { UInt8(bitPattern: $0) }, as: UTF8.self)
      return name.hasPrefix(scratch)
    }.count
  }

  // MARK: The client on real sockets

  func testALateDaemonIsMet() async throws {
    try makeFolder()
    let (client, observations) = await startedClient()
    await isWaiting()
    try startDaemon()
    await connections(1, observations)
    XCTAssertEqual(observations.logLines.map(\.event), ["daemon_connected"])
    await client.stop()
  }

  func testADaemonInADirectoryNotYetMadeIsMet() async throws {
    let (client, observations) = await startedClient()
    await isWaiting()
    try makeFolder()
    try startDaemon()
    await connections(1, observations)
    await client.stop()
  }

  /// Each daemon leaves its socket, which refuses until the next replaces it.
  func testRestartsOverAStaleSocketAreFollowed() async throws {
    try makeFolder()
    var daemon = try startDaemon()
    let (client, observations) = await startedClient()
    for restart in 1...2 {
      await connections(restart, observations)
      clock.advance(by: ReconnectingDaemonClient.lastingConnection)
      daemon.kill()
      await isWaiting(restart)
      daemon = try startDaemon()
    }
    await connections(3, observations)
    XCTAssertEqual(
      observations.logLines.map(\.event),
      ["daemon_connected", "daemon_reconnected", "daemon_reconnected"])
    await client.stop()
  }

  func testADirectoryRemovedAndMadeAgainIsFollowed() async throws {
    try makeFolder()
    let daemon = try startDaemon()
    let (client, observations) = await startedClient()
    await connections(1, observations)
    clock.advance(by: ReconnectingDaemonClient.lastingConnection)
    daemon.kill()
    try FileManager.default.removeItem(atPath: scratch + "/a")
    await isWaiting()
    try makeFolder()
    try startDaemon()
    await connections(2, observations)
    await client.stop()
  }

  /// The sleeper is never woken, so a stop that waited would never return.
  func testStoppingAWaitClosesTheDescriptor() async throws {
    try makeFolder()
    let before = Self.descriptors(in: scratch)
    for round in 1...20 {
      let (client, _) = await startedClient()
      await isWaiting(round)
      XCTAssertEqual(Self.descriptors(in: scratch), before + 1, "one watch at a time")
      await client.stop()
      XCTAssertEqual(Self.descriptors(in: scratch), before)
    }
    sleeper.wakeAll()
  }

  /// Many real changes between two looks bring one look, and only once the
  /// least time between attempts has passed.
  func testUnrelatedChangesDoNotKeepTheClientBusy() async throws {
    try makeFolder()
    let connector = CountingConnector(.patient(folder + "/d.sock"))
    let (client, observations) = await startedClient(connector, restsBetweenLooks: true)
    let least = ReconnectingDaemonClient.leastBetweenAttempts
    let sleeper = self.sleeper
    for look in 1...10 {
      await until("look \(look)") { connector.attempts.value == look }
      for file in 0..<20 {
        let other = folder + "/other-\(look)-\(file)"
        XCTAssertTrue(FileManager.default.createFile(atPath: other, contents: nil))
      }
      await until("the least time is asked for") {
        sleeper.requestedDelays.filter { delay in delay == least }.count == look
      }
      XCTAssertEqual(connector.attempts.value, look, "an attempt before its time")
      sleeper.wake(askedFor: least)
    }
    await until("the last look") { connector.attempts.value == 11 }
    XCTAssertEqual(observations.logLines, [])
    await client.stop()
    sleeper.wakeAll()
  }
}

/// Counts the attempts made through another connector.
private struct CountingConnector: DaemonConnector {
  let attempts = Counter()
  private let inner: UnixSocketConnector

  init(_ inner: UnixSocketConnector) {
    self.inner = inner
  }

  func connect() async throws(TransportFailure) -> any DaemonByteStream {
    _ = attempts.increment()
    return try await inner.connect()
  }

  func watchForDaemon() async -> (any DaemonWatch)? { await inner.watchForDaemon() }
}
