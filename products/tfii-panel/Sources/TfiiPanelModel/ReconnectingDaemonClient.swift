// The panel's link to the daemon: one session kept open, reconnected when it
// ends, with the change feed followed and the providers' states kept for the
// tray. Every retry is said once, with its delay and why (datum 0.15), and a
// call made while no session is open tries once at once rather than waiting
// for the next retry, so the person sees the real reason straight away.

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
  case connected(providers: [ProviderSummary])
  case unreachable(explanation: String)
}

public actor ReconnectingDaemonClient: PanelDaemonClient {
  /// The waits between attempts to reach the daemon: quick at first, since
  /// the daemon may only be starting, then no more than half a minute, so a
  /// daemon started by hand is found soon without the panel trying many times
  /// a second while it is away.
  public static let retryDelays: [Duration] = [
    .seconds(1), .seconds(2), .seconds(4), .seconds(8), .seconds(16), .seconds(30),
  ]
  /// How often the providers' states are read while connected. Providers'
  /// status changes reach a consumer only through the providers operation,
  /// so the tray reads it on connecting, when its menu opens, and this often
  /// in between: one small local request each time.
  public static let providerRefreshInterval = Duration.seconds(30)
  /// Rows asked for per search: the theme shows eight, and the rest are
  /// reached by moving the selection.
  public static let searchResultLimit = 50
  /// How long a connection must last for the retry schedule to start again
  /// from its first delay. A daemon that welcomes and then drops every
  /// connection is retried with growing delays instead of every second.
  /// Ten seconds is well past a hello, a providers list and a subscription
  /// on one machine, and short beside the person's own use; an Appendix A
  /// value, to confirm at the WE9 author gate.
  public static let lastingConnection = Duration.seconds(10)
  /// Said for a call made after `stop()`.
  static let stoppedExplanation = "the panel has closed its link to the daemon"

  private let connector: any DaemonConnector
  private let clientName: ClientName
  private let sleep: @Sendable (Duration) async -> Void
  private let log: PanelLog
  private let callTimeout: Duration
  private let providerRefreshInterval: Duration?
  private let now: @Sendable () -> ContinuousClock.Instant

  private var session: DaemonSession?
  private var connecting: Task<Result<DaemonSession, DaemonCallFailure>, Never>?
  private var maintaining: Task<Void, Never>?
  private var refreshing: Task<Void, Never>?
  private var stopped = false
  private var hasConnectedBefore = false
  private var onLinkStateChange: @Sendable (DaemonLinkState) -> Void = { _ in }
  private var onThingsChanged: @Sendable () -> Void = {}
  public private(set) var reconnections = 0
  public private(set) var linkState = DaemonLinkState.connecting

  public init(
    connector: any DaemonConnector, clientName: ClientName,
    sleep: @escaping @Sendable (Duration) async -> Void, log: PanelLog,
    callTimeout: Duration = DaemonContract.callTimeout,
    providerRefreshInterval: Duration? = ReconnectingDaemonClient.providerRefreshInterval,
    now: @escaping @Sendable () -> ContinuousClock.Instant = { ContinuousClock.now }
  ) {
    self.connector = connector
    self.clientName = clientName
    self.sleep = sleep
    self.log = log
    self.callTimeout = callTimeout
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

  /// Closes the session and stops retrying. A connection still being made
  /// is closed as soon as it opens, and nothing connects afterwards.
  public func stop() async {
    stopped = true
    maintaining?.cancel()
    refreshing?.cancel()
    let closing = session
    session = nil
    await closing?.close()
  }

  // MARK: Calls

  public func search(_ query: Query) async -> Result<DaemonSearchAnswer, DaemonCallFailure> {
    let openSession: DaemonSession
    switch await currentSession() {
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
    switch await currentSession() {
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
    // Two counts, since they back off for different faults: attempts that
    // found no daemon, and connections that ended before lasting.
    var failedAttempts = 0
    var shortConnections = 0
    // Set once the daemon has been out of reach, by a failed attempt or an
    // ended connection: the panel may then show a stale failure or miss
    // changes, so the next subscription tells it to search again. The very
    // first connection has nothing stale to replace.
    var daemonWasAway = false
    while !stopped {
      switch await currentSession() {
      case .success(let openSession):
        failedAttempts = 0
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
        let explanation = subscriptionFailure?.explanation ?? endReason.explanation
        let category = subscriptionFailure?.category ?? endReason.category
        publish(.unreachable(explanation: explanation))
        if now() - openedAt >= Self.lastingConnection {
          shortConnections = 0
        }
        await waitBeforeRetry(attempt: shortConnections, reason: category)
        shortConnections += 1
      case .failure(let failure):
        guard !stopped else { return }
        daemonWasAway = true
        publish(.unreachable(explanation: failure.explanation))
        // A refused path keeps its own reason, apart from a daemon that
        // could not be reached.
        let reason =
          if case .socketPathRefused = failure { failure.category } else { "connect_failed" }
        await waitBeforeRetry(attempt: failedAttempts, reason: reason)
        failedAttempts += 1
      }
    }
  }

  private func waitBeforeRetry(attempt: Int, reason: String) async {
    let delay = Self.retryDelays[min(attempt, Self.retryDelays.count - 1)]
    let milliseconds = Int((delay / .milliseconds(1)).rounded())
    log.record(
      "daemon_retry_scheduled", ["delay_milliseconds": String(milliseconds), "reason": reason])
    await sleep(delay)
  }

  /// The open session, or one newly opened. Concurrent callers share one
  /// attempt.
  private func currentSession() async -> Result<DaemonSession, DaemonCallFailure> {
    guard !stopped else { return .failure(.unreachable(explanation: Self.stoppedExplanation)) }
    // Every await below that yields a session is followed by
    // `unlessStopped`: stop() may run while it is suspended, and it closes
    // only the session already stored, so a session stored after it would
    // stay open (datum 0.10).
    if let session, await !session.hasEnded {
      return await unlessStopped(.success(session))
    }
    if let connecting {
      return await unlessStopped(await connecting.value)
    }
    let attempt = Task { await self.unlessStopped(await self.openSession()) }
    connecting = attempt
    let opened = await unlessStopped(await attempt.value)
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
    } else if case .failure(let failure) = opened, !stopped {
      log.record("daemon_unreachable", ["reason": failure.category])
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
      }
    }
    do {
      return .success(
        try await DaemonSession.open(
          over: stream, clientName: clientName, callTimeout: callTimeout, log: log)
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
        log.record("subscription_failed", ["reason": error.category])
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
    do {
      publish(.connected(providers: try await openSession.providers()))
    } catch {
      log.record("providers_failed", ["reason": error.category])
    }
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
