// The summon link (section 13, revision 20). A link is untrusted input, since
// a web page or another application can open one, so it carries nothing: only
// `tfii://summon` exactly summons, and anything else is refused and counted by
// category, never echoing its text (datum 0.15, section 21).

import Foundation

/// Why a link was refused, in the order they are checked.
public enum SummonLinkRefusal: String, CaseIterable, Sendable {
  case oversized
  case unparseable
  case wrongScheme = "wrong_scheme"
  case hasUserOrPort = "has_user_or_port"
  case wrongHost = "wrong_host"
  case hasPath = "has_path"
  case hasQuery = "has_query"
  case hasFragment = "has_fragment"
}

public enum SummonLinkVerdict: Equatable, Sendable {
  case summon
  case refused(SummonLinkRefusal)
}

public enum SummonLink {
  /// The one link the panel answers, also declared in the app's information
  /// property list by its scheme (AppBundle/Info.plist).
  public static let scheme = "tfii"
  public static let host = "summon"
  public static let text = "\(scheme)://\(host)"
  /// The longest link looked at. A refusal needs only its category, and a
  /// longer text is refused before it is parsed (datum 0.10).
  public static let maximumBytes = 256

  public static func verdict(on linkText: String) -> SummonLinkVerdict {
    guard linkText.utf8.count <= maximumBytes else { return .refused(.oversized) }
    // Compared byte for byte: upper case and encoded variants are refused,
    // since the link has exactly one spelling.
    if linkText == text {
      return .summon
    }
    return .refused(category(of: linkText))
  }

  /// Which rule a link other than the summon link breaks first.
  private static func category(of linkText: String) -> SummonLinkRefusal {
    guard let components = URLComponents(string: linkText), let linkScheme = components.scheme
    else {
      return .unparseable
    }
    guard linkScheme == scheme else { return .wrongScheme }
    if components.percentEncodedUser != nil || components.percentEncodedPassword != nil
      || components.port != nil
    {
      return .hasUserOrPort
    }
    guard components.percentEncodedHost == host else { return .wrongHost }
    if !components.percentEncodedPath.isEmpty { return .hasPath }
    if components.percentEncodedQuery != nil { return .hasQuery }
    if components.percentEncodedFragment != nil { return .hasFragment }
    // Every part matched yet the text differs, so it is spelt another way.
    return .unparseable
  }
}

/// Receives links, counting refusals by category and logging each without
/// its text: the category and the length only.
public struct SummonLinkLedger: Sendable {
  private let log: PanelLog
  private var refusalCounts: [SummonLinkRefusal: Int] = [:]
  public private(set) var summons = 0

  public init(log: PanelLog) {
    self.log = log
  }

  public mutating func receive(_ linkText: String) -> SummonLinkVerdict {
    let verdict = SummonLink.verdict(on: linkText)
    switch verdict {
    case .summon:
      summons += 1
    case .refused(let category):
      refusalCounts[category, default: 0] += 1
      log.record(
        "summon_link_refused",
        [
          "category": category.rawValue, "bytes": String(linkText.utf8.count),
          "refusals_of_category": String(refusalCounts[category, default: 0]),
        ])
    }
    return verdict
  }

  public func refusals(of category: SummonLinkRefusal) -> Int {
    refusalCounts[category, default: 0]
  }
}
