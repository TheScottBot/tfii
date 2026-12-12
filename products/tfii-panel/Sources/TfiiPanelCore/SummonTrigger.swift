// The summon trigger and its configuration text (sections 13 and 15).
//
// Syntax, with ASCII letters in any case, and plain spaces around the whole
// ignored:
//
//   double tap:  double SIDE-FAMILY        for example  double right-command
//   key chord:   NAME+NAME+...             for example  option+space
//
// A double tap names exactly one of the eight modifier keys in ModifierKey,
// side first. A chord names one or more modifier families from ModifierFamily,
// without a side, and exactly one key from ChordKey, joined by plus signs, in
// any order, with optional spaces around each plus sign. Names are matched
// strictly: only ASCII letters, digits and hyphens, folded with ASCII only lower
// casing, so no Unicode look alike can stand for a name. The only white space
// allowed is the plain space (U+0020). The encoder writes the
// canonical form: lower case, single spaces, and a chord's modifiers in macOS
// menu order (control, option, shift, command) before its key. Parser and
// encoder both read the names from the ModifierKey, ModifierFamily and ChordKey
// tables, so the grammar is written once (datum 0.7).

/// A key chord: one or more modifiers with one other key, registered as a
/// system hot key.
public struct KeyChord: Sendable, Hashable {
  public let modifiers: Set<ModifierFamily>
  public let key: ChordKey

  /// Refuses a chord with no modifier (section 13), and one whose only modifier
  /// is Shift on a key that types a character.
  public init(modifiers: Set<ModifierFamily>, key: ChordKey) throws(SummonTriggerRefusal) {
    guard !modifiers.isEmpty else { throw .chordWithoutModifier(key) }
    guard !(modifiers == [.shift] && key.typesACharacter) else {
      throw .shiftOnlyOnCharacterKey(key)
    }
    self.modifiers = modifiers
    self.key = key
  }

  /// The modifiers in macOS menu order, the order they are written in.
  public var modifiersInMenuOrder: [ModifierFamily] {
    ModifierFamily.allCases.filter { family in modifiers.contains(family) }
  }
}

/// What summons the panel: a double tap of one modifier key, or a key chord.
public enum SummonTrigger: Sendable, Hashable {
  case doubleTap(ModifierKey)
  case chord(KeyChord)

  /// The trigger when configuration names none: a double tap of Right Command
  /// (section 13, revision 11).
  public static let standard = SummonTrigger.doubleTap(.rightCommand)

  /// The longest configuration text read, in UTF-8 bytes. The longest valid
  /// trigger, control+option+shift+command+forward-delete, is 43 bytes; 64
  /// leaves room for spaces around the plus signs without letting an
  /// arbitrarily long string be lowered and split.
  public static let maximumConfigurationBytes = 64

  static let doubleTapWord = "double"
  static let chordSeparator: Unicode.Scalar = "+"
  private static let space: Unicode.Scalar = " "

  /// The chord explanations offer as an example.
  static let exampleChord = SummonTrigger.chord(KeyChord(tableModifiers: [.option], key: .space))

  /// Parses a trigger's configuration text, refusing it with the reason when it
  /// is neither form.
  public init(configurationText: String) throws(SummonTriggerRefusal) {
    let utf8ByteCount = configurationText.utf8.count
    guard utf8ByteCount <= Self.maximumConfigurationBytes else {
      throw .tooLong(utf8ByteCount: utf8ByteCount)
    }
    // Unicode scalars, not characters: a combining mark must not fuse with a
    // separator into one character and hide it.
    let scalars = Array(configurationText.unicodeScalars)
    if let offset = scalars.firstIndex(where: { scalar in
      scalar != Self.space && scalar.properties.isWhitespace
    }) {
      throw .whiteSpaceOtherThanSpace(position: offset + 1)
    }
    let trimmed = Self.foldedToASCIILowerCase(Self.trimmingSpaces(scalars[...]))
    guard !trimmed.isEmpty else { throw .empty }

    let words = trimmed.split(separator: Self.space).map(Self.text)
    if words.first == Self.doubleTapWord {
      self = .doubleTap(try Self.doubleTapModifier(afterTheWordDouble: Array(words.dropFirst())))
    } else {
      self = try Self.chord(from: trimmed[...])
    }
  }

  /// The canonical configuration text, which parses back to this trigger.
  public var configurationText: String {
    switch self {
    case .doubleTap(let modifier):
      return "\(Self.doubleTapWord) \(modifier.rawValue)"
    case .chord(let chord):
      let names = chord.modifiersInMenuOrder.map(\.rawValue) + [chord.key.rawValue]
      return names.joined(separator: String(Self.chordSeparator))
    }
  }

  private static func doubleTapModifier(afterTheWordDouble words: [String])
    throws(SummonTriggerRefusal) -> ModifierKey
  {
    guard let name = words.first else { throw .doubleTapWithoutModifier }
    guard words.count == 1 else { throw .doubleTapWithExtraWords }
    if let modifier = ModifierKey(rawValue: name) { return modifier }
    if let family = ModifierFamily(rawValue: name) { throw .doubleTapNeedsSide(family) }
    throw .unknownModifier(name)
  }

  private static func chord(from scalars: ArraySlice<Unicode.Scalar>)
    throws(SummonTriggerRefusal) -> SummonTrigger
  {
    let parts = scalars.split(separator: chordSeparator, omittingEmptySubsequences: false)
      .map { part in text(trimmingSpaces(part)) }

    if parts.count == 1, let modifier = ModifierKey(rawValue: parts[0]) {
      throw .modifierAlone(modifier)
    }

    var modifiers: Set<ModifierFamily> = []
    var keys: [ChordKey] = []
    for part in parts {
      guard !part.isEmpty else { throw .emptyChordPart }
      if let family = ModifierFamily(rawValue: part) {
        guard modifiers.insert(family).inserted else { throw .repeatedModifier(family) }
      } else if let key = ChordKey(rawValue: part) {
        keys.append(key)
      } else if let sidedModifier = ModifierKey(rawValue: part) {
        throw .sidedModifierInChord(sidedModifier)
      } else {
        throw .unknownChordPart(part)
      }
    }
    guard let key = keys.first else { throw .chordWithoutKey }
    guard keys.count == 1 else { throw .chordWithMoreThanOneKey }
    return .chord(try KeyChord(modifiers: modifiers, key: key))
  }
}

extension SummonTrigger {
  private static func trimmingSpaces(_ scalars: ArraySlice<Unicode.Scalar>)
    -> ArraySlice<Unicode.Scalar>
  {
    guard let first = scalars.firstIndex(where: { scalar in scalar != space }),
      let last = scalars.lastIndex(where: { scalar in scalar != space })
    else { return [] }
    return scalars[first...last]
  }

  /// ASCII capitals lowered; every other scalar left exactly as it is, so a
  /// non ASCII letter can never fold into an ASCII name.
  private static func foldedToASCIILowerCase(_ scalars: ArraySlice<Unicode.Scalar>)
    -> [Unicode.Scalar]
  {
    scalars.map { scalar in
      guard ("A"..."Z").contains(scalar), let lowered = Unicode.Scalar(scalar.value + 0x20)
      else { return scalar }
      return lowered
    }
  }

  private static func text<Scalars: Sequence<Unicode.Scalar>>(_ scalars: Scalars) -> String {
    var collected = String.UnicodeScalarView()
    collected.append(contentsOf: scalars)
    return String(collected)
  }
}

extension KeyChord {
  /// A chord written into a table in this module, which always names a
  /// modifier and is never Shift alone on a character key; the precondition
  /// holds the tables to that rather than hiding a refusal.
  init(tableModifiers: Set<ModifierFamily>, key: ChordKey) {
    precondition(!tableModifiers.isEmpty, "a table chord names a modifier")
    precondition(!(tableModifiers == [.shift] && key.typesACharacter), "not Shift alone")
    self.modifiers = tableModifiers
    self.key = key
  }
}
