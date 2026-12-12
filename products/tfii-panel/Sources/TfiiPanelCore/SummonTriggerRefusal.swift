// Why configuration text was refused as a summon trigger (section 13: an
// unparseable trigger, or a chord with no modifier, is refused). Each refusal
// carries the part that was wrong, so the explanation shown to the person can
// name it, and a category, so refusals can be counted by reason (datum 0.15).
//
// An explanation repeats an offending part only when every character in it is
// printable ASCII. Anything else, a control character, a right to left
// override or a look alike letter, is described by its length instead, so the
// configuration can never write escape sequences into the log or a terminal,
// nor show the person text that looks like a valid name. Log the category and
// the explanation, never the associated value itself.
//
// Every word of the grammar in an explanation comes from the same constants
// and tables the parser reads (datum 0.7).

/// Why a summon trigger's configuration text was refused.
public enum SummonTriggerRefusal: Error, Sendable, Hashable {
  /// Nothing but spaces.
  case empty
  /// Longer than `SummonTrigger.maximumConfigurationBytes` in UTF-8; refused
  /// before any parsing.
  case tooLong(utf8ByteCount: Int)
  /// White space other than a plain space: a tab, a line break, a non breaking
  /// space or another Unicode space. Refused rather than treated as a space so
  /// what the person sees in the file is exactly what is read. The position
  /// counts Unicode scalars from 1.
  case whiteSpaceOtherThanSpace(position: Int)
  /// The double tap word with no modifier after it.
  case doubleTapWithoutModifier
  /// More than one word after the double tap word.
  case doubleTapWithExtraWords
  /// A double tap naming a family with no side, such as `double command`.
  case doubleTapNeedsSide(ModifierFamily)
  /// A double tap naming something that is not one of the eight modifier keys.
  case unknownModifier(String)
  /// A sided modifier on its own, which is neither form.
  case modifierAlone(ModifierKey)
  /// A chord with nothing between two separators, or at either end.
  case emptyChordPart
  /// A chord part that is neither a modifier family nor a key name. Names are
  /// ASCII only, so a look alike such as the Kelvin sign is unknown.
  case unknownChordPart(String)
  /// A chord naming a side. A system hot key cannot tell the sides apart, so a
  /// sided chord would promise what registration cannot keep.
  case sidedModifierInChord(ModifierKey)
  /// The same modifier twice in one chord.
  case repeatedModifier(ModifierFamily)
  /// A key with no modifier. Section 13 refuses it: a bare key registered as a
  /// system hot key would be taken from every application.
  case chordWithoutModifier(ChordKey)
  /// Shift alone with a key that types a character. Shift still types with
  /// it (a capital or a symbol), so the hot key would take that character
  /// from every application, as a chord with no modifier would.
  case shiftOnlyOnCharacterKey(ChordKey)
  /// Modifiers with no key.
  case chordWithoutKey
  /// More than one non modifier key.
  case chordWithMoreThanOneKey

  /// A sentence for the person editing the configuration.
  public var explanation: String {
    let doubleTapExample = SummonTrigger.standard.configurationText
    let chordExample = SummonTrigger.exampleChord.configurationText
    let separator = String(SummonTrigger.chordSeparator)
    switch self {
    case .empty:
      return "The summon trigger is empty; write a double tap such as \(doubleTapExample), "
        + "or a chord such as \(chordExample)."
    case .tooLong(let utf8ByteCount):
      return "The summon trigger is \(utf8ByteCount) bytes long; "
        + "at most \(SummonTrigger.maximumConfigurationBytes) are allowed."
    case .whiteSpaceOtherThanSpace(let position):
      return "Character \(position) of the summon trigger is white space other than a plain "
        + "space, such as a tab, a line break or a non breaking space; only plain spaces "
        + "may be used."
    case .doubleTapWithoutModifier:
      return "A double tap must name one modifier with its side, such as \(doubleTapExample)."
    case .doubleTapWithExtraWords:
      return "A double tap names exactly one modifier with its side, such as \(doubleTapExample)."
    case .doubleTapNeedsSide(let family):
      let sidedForms = ModifierKey.allCases.filter { modifier in modifier.family == family }
        .map { modifier in SummonTrigger.doubleTap(modifier).configurationText }
      return "A double tap must name a side: " + sidedForms.joined(separator: " or ") + "."
    case .unknownModifier(let word):
      return "\(Self.described(word)) is not a modifier a double tap can use; write one of "
        + ModifierKey.allCases.map(\.rawValue).joined(separator: ", ") + "."
    case .modifierAlone(let modifier):
      return "\(modifier.rawValue) on its own is not a trigger; write "
        + "\(SummonTrigger.doubleTap(modifier).configurationText) for a double tap."
    case .emptyChordPart:
      return "A chord has an empty part; put exactly one name between each \(separator) sign."
    case .unknownChordPart(let part):
      return "\(Self.described(part)) is neither a modifier nor a key name a chord can use."
    case .sidedModifierInChord(let modifier):
      return "A chord cannot tell left from right; write \(modifier.family.rawValue) "
        + "instead of \(modifier.rawValue)."
    case .repeatedModifier(let family):
      return "A chord names \(family.rawValue) more than once."
    case .chordWithoutModifier(let key):
      return "A chord needs at least one modifier with \(key.rawValue), "
        + "such as \(ModifierFamily.option.rawValue)\(separator)\(key.rawValue)."
    case .shiftOnlyOnCharacterKey(let key):
      return "\(ModifierFamily.shift.rawValue)\(separator)\(key.rawValue) would take that "
        + "character from every application; add another modifier, such as "
        + "\(ModifierFamily.shift.rawValue)\(separator)\(ModifierFamily.command.rawValue)"
        + "\(separator)\(key.rawValue)."
    case .chordWithoutKey:
      return "A chord needs one key besides its modifiers, such as \(chordExample)."
    case .chordWithMoreThanOneKey:
      return "A chord takes only one key besides its modifiers."
    }
  }

  /// The part itself when it is all printable ASCII, otherwise a description
  /// by length that repeats none of it.
  private static func described(_ part: String) -> String {
    let printableASCII = part.unicodeScalars.allSatisfy { scalar in
      (0x20...0x7E).contains(scalar.value)
    }
    if printableASCII && !part.isEmpty { return part }
    let count = part.unicodeScalars.count
    return "A name of \(count) \(count == 1 ? "character" : "characters") holding something "
      + "other than ASCII letters, digits and hyphens"
  }
}

/// The reason categories refusals are counted under.
public enum SummonTriggerRefusalCategory: String, CaseIterable, Sendable, Hashable {
  case empty
  case tooLong
  case disallowedWhiteSpace
  case unknownName
  case malformedDoubleTap
  case malformedChord
  case chordWithoutModifier
  case shiftOnlyCharacterChord
}

extension SummonTriggerRefusal {
  public var category: SummonTriggerRefusalCategory {
    switch self {
    case .empty: .empty
    case .tooLong: .tooLong
    case .whiteSpaceOtherThanSpace: .disallowedWhiteSpace
    case .unknownModifier, .unknownChordPart: .unknownName
    case .doubleTapWithoutModifier, .doubleTapWithExtraWords, .doubleTapNeedsSide, .modifierAlone:
      .malformedDoubleTap
    case .emptyChordPart, .sidedModifierInChord, .repeatedModifier, .chordWithoutKey,
      .chordWithMoreThanOneKey:
      .malformedChord
    case .chordWithoutModifier: .chordWithoutModifier
    case .shiftOnlyOnCharacterKey: .shiftOnlyCharacterChord
    }
  }
}
