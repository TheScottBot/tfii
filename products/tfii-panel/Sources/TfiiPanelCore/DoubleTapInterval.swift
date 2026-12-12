// How long a double tap may take (section 13). The interval bounds two things:
// the time from the first press to the second press, and how long either press
// may be held. Experiment 7 measured the author's double taps at 110 to 280
// milliseconds press to press, with each press released well inside that, so
// the 350 millisecond default catches every one.

/// The longest a double tap may take: from the first press to the second
/// press, and also the longest either press may be held before it stops
/// counting as a tap.
public struct DoubleTapInterval: Sendable, Hashable {
  /// The range configuration may set, in milliseconds, both ends included.
  ///
  /// The lower end is 100 because experiment 7's fastest double tap took 110
  /// milliseconds press to press: an interval below that would refuse real
  /// double taps and leave a summon that seems broken. The upper end is 1000
  /// because past a second, two separate deliberate presses of the modifier,
  /// such as Shift for two capitals typed slowly, start to read as a summon.
  /// A value outside the range is refused rather than clamped (datum 0.10).
  public static let configurableMilliseconds: ClosedRange<Int> = 100...1000

  /// The default interval, 350 milliseconds (section 13).
  public static let standard = DoubleTapInterval(checkedMilliseconds: 350)

  public let milliseconds: Int

  public var duration: Duration { .milliseconds(milliseconds) }

  /// An interval read from configuration, refused when outside
  /// `configurableMilliseconds`.
  public init(milliseconds: Int) throws(DoubleTapIntervalRefusal) {
    guard Self.configurableMilliseconds.contains(milliseconds) else {
      throw .outsideConfigurableRange(milliseconds: milliseconds)
    }
    self.milliseconds = milliseconds
  }

  private init(checkedMilliseconds: Int) {
    self.milliseconds = checkedMilliseconds
  }
}

/// Why a configured double tap interval was refused.
public enum DoubleTapIntervalRefusal: Error, Sendable, Hashable {
  case outsideConfigurableRange(milliseconds: Int)

  /// A sentence for the person editing the configuration.
  public var explanation: String {
    switch self {
    case .outsideConfigurableRange(let milliseconds):
      let range = DoubleTapInterval.configurableMilliseconds
      return
        "A double tap interval of \(milliseconds) milliseconds is outside the allowed range, "
        + "\(range.lowerBound) to \(range.upperBound) milliseconds."
    }
  }
}

/// The reason categories interval refusals are counted under (datum 0.15).
public enum DoubleTapIntervalRefusalCategory: String, CaseIterable, Sendable, Hashable {
  case outsideConfigurableRange
}

extension DoubleTapIntervalRefusal {
  public var category: DoubleTapIntervalRefusalCategory {
    switch self {
    case .outsideConfigurableRange: .outsideConfigurableRange
    }
  }
}
