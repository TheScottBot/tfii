// The panel's view model (section 13): what is shown, and what typing,
// navigation, confirmation and dismissal do. It holds no search logic: the
// daemon parses, ranks and writes each context line, and the panel shows them
// in the order given (section 3, Ownership). The window and the drawn panel
// both present this one model (WD21).

import Foundation
import TfiiProtocol

/// What summoned the panel.
public enum SummonOrigin: Sendable {
  /// The double tap or the chord: while shown, it dismisses (section 13).
  case trigger
  /// `tfii://summon`: while shown, it leaves the panel shown with its query.
  case link
  /// The tray menu's Search, which behaves as the link does.
  case trayMenu
}

public enum SelectionMove: Sendable {
  case up
  case down
  case first
  case last
}

public enum DismissReason: Sendable {
  case escape
  case lostFocus
  case trigger
  case focused
}

/// A row as shown: every part is text, so kinds and applications are told
/// apart by label as well as by icon, never by colour alone (datum 0.16).
public struct PanelResultRow: Equatable, Sendable {
  public let thingId: ThingId
  public let title: String
  public let context: String
  public let kindLabel: String
  public let applicationName: String
  public let applicationBundleIdentifier: String
  public let icon: Icon?
  /// Why the Thing cannot be focused, when its provider says it cannot.
  public let unavailableReason: String?
  /// Whether the Thing has a place among its siblings, as a browser tab has.
  /// Only such a Thing's line names neighbours (section 7), so an arrow in
  /// any other line is part of a parent's title. The text alone could not
  /// tell the two apart.
  public let hasPosition: Bool

  /// Shown between the parts of the lines under the title, as the daemon
  /// separates the parts of its context line (section 7).
  public static let detailSeparator = " · "

  /// How the daemon's line begins the part naming the neighbour to the left
  /// and to the right of a Thing such as a browser tab (section 7).
  private static let leftNeighbourPart = detailSeparator + "← "
  private static let rightNeighbourPart = detailSeparator + "→ "

  /// Put before each arrow shown. The arrows and separators have no direction
  /// of their own, so without the mark a right to left title would give the
  /// line its direction and take its arrow's or the other title's place. It
  /// is added here because the displayable text rule removes any that comes
  /// with the daemon's line.
  private static let leftToRightMark = "\u{200E}"

  /// The daemon's context line, which already names the application and
  /// the kind (section 7), so the row never puts them in front of it again.
  /// Only when the daemon gave an empty line are the application and kind
  /// named here instead, so the row is still told apart by text.
  public var shownContext: String {
    guard context.isEmpty else { return context }
    return [applicationName, kindLabel].filter { part in !part.isEmpty }
      .joined(separator: Self.detailSeparator)
  }

  /// Where the neighbours' part of the shown context begins, at the separator
  /// before its first arrow, for a Thing that has neighbours. The match is
  /// literal, so a title that begins with a combining mark, which joins the
  /// space before it, hides no arrow.
  private var neighboursSeparator: String.Index? {
    guard hasPosition else { return nil }
    let shown = shownContext
    return [Self.leftNeighbourPart, Self.rightNeighbourPart]
      .compactMap { part in shown.range(of: part, options: .literal)?.lowerBound }
      .min()
  }

  /// Whether there is a `neighbourLine`, without making it.
  public var hasNeighbourLine: Bool { neighboursSeparator != nil }

  /// The line under the title: the context without its neighbours, then why
  /// the Thing cannot be focused, if it cannot.
  public var detail: String {
    let shown = shownContext
    let context = neighboursSeparator.map { separator in String(shown[..<separator]) } ?? shown
    return [context, unavailableReason ?? ""]
      .filter { part in !part.isEmpty }
      .joined(separator: Self.detailSeparator)
  }

  /// The line under the detail line, for a Thing with neighbours: each
  /// neighbour's title after its arrow, kept in its place by a mark that is
  /// not seen.
  public var neighbourLine: String? {
    guard let separator = neighboursSeparator else { return nil }
    let mark = Self.leftToRightMark
    let marked = [Self.leftNeighbourPart, Self.rightNeighbourPart].reduce(
      String(shownContext[separator...])
    ) { line, part in
      line.replacingOccurrences(
        of: part, with: Self.detailSeparator + mark + part.dropFirst(Self.detailSeparator.count),
        options: .literal)
    }
    return String(marked.unicodeScalars.dropFirst(Self.detailSeparator.unicodeScalars.count))
  }

  /// What VoiceOver reads for the row: the title, the context with its
  /// separators read as pauses rather than as middle dots and the
  /// neighbours' arrows as `left:` and `right:`, and why it cannot be
  /// focused. The replacements are literal, so a title that begins with a
  /// combining mark, which joins the space before it, hides no arrow.
  public var accessibilityLabel: String {
    let namedContext =
      hasPosition
      ? shownContext
        .replacingOccurrences(of: Self.leftNeighbourPart, with: ", left: ", options: .literal)
        .replacingOccurrences(of: Self.rightNeighbourPart, with: ", right: ", options: .literal)
      : shownContext
    let spokenContext = namedContext.replacingOccurrences(
      of: Self.detailSeparator, with: ", ", options: .literal)
    return [title, spokenContext, unavailableReason ?? ""]
      .filter { part in !part.isEmpty }
      .joined(separator: ", ")
  }
}

@MainActor
public final class PanelViewModel {
  public private(set) var isShown = false
  /// Raised by every summon that leaves the panel shown, so the window
  /// takes focus again even when the panel was already shown (section 13:
  /// the link and the trigger summon it accepting typing at once).
  public private(set) var focusRequests = 0
  public private(set) var query = ""
  public private(set) var rows: [PanelResultRow] = [] {
    didSet { shownAnswer = nil }
  }
  public private(set) var selectedIndex: Int?
  /// The failure or refusal to show, with an icon and text, until the next
  /// search succeeds.
  public private(set) var notice: PanelNotice?
  /// A failure that came while the panel had no focus: the notice that it
  /// has none keeps the place, since typing goes elsewhere until it is
  /// fixed, and this is shown once the panel takes focus.
  private var noticeBehindFocus: PanelNotice?
  /// The last thing to announce to assistive technology, and its count, so
  /// the window posts each announcement once.
  public private(set) var announcement: String?
  public private(set) var announcementCount = 0
  /// Problems that hold until fixed, such as a missing Accessibility grant,
  /// shown with every summon (section 13, `show_in_tray`).
  public private(set) var standingNotices: [String] = []
  /// Called after every change of state, for the window to redraw.
  public var onChange: ((PanelViewModel) -> Void)?

  private let client: any PanelDaemonClient
  private let log: PanelLog
  /// Raised by every search and every dismissal, so an answer to an older
  /// query, or one arriving after dismissal, is never applied.
  private var searchGeneration = 0
  private var announcedResultCount: Int?
  /// The answer `rows` was made from, while it is what is shown, so that the
  /// same answer again, as to most keys typed, makes no row again.
  private var shownAnswer: DaemonSearchAnswer?
  /// The focus in flight that this summon asked for. While there is one, the
  /// panel losing focus is the focus working, not the person leaving, so it
  /// does not dismiss: a failure must still be shown (WR11). A new summon
  /// leaves an earlier one's focus behind, whose answer never dismisses it.
  private var focusInFlight: Int?
  private var focusCount = 0
  /// Raised by every failed focus shown, so a search begun before it does
  /// not take its notice away.
  private var focusFailureCount = 0
  /// Whether the query as it now stands still waits for its results.
  private var queryUnanswered = false
  /// Return pressed while the query waited: acted on with its results.
  private var returnHeld = false
  /// Whether the person moved to the selected row themselves since typing.
  private var selectionWasChosen = false

  public init(client: any PanelDaemonClient, log: PanelLog) {
    self.client = client
    self.log = log
  }

  // MARK: Summoning and dismissal

  public func summon(by origin: SummonOrigin) async {
    if isShown {
      if origin == .trigger {
        dismiss(.trigger)
      } else {
        // Shown and focused again, with the query kept (section 13).
        focusRequests += 1
        changed()
      }
      return
    }
    isShown = true
    focusRequests += 1
    query = ""
    rows = []
    selectedIndex = nil
    notice = nil
    noticeBehindFocus = nil
    announcedResultCount = nil
    focusInFlight = nil
    queryNeedsAnswer()
    changed()
    await search()
  }

  /// The query is new, so nothing on screen answers it yet, and a Return or
  /// a selection made for the one before it no longer counts.
  private func queryNeedsAnswer() {
    queryUnanswered = true
    returnHeld = false
    selectionWasChosen = false
  }

  public func dismiss(_ reason: DismissReason) {
    guard isShown else { return }
    if reason == .lostFocus && focusInFlight != nil {
      return
    }
    isShown = false
    searchGeneration += 1
    queryUnanswered = false
    returnHeld = false
    rows = []
    selectedIndex = nil
    notice = nil
    noticeBehindFocus = nil
    changed()
  }

  // MARK: Typing

  public func queryChanged(to text: String) async {
    guard isShown else { return }
    query = text
    queryNeedsAnswer()
    await search()
  }

  /// The panel refused an edit that would have made the query longer than
  /// the protocol's bound, such as a long paste: the query and its results
  /// stay, and the notice is the one a query refused here gets (`search`).
  public func queryEditRefusedAsTooLong() {
    guard isShown else { return }
    let refusal = PanelNotice.queryTooLong(maximumCharacters: Query.maximumLength)
    showFailure(refusal)
    announce(refusal.text)
    changed()
  }

  /// The daemon's Things changed: while shown, the results are searched
  /// again, keeping the selected Thing selected if it is still there.
  public func thingsChanged() async {
    guard isShown else { return }
    await search()
  }

  /// Searches for the query. `keepingNotice` leaves the notice shown, for a
  /// search that only brings back the rows behind a failed focus.
  private func search(keepingNotice: Bool = false) async {
    searchGeneration += 1
    let generation = searchGeneration
    let failuresSeen = keepingNotice ? nil : focusFailureCount
    let boundedQuery: Query
    do {
      boundedQuery = try Query(query)
    } catch {
      // Refused here rather than sent, since the daemon would refuse it.
      queryUnanswered = false
      returnHeld = false
      show(.queryTooLong(maximumCharacters: Query.maximumLength))
      return
    }
    let answer = await client.search(boundedQuery)
    guard isShown, generation == searchGeneration else { return }
    queryUnanswered = false
    let returnWaited = returnHeld
    returnHeld = false
    switch answer {
    case .success(let searchAnswer):
      apply(searchAnswer, noticeIsOver: failuresSeen == focusFailureCount)
      if returnWaited {
        await confirm()
      }
    case .failure where failuresSeen != focusFailureCount:
      // The focus that failed since is what the person waits to hear of.
      clearRows()
      changed()
    case .failure(.refused(.invalidQuery, _, let message)):
      show(.queryRefused(message: ProviderText.displayable(message)))
    case .failure(.unreachable(let explanation)):
      show(.daemonUnreachable(explanation: explanation))
    case .failure(let failure):
      show(.daemonCallFailed(explanation: failure.explanation))
    }
  }

  private func apply(_ searchAnswer: DaemonSearchAnswer, noticeIsOver: Bool) {
    if searchAnswer != shownAnswer {
      showRows(of: searchAnswer)
    }
    // A panel without focus stays said until it has focus, whatever the
    // search finds; a failure from before the search is over.
    if noticeIsOver {
      if notice != .panelNotFocused {
        notice = nil
      }
      noticeBehindFocus = nil
    }
    if announcedResultCount != rows.count {
      announcedResultCount = rows.count
      announce(Self.resultCountText(rows.count))
    }
    changed()
  }

  /// Makes the rows of an answer, keeping the selected Thing selected if it is
  /// still there.
  private func showRows(of searchAnswer: DaemonSearchAnswer) {
    let kindLabels = Dictionary(
      searchAnswer.kinds.map { declaration in
        (declaration.kind.value, declaration.displayName?.value ?? declaration.kind.value)
      },
      uniquingKeysWith: { first, _ in first })
    let previouslySelected = selectedIndex.flatMap { index in
      rows.indices.contains(index) ? rows[index].thingId : nil
    }
    rows = searchAnswer.results.map { result in Self.row(for: result, kindLabels: kindLabels) }
    if rows.isEmpty {
      selectedIndex = nil
    } else {
      selectedIndex = rows.firstIndex { row in row.thingId == previouslySelected } ?? 0
    }
    shownAnswer = searchAnswer
  }

  private func clearRows() {
    rows = []
    selectedIndex = nil
    announcedResultCount = nil
  }

  private func show(_ failureNotice: PanelNotice) {
    clearRows()
    showFailure(failureNotice)
    announce(failureNotice.text)
    changed()
  }

  // MARK: Navigation

  public func moveSelection(_ move: SelectionMove) {
    guard let current = selectedIndex, !rows.isEmpty else { return }
    switch move {
    case .up: selectedIndex = max(0, current - 1)
    case .down: selectedIndex = min(rows.count - 1, current + 1)
    case .first: selectedIndex = 0
    case .last: selectedIndex = rows.count - 1
    }
    selectionWasChosen = true
    changed()
  }

  public func select(rowAt index: Int) {
    guard rows.indices.contains(index) else { return }
    selectedIndex = index
    selectionWasChosen = true
    changed()
  }

  // MARK: Confirmation

  /// Focuses the selected Thing: dismissed on success, and on failure the
  /// provider's reason is shown and the panel stays (section 13, WR11). Until
  /// the query has its results, the row selected for it is not known, so a
  /// Return waits for them, unless the person chose a row they could see.
  public func confirm() async {
    // A second Return while the first focus is in flight sends nothing: the
    // first answer decides.
    guard isShown, focusInFlight == nil else { return }
    if queryUnanswered && !selectionWasChosen {
      returnHeld = true
      return
    }
    guard let index = selectedIndex, rows.indices.contains(index) else { return }
    let thingId = rows[index].thingId
    returnHeld = false
    focusCount += 1
    let thisFocus = focusCount
    focusInFlight = thisFocus
    let answer = await client.focus(thingId)
    let summonedSince = focusInFlight != thisFocus
    if !summonedSince {
      focusInFlight = nil
    }
    let failure: PanelNotice
    switch answer {
    case .success(.focused):
      log.record("focus_result", ["outcome": "focused"])
      if !summonedSince {
        dismiss(.focused)
      }
      return
    case .success(.notFound):
      log.record("focus_result", ["outcome": "not_found"])
      failure = .thingGone
    case .success(.failed(let reason, let detail)):
      log.record("focus_result", ["outcome": "failed", "reason": reason.rawValue])
      failure = .focusFailed(
        reason: reason, detail: detail.map { text in ProviderText.displayable(text.value) })
    case .failure(.unreachable(let explanation)):
      failure = .daemonUnreachable(explanation: explanation)
    case .failure(let callFailure):
      failure = .daemonCallFailed(explanation: callFailure.explanation)
    }
    await showAfterFocus(failure, summonedSince: summonedSince)
  }

  /// A focus failure is shown with the rows kept, so the person can try
  /// another. If the panel was dismissed meanwhile it is shown again with its
  /// query searched again, unless it has been summoned and dismissed since.
  private func showAfterFocus(_ failureNotice: PanelNotice, summonedSince: Bool) async {
    let wasDismissed = !isShown
    if wasDismissed && summonedSince { return }
    isShown = true
    focusFailureCount += 1
    showFailure(failureNotice)
    announce(failureNotice.text)
    if wasDismissed {
      queryNeedsAnswer()
    }
    changed()
    if wasDismissed {
      await search(keepingNotice: true)
    }
  }

  /// The window was asked to take focus and did not become key: said, not
  /// swallowed (section 13), with the panel left shown.
  public func panelDidNotTakeFocus() {
    guard isShown else { return }
    log.record("panel_focus_not_taken")
    if let shown = notice, shown != .panelNotFocused {
      noticeBehindFocus = shown
    }
    notice = .panelNotFocused
    announce(PanelNotice.panelNotFocused.text)
    changed()
  }

  /// The window became key, so a notice that it could not is withdrawn,
  /// and a failure that came meanwhile takes its place.
  public func panelTookFocus() {
    guard notice == .panelNotFocused else { return }
    notice = noticeBehindFocus
    noticeBehindFocus = nil
    changed()
  }

  /// Shows a failure, unless the panel has no focus: that notice keeps
  /// priority and the failure waits behind it.
  private func showFailure(_ failureNotice: PanelNotice) {
    if notice == .panelNotFocused {
      noticeBehindFocus = failureNotice
    } else {
      notice = failureNotice
    }
  }

  // MARK: Standing notices

  public func setStandingNotices(_ notices: [String]) {
    guard notices != standingNotices else { return }
    standingNotices = notices
    changed()
  }

  // MARK: Helpers for the above

  private func announce(_ text: String) {
    announcement = text
    announcementCount += 1
  }

  private func changed() {
    onChange?(self)
  }

  public static func resultCountText(_ count: Int) -> String {
    switch count {
    case 0: "No results"
    case 1: "1 result"
    default: "\(count) results"
    }
  }

  private static func row(for result: SearchResult, kindLabels: [String: String]) -> PanelResultRow
  {
    let details = result.thing.details
    let unavailableReason: String?
    if case .notFocusable(let reason) = details.focusable {
      unavailableReason = "cannot be focused: \(ReasonText.notFocusable(reason))"
    } else {
      unavailableReason = nil
    }
    return PanelResultRow(
      thingId: result.thing.id,
      title: ProviderText.displayable(details.title.value),
      context: ProviderText.displayable(result.context.value),
      kindLabel: ProviderText.displayable(kindLabels[details.kind.value] ?? details.kind.value),
      applicationName: ProviderText.displayable(details.application.displayName.value),
      applicationBundleIdentifier: details.application.bundleIdentifier.value,
      icon: details.icon,
      unavailableReason: unavailableReason,
      hasPosition: details.position != nil)
  }
}
