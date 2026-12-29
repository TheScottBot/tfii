// The panel's link to the daemon: one session kept open, reconnected when it
// ends, with the change feed followed and the providers' states kept for the
// tray. While there is no daemon it waits to be told that one is listening
// (TRANSPORT.md, section 3). A restart it follows is a normal start and says
// nothing of waiting; an absence that lasts is said once, with its reason
// (datum 0.15). A call made while no session is open tries once at once, so
// the person sees the real reason straight away.

import Foundation
import TfiiProtocol

/// What the view model asks of the daemon.
public protocol PanelDaemonClient: Sendable {
  func search(_ query: Query) async -> Result<DaemonSearchAnswer, DaemonCallFailure>
  func focus(_ thingId: ThingId) async -> Result<FocusOutcome, DaemonCallFailure>
}

/// A search's results, with the kinds the daemon declared, which give each
/// row's kind its display name.
public struct DaemonSearchAnswer: Equatable, Sendable {
  public let results: [SearchResult]
  public let kinds: [KindDeclaration]

  public init(results: [SearchResult], kinds: [KindDeclaration]) {
    self.results = results
    self.kinds = kinds
  }
}

/// The link's state, which the tray shows.
public enum DaemonLinkState: Equatable, Sendable {
  case connecting
  /// `providers` is nil when the daemon would not list them.
  case connected(providers: [ProviderSummary]?)
  case unreachable(explanation: String)
}

public actor ReconnectingDaemonClient: PanelDaemonClient {
  /// The waits after a daemon that is there gives no lasting session, by
  /// dropping the connection or refusing the hello. Nothing changes in the
  /// socket's directory when it mends, so it is tried again, less and less
  /// often. A daemon that is absent is waited for, not tried on a schedule.
  public static let retryDelays: [Duration] = [
    .seconds(1), .seconds(2), .seconds(4), .seconds(8), .seconds(16), .seconds(30),
  ]
  /// How often an absent daemon is looked for when nothing says it is there.
  /// This is not how a daemon is met: it is a backstop for a change that was
  /// never told, such as a directory higher up being replaced, and for a
  /// full listen queue, which changes nothing in the directory.
  public static let slowLook = Duration.seconds(30)
  /// The shortest time from an attempt that found no daemon to one a change
  /// brings, so a directory that changes all the time cannot keep the panel
  /// busy. The first change after a quiet time is acted on at once.
  public static let leastBetweenAttempts = Duration.milliseconds(10)
  /// The shortest time from reaching one daemon to trying the next. A daemon
  /// crashing in a loop changes the directory at every start, and this keeps
  /// the panel to one connection a second; a restart after the connection
  /// has stood for that long is followed at once.
  public static let leastBetweenConnections = Duration.seconds(1)
  /// How often the providers' states are read while connected. Providers'
  /// status changes reach a consumer only through the providers operation,
  /// so the tray reads it on connecting, when its menu opens, and this often
  /// in between: one small local request each time. The protocol has no
  /// event for it, so nothing but time can bring the next reading.
  public static let providerRefreshInterval = Duration.seconds(30)
  /// Rows asked for per search: the theme shows eight, and the rest are
  /// reached by moving the selection.
  public static let searchResultLimit = 50
  /// How long a connection must last for its end to be followed by an
  /// attempt at once, and for the retry schedule to start again from its
  /// first delay. A daemon that welcomes and then drops every connection is
  /// retried with growing delays instead.
  /// Ten seconds is well past a hello, a providers list and a subscription
  /// on one machine, and short beside the person's own use; to confirm at the
  /// WE9 author gate.
  public static let lastingConnection = Duration.seconds(10)
  /// Said for a call made after `stop()`.
  static let stoppedExplanation = "the panel has closed its link to the daemon"

  private let connector: any DaemonConnector
  private let clientName: ClientName
  private let sleep: PanelSleep
  private let log: PanelLog
  private let callTimeout: Duration
  private let sessionSleep: PanelSleep
  private let providerRefreshInterval: Duration?
  private let now: @Sendable () -> ContinuousClock.Instant

  private var session: DaemonSession?
  private var connecting: Task<Result<DaemonSession, DaemonCallFailure>, Never>?
  private var maintaining: Task<Void, Never>?
  private var refreshing: Task<Void, Never>?
  /// Started before the latest attempt, and kept while connected, so a
  /// daemon that replaces this one at any moment has been noticed.
  private var watch: (any DaemonWatch)?
  /// Ends the wait in progress.
  private var endWait: AsyncStream<Void>.Continuation?
  private var stopped = false
  private var hasConnectedBefore = false
  private var onLinkStateChange: @Sendable (DaemonLinkState) -> Void = { _ in }
  private var onThingsChanged: @Sendable () -> Void = {}
  public private(set) var reconnections = 0
  public private(set) var linkState = DaemonLinkState.connecting

  /// `sleep` is the time between attempts, and `sessionSleep` that of each
  /// session's calls.
  public init(
    connector: any DaemonConnector, clientName: ClientName,
    sleep: @escaping PanelSleep, log: PanelLog,
    callTimeout: Duration = DaemonContract.callTimeout,
    sessionSleep: @escaping PanelSleep = sleepInRealTime,
    providerRefreshInterval: Duration? = ReconnectingDaemonClient.providerRefreshInterval,
    now: @escaping @Sendable () -> ContinuousClock.Instant = { ContinuousClock.now }
  ) {
    self.connector = connector
    self.clientName = clientName
    self.sleep = sleep
    self.log = log
    self.callTimeout = callTimeout
    self.sessionSleep = sessionSleep
    self.providerRefreshInterval = providerRefreshInterval
    self.now = now
  }

  /// Starts keeping the link open. The callbacks are called from the
  /// client's own executor, never the main thread.
  public func start(
    onLinkStateChange: @escaping @Sendable (DaemonLinkState) -> Void,
    onThingsChanged: @escaping @Sendable () -> Void
  ) {
    self.onLinkStateChange = onLinkStateChange
    self.onThingsChanged = onThingsChanged
    publish(.connecting)
    maintaining = Task { await self.maintain() }
    if let interval = providerRefreshInterval {
      refreshing = Task { await self.refreshProviders(every: interval) }
    }
  }

  /// Closes the session and the watch, and stops waiting. A connection or a
  /// watch still being made is closed as soon as it opens, and nothing
  /// connects afterwards.
  public func stop() async {
    stopped = true
    maintaining?.cancel()
    refreshing?.cancel()
    let closing = session
    session = nil
    await closing?.close()
    await watch?.cancel()
    watch = nil
  }

  // MARK: Calls

  public func search(_ query: Query) async -> Result<DaemonSearchAnswer, DaemonCallFailure> {
    let openSession: DaemonSession
    switch await sessionForCall() {
    case .success(let opened): openSession = opened
    case .failure(let failure): return .failure(failure)
    }
    do {
      let limit = try SearchLimit(Self.searchResultLimit)
      let results = try await openSession.search(query, limit: limit)
      return .success(DaemonSearchAnswer(results: results, kinds: openSession.welcome.kinds))
    } catch let failure as DaemonCallFailure {
      log.record("search_failed", ["reason": failure.category])
      return .failure(failure)
    } catch {
      // Only SearchLimit's bound can throw otherwise, and 50 is inside it.
      return .failure(.requestUnencodable)
    }
  }

  public func focus(_ thingId: ThingId) async -> Result<FocusOutcome, DaemonCallFailure> {
    let openSession: DaemonSession
    switch await sessionForCall() {
    case .success(let opened): openSession = opened
    case .failure(let failure): return .failure(failure)
    }
    do {
      return .success(try await openSession.focus(thingId))
    } catch {
      log.record("focus_call_failed", ["reason": error.category])
      return .failure(error)
    }
  }

  /// Reads the providers' states now, as the tray does when its menu opens.
  public func refreshProviders() async {
    guard let session, await !session.hasEnded else { return }
    await refreshProviders(on: session)
  }

  // MARK: Keeping the link open

  private func maintain() async {
    // Sessions in a row that a daemon gave and that did not last, or that
    // it did not give when asked.
    var shortSessions = 0
    // Set once the daemon has been out of reach, by a failed attempt or an
    // ended connection: the panel may then show a stale failure or miss
    // changes, so the next subscription tells it to search again. The very
    // first connection has nothing stale to replace.
    var daemonWasAway = false
    var absence = Absence()
    while !stopped {
      await startWatch()
      guard !stopped else { return }
      switch await currentSession() {
      case .success(let openSession):
        absence = Absence()
        let openedAt = now()
        await refreshProviders(on: openSession)
        let subscriptionFailure = await follow(
          openSession, afterAnAbsence: daemonWasAway)
        guard !stopped else { return }
        daemonWasAway = true
        if session === openSession {
          session = nil
        }
        let endReason = await openSession.endReason ?? .closedByDaemon
        // A session that ended by itself says why. One the panel closed was
        // closed for the failed subscription, whose reason is the one to show.
        let explanation =
          endReason == .closedByPanel
          ? subscriptionFailure?.explanation ?? endReason.explanation : endReason.explanation
        publish(.unreachable(explanation: explanation))
        // The other ends are a daemon going away, which the next line shows,
        // or a failed subscription, which has its own.
        if endReason == .lineTooLong {
          log.record("daemon_connection_ended", ["reason": endReason.category])
        }
        if now() - openedAt >= Self.lastingConnection {
          // Most likely a restart. An attempt settles at once whether the
          // next daemon is there: a stale socket refuses, and is waited on.
          shortSessions = 0
        } else {
          await wait(
            upTo: Self.retryDelay(after: shortSessions),
            changeActedOnFrom: openedAt + Self.leastBetweenConnections)
          shortSessions += 1
        }
      case .failure(let failure):
        guard !stopped else { return }
        daemonWasAway = true
        let state = DaemonLinkState.unreachable(explanation: failure.explanation)
        if state != linkState {
          publish(state)
        }
        if case .socketPathRefused = failure {
          // The path comes from the environment the panel started with, so
          // no wait mends it: said once, and only a call tries again.
          await watch?.cancel()
          watch = nil
          recordUnreachable(failure.category)
          return
        }
        let failedAt = now()
        // Said as the retry line said it, apart from a call's own failure.
        let reason = if case .unreachable = failure { "connect_failed" } else { failure.category }
        if let waited = absence.toReport(reason, at: failedAt) {
          recordUnreachable(reason, waited: waited)
        }
        if case .unreachable = failure {
          await wait(
            upTo: Self.slowLook, changeActedOnFrom: failedAt + Self.leastBetweenAttempts)
        } else {
          await wait(
            upTo: Self.retryDelay(after: shortSessions),
            changeActedOnFrom: failedAt + Self.leastBetweenConnections)
          shortSessions += 1
        }
      }
    }
  }

  /// A time without a session, reported if it lasts, once for each reason it
  /// is found to have. The reasons are few, so one that comes and goes
  /// cannot fill the log.
  private struct Absence {
    private var since: ContinuousClock.Instant?
    private var reported: Set<String> = []

    /// How long it has lasted, the first time `reason` is found once that is
    /// past a slow look.
    mutating func toReport(_ reason: String, at time: ContinuousClock.Instant) -> Duration? {
      let began = since ?? time
      since = began
      guard time - began >= ReconnectingDaemonClient.slowLook,
        reported.insert(reason).inserted
      else { return nil }
      return time - began
    }
  }

  private static func retryDelay(after shortSessions: Int) -> Duration {
    retryDelays[min(shortSessions, retryDelays.count - 1)]
  }

  /// Replaces the watch with a new one, before the attempt that may decide
  /// to wait, so a daemon ready between the two is not missed.
  private func startWatch() async {
    await watch?.cancel()
    guard !stopped else { return }
    watch = nil
    let started = await connector.watchForDaemon()
    if stopped {
      await started?.cancel()
      return
    }
    watch = started
    // A call's attempt already under way began before the watch stood, so its
    // failure would say nothing about a daemon ready since: it is let finish.
    // Any attempt found under way after it began with the watch standing.
    if let connecting {
      _ = await connecting.value
    }
  }

  /// Waits until the watch tells of a change, and `earliest` has come, or
  /// until `delay` has passed, a call has opened a session, or `stop()`.
  private func wait(upTo delay: Duration, changeActedOnFrom earliest: ContinuousClock.Instant)
    async
  {
    guard session == nil else { return }
    let (ends, end) = AsyncStream.makeStream(of: Void.self, bufferingPolicy: .bufferingNewest(1))
    endWait = end
    let sleep = self.sleep
    let now = self.now
    let pause = Task {
      await sleep(delay)
      end.yield()
    }
    let change = watch.map { watch in
      Task {
        guard await watch.changed() else { return }
        let early = earliest - now()
        if early > .zero {
          await sleep(early)
        }
        end.yield()
      }
    }
    for await _ in ends { break }
    pause.cancel()
    change?.cancel()
    endWait = nil
  }

  private func recordUnreachable(_ reason: String, waited: Duration? = nil) {
    var fields = ["reason": reason]
    if let waited {
      fields["waited_seconds"] = String(Int(waited / .seconds(1)))
    }
    log.record("daemon_unreachable", fields)
  }

  /// The session for a call the person made, whose failure is always said.
  private func sessionForCall() async -> Result<DaemonSession, DaemonCallFailure> {
    let opened = await currentSession()
    if case .failure(let failure) = opened, !stopped {
      recordUnreachable(failure.category)
    }
    return opened
  }

  /// The open session, or one newly opened. Concurrent callers share one
  /// attempt.
  private func currentSession() async -> Result<DaemonSession, DaemonCallFailure> {
    guard !stopped else { return .failure(.unreachable(explanation: Self.stoppedExplanation)) }
    // Every await below that yields a session is followed by
    // `unlessStopped`: stop() may run while it is suspended, and it closes
    // only the session already stored, so a session stored after it would
    // stay open (datum 0.10).
    while let session {
      if await !session.hasEnded {
        return await unlessStopped(.success(session))
      }
      if self.session === session {
        self.session = nil
      }
    }
    if let connecting {
      return await unlessStopped(await connecting.value)
    }
    let attempt = Task { await self.attemptSession() }
    connecting = attempt
    return await unlessStopped(await attempt.value)
  }

  /// One attempt, whose outcome is kept before anyone waiting for it goes
  /// on, so no one can see it finished and still under way.
  private func attemptSession() async -> Result<DaemonSession, DaemonCallFailure> {
    let opened = await unlessStopped(await openSession())
    connecting = nil
    if case .success(let openSession) = opened {
      session = openSession
      if hasConnectedBefore {
        reconnections += 1
        log.record("daemon_reconnected", ["reconnections": String(reconnections)])
      } else {
        log.record("daemon_connected")
      }
      hasConnectedBefore = true
      endWait?.yield()
    }
    return opened
  }

  /// A session that arrives after `stop()` is closed at once, since nothing
  /// will use it and the daemon would otherwise keep it. Closing is
  /// idempotent, so a session two waiters both see is safe to close twice.
  private func unlessStopped(_ opened: Result<DaemonSession, DaemonCallFailure>) async -> Result<
    DaemonSession, DaemonCallFailure
  > {
    guard stopped else { return opened }
    if case .success(let openSession) = opened {
      await openSession.close()
    }
    return .failure(.unreachable(explanation: Self.stoppedExplanation))
  }

  private nonisolated func openSession() async -> Result<DaemonSession, DaemonCallFailure> {
    let stream: any DaemonByteStream
    do {
      stream = try await connector.connect()
    } catch {
      switch error.reason {
      case .connectFailed: return .failure(.unreachable(explanation: error.explanation))
      case .socketPathRefused: return .failure(.socketPathRefused(explanation: error.explanation))
      case .serverUserMismatch:
        return .failure(.serverUserMismatch(explanation: error.explanation))
      }
    }
    do {
      return .success(
        try await DaemonSession.open(
          over: stream, clientName: clientName, callTimeout: callTimeout, sleep: sessionSleep,
          log: log)
      )
    } catch {
      return .failure(error)
    }
  }

  /// Follows the change feed until the session ends, telling the panel of
  /// each change. A lag starts a fresh subscription, said once each time.
  /// Whenever events may have been missed or a failure may be shown, after
  /// a lag or after the daemon was away, the panel is told once the new
  /// subscription stands, so it searches again. Returns the subscription's
  /// failure when that ended it.
  private func follow(_ openSession: DaemonSession, afterAnAbsence: Bool) async
    -> DaemonCallFailure?
  {
    var eventsMayHaveBeenMissed = afterAnAbsence
    while !stopped {
      do {
        try await openSession.subscribe()
      } catch {
        await record("subscription_failed", error, on: openSession)
        await openSession.close()
        return error
      }
      if eventsMayHaveBeenMissed {
        eventsMayHaveBeenMissed = false
        onThingsChanged()
      }
      followingEvents: while !stopped {
        do {
          _ = try await openSession.nextEvent()
          onThingsChanged()
        } catch .lagged {
          let dropped = await openSession.counters.droppedEvents
          log.record("subscription_lagged", ["dropped_events": String(dropped)])
          eventsMayHaveBeenMissed = true
          break followingEvents
        } catch {
          return nil
        }
      }
    }
    return nil
  }

  private func refreshProviders(on openSession: DaemonSession) async {
    let providers: [ProviderSummary]?
    do {
      providers = try await openSession.providers()
    } catch {
      await record("providers_failed", error, on: openSession)
      guard await !openSession.hasEnded else { return }
      // The daemon is connected all the same; a list already shown stays.
      if case .connected = linkState { return }
      providers = nil
    }
    // The answer may come after the session's end has been shown.
    guard session === openSession else { return }
    publish(.connected(providers: providers))
  }

  /// Logs a failed request of the client's own. One whose session has ended
  /// failed with it, as in any restart, and says nothing more.
  private func record(
    _ event: String, _ failure: DaemonCallFailure, on openSession: DaemonSession
  ) async {
    guard await !openSession.hasEnded else { return }
    log.record(event, ["reason": failure.category])
  }

  private func refreshProviders(every interval: Duration) async {
    while !stopped {
      await sleep(interval)
      await refreshProviders()
    }
  }

  private func publish(_ state: DaemonLinkState) {
    linkState = state
    onLinkStateChange(state)
  }
}
