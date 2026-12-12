import Foundation

/// A theme that parsed, with its contrast findings. The theme is applied
/// either way; `warnings` are what the panel shows and logs (section 13).
public struct LoadedTheme: Equatable, Sendable {
  public let theme: Theme
  public let contrast: ThemeContrastReport

  public var warnings: [ThemeContrastFinding] {
    contrast.warnings
  }
}

/// Reads one theme file strictly (datum 0.10): the size is checked before
/// anything is parsed, and an unknown, duplicate, missing or malformed field
/// refuses the whole file, naming the field.
public enum ThemeLoader {
  /// Thyme's file, notes included, is under 2 KB, an eighth of this bound.
  /// `ThemeFormatTests` keeps it equal to the schema's `x-tfii-max-file-bytes`.
  public static let maximumFileBytes = 16_384
  public static let supportedFormatVersion = 1

  /// The UTF-8 byte order mark. RFC 8259 lets a reader skip it, and readers
  /// differ, so the format refuses it rather than leave it to each panel.
  private static let byteOrderMark: [UInt8] = [0xEF, 0xBB, 0xBF]

  /// Reads a user theme from the configuration folder: the format's rules,
  /// and also no built in theme's name, so a menu never shows two themes
  /// that look alike.
  public static func loadUserTheme(fileContents: Data) -> Result<LoadedTheme, ThemeRefusal> {
    load(fileContents: fileContents).flatMap { loadedTheme in
      let takesBuiltInName = BuiltInTheme.allCases.contains { builtInTheme in
        isSameName(loadedTheme.theme.name, builtInTheme.name)
      }
      return takesBuiltInName
        ? .failure(ThemeRefusal(reason: .builtInName)) : .success(loadedTheme)
    }
  }

  /// Reads a user theme file, never more than one byte past the bound, so an
  /// oversized file is refused before it is copied (datum 0.10).
  public static func loadUserTheme(at fileURL: URL) -> Result<LoadedTheme, ThemeRefusal> {
    boundedContents(of: fileURL).flatMap(loadUserTheme(fileContents:))
  }

  /// Reads a theme file against the format alone; the built in files load
  /// through this.
  public static func load(fileContents: Data) -> Result<LoadedTheme, ThemeRefusal> {
    guard fileContents.count <= maximumFileBytes else {
      return .failure(ThemeRefusal(reason: .fileTooLarge(byteCount: fileContents.count)))
    }
    do {
      let bytes = Array(fileContents)
      try refuseAnyEncodingButUTF8(bytes)
      // Before anything else, so a file of another version is counted as one
      // whatever else version 1's rules would say of it (datum 0.15); a file
      // that gives two versions is neither.
      try ThemeDuplicateFieldScan.checkFormatVersionIsWrittenOnce(bytes)
      _ = try JSONDecoder().decode(ThemeFormatVersion.self, from: fileContents)
      try ThemeDuplicateFieldScan.check(bytes)
      let document = try JSONDecoder().decode(ThemeFileDocument.self, from: fileContents)
      let theme = document.tokens.theme(named: document.name)
      return .success(LoadedTheme(theme: theme, contrast: ThemeContrast.check(theme)))
    } catch let refusal as ThemeRefusal {
      return .failure(refusal)
    } catch {
      // Only JSONDecoder's own errors reach here: the text is not JSON.
      return .failure(ThemeRefusal(reason: .malformedDocument))
    }
  }

  /// JSONDecoder also reads UTF-16 and UTF-32, which the format does not
  /// allow. JSON text holds no NUL byte, as a control character in a string
  /// must be escaped, so a NUL marks another encoding.
  private static func refuseAnyEncodingButUTF8(_ bytes: [UInt8]) throws(ThemeRefusal) {
    guard !bytes.starts(with: byteOrderMark), !bytes.contains(0),
      String(validating: bytes, as: UTF8.self) != nil
    else {
      throw ThemeRefusal(reason: .malformedDocument)
    }
  }

  /// Names compare as a person reads them in a menu, by their confusable
  /// skeletons.
  private static func isSameName(_ first: String, _ second: String) -> Bool {
    ThemeNameSkeleton.skeleton(of: first) == ThemeNameSkeleton.skeleton(of: second)
  }

  /// Reads at most one byte past the limit, from a regular file only. The
  /// file opens without waiting, so a FIFO with no writer cannot block the
  /// open, and its kind is checked on the open descriptor, so nothing can
  /// swap the file between the check and the read (datum 0.10).
  private static func boundedContents(of fileURL: URL) -> Result<Data, ThemeRefusal> {
    let unreadable = Result<Data, ThemeRefusal>.failure(ThemeRefusal(reason: .unreadableFile))
    let descriptor = open(fileURL.path, O_RDONLY | O_NONBLOCK | O_CLOEXEC)
    guard descriptor >= 0 else {
      return unreadable
    }
    let themeFile = FileHandle(fileDescriptor: descriptor, closeOnDealloc: false)
    defer { try? themeFile.close() }
    var fileStatus = stat()
    guard fstat(descriptor, &fileStatus) == 0, fileStatus.st_mode & S_IFMT == S_IFREG else {
      return unreadable
    }
    let readLimit = maximumFileBytes + 1
    do {
      var fileContents = Data()
      while fileContents.count < readLimit,
        let chunk = try themeFile.read(upToCount: readLimit - fileContents.count),
        !chunk.isEmpty
      {
        fileContents.append(chunk)
      }
      return .success(fileContents)
    } catch {
      return unreadable
    }
  }
}

/// The format version alone, read before anything else in the file.
private struct ThemeFormatVersion: Decodable {
  static let field = "format_version"

  init(from decoder: Decoder) throws {
    let document: KeyedDecodingContainer<ThemeFieldKey>
    do {
      document = try decoder.container(keyedBy: ThemeFieldKey.self)
    } catch {
      throw ThemeRefusal(reason: .malformedDocument)
    }
    let key = ThemeFieldKey(stringValue: Self.field)
    guard document.contains(key) else {
      throw ThemeRefusal(reason: .missingField(Self.field))
    }
    guard let formatVersion = try? document.decode(Int.self, forKey: key) else {
      throw ThemeRefusal(
        reason: .malformedValue(field: Self.field, expectation: "a whole number"))
    }
    guard formatVersion == ThemeLoader.supportedFormatVersion else {
      throw ThemeRefusal(reason: .unsupportedFormatVersion)
    }
  }
}

/// A name within a JSON object, whatever it is, so unknown names can be seen.
private struct ThemeFieldKey: CodingKey {
  let stringValue: String
  var intValue: Int? { nil }

  init(stringValue: String) {
    self.stringValue = stringValue
  }

  init?(intValue: Int) {
    nil
  }
}

/// A token's value as written, before its kind is checked.
private enum ThemeWrittenValue: Decodable {
  case text(String)
  case number(Double)

  init(from decoder: Decoder) throws {
    let container = try decoder.singleValueContainer()
    if let text = try? container.decode(String.self) {
      self = .text(text)
    } else {
      self = .number(try container.decode(Double.self))
    }
  }
}

/// A token's value once its kind is checked.
private enum ThemeTokenValue {
  case system
  case colour(ThemeColour)
  case number(Double)
  case wholeNumber(Int)
  case fontFamily(String)
}

private struct ThemeTokenValues {
  let values: [ThemeTokenName: ThemeTokenValue]

  // Every value was checked against its token's kind as it was read, so a
  // value of another kind cannot occur; were one to, it reads as the
  // platform's own value, or as no glow, never as a crash.
  private func colour(_ tokenName: ThemeTokenName) -> ThemeSetting<ThemeColour> {
    guard case .colour(let colour) = values[tokenName] else { return .system }
    return .specified(colour)
  }

  private func number(_ tokenName: ThemeTokenName) -> ThemeSetting<Double> {
    guard case .number(let number) = values[tokenName] else { return .system }
    return .specified(number)
  }

  private func plainNumber(_ tokenName: ThemeTokenName) -> Double {
    guard case .number(let number) = values[tokenName] else { return 0 }
    return number
  }

  private func wholeNumber(_ tokenName: ThemeTokenName) -> Int {
    guard case .wholeNumber(let number) = values[tokenName] else { return 0 }
    return number
  }

  private func fontFamily() -> ThemeSetting<String> {
    guard case .fontFamily(let family) = values[.fontFamily] else { return .system }
    return .specified(family)
  }

  func theme(named name: String) -> Theme {
    Theme(
      name: name,
      panelFill: colour(.panelFill),
      primaryText: colour(.primaryText),
      secondaryText: colour(.secondaryText),
      dimText: colour(.dimText),
      dividerColour: colour(.dividerColour),
      selectionFill: colour(.selectionFill),
      selectionText: colour(.selectionText),
      outline: ThemeOutline(colour: colour(.outlineColour), width: number(.outlineWidth)),
      glow: ThemeGlow(
        colour: colour(.glowColour), passes: wholeNumber(.glowPasses),
        radius: plainNumber(.glowRadius), strength: plainNumber(.glowStrength)),
      cornerRadius: number(.cornerRadius),
      fonts: ThemeFonts(
        family: fontFamily(), querySize: number(.queryFontSize),
        titleSize: number(.titleFontSize), detailSize: number(.detailFontSize)),
      layout: ThemeLayout(
        dividerWidth: plainNumber(.dividerWidth), panelWidth: plainNumber(.panelWidth),
        paddingHorizontal: plainNumber(.paddingHorizontal),
        paddingVertical: plainNumber(.paddingVertical),
        queryToDivider: plainNumber(.queryToDivider), dividerToList: plainNumber(.dividerToList),
        rowPitch: plainNumber(.rowPitch),
        titleToContextBaseline: plainNumber(.titleToContextBaseline),
        iconSize: plainNumber(.iconSize), iconToText: plainNumber(.iconToText),
        selectionInset: plainNumber(.selectionInset),
        selectionCornerRadius: plainNumber(.selectionCornerRadius),
        visibleRows: wholeNumber(.visibleRows)))
  }
}

private struct ThemeFileDocument: Decodable {
  private static let formatVersionField = ThemeFormatVersion.field
  private static let nameField = "name"
  private static let tokensField = "tokens"
  private static let notesField = "notes"
  private static let requiredFields = [formatVersionField, nameField, tokensField]
  private static let knownFields = Set(requiredFields + [notesField])
  private static let systemValue = "system"

  let name: String
  let tokens: ThemeTokenValues

  init(from decoder: Decoder) throws {
    let document: KeyedDecodingContainer<ThemeFieldKey>
    do {
      document = try decoder.container(keyedBy: ThemeFieldKey.self)
    } catch {
      throw ThemeRefusal(reason: .malformedDocument)
    }
    try Self.refuseUnknownAndMissing(
      in: document, path: "", known: Self.knownFields, required: Self.requiredFields)

    // ThemeFormatVersion has already read and checked format_version.
    name = try Self.boundedText(
      in: document, field: Self.nameField, path: Self.nameField,
      maximumCharacters: Theme.maximumNameCharacters)
    tokens = try Self.tokenValues(in: Self.object(in: document, field: Self.tokensField))
    if document.contains(ThemeFieldKey(stringValue: Self.notesField)) {
      try Self.checkNotes(in: Self.object(in: document, field: Self.notesField))
    }
  }

  private static func object(
    in container: KeyedDecodingContainer<ThemeFieldKey>, field: String
  ) throws -> KeyedDecodingContainer<ThemeFieldKey> {
    do {
      return try container.nestedContainer(
        keyedBy: ThemeFieldKey.self, forKey: ThemeFieldKey(stringValue: field))
    } catch {
      throw ThemeRefusal(reason: .malformedValue(field: field, expectation: "an object"))
    }
  }

  /// Unknown names first, in sorted order, then missing ones in the format's
  /// order, so the same file always names the same field.
  private static func refuseUnknownAndMissing(
    in container: KeyedDecodingContainer<ThemeFieldKey>, path: String, known: Set<String>,
    required: [String]
  ) throws {
    let unknownNames = container.allKeys.map(\.stringValue).filter { name in
      !known.contains(name)
    }
    if let firstUnknown = unknownNames.sorted().first {
      throw ThemeRefusal(
        reason: .unknownField(ThemeRefusal.fieldPath(parent: path, name: firstUnknown)))
    }
    for requiredName in required
    where !container.contains(ThemeFieldKey(stringValue: requiredName)) {
      throw ThemeRefusal(
        reason: .missingField(ThemeRefusal.fieldPath(parent: path, name: requiredName)))
    }
  }

  private static func tokenValues(
    in tokens: KeyedDecodingContainer<ThemeFieldKey>
  ) throws -> ThemeTokenValues {
    let tokenNames = ThemeTokenName.allCases.map(\.rawValue)
    try refuseUnknownAndMissing(
      in: tokens, path: tokensField, known: Set(tokenNames), required: tokenNames)
    var values: [ThemeTokenName: ThemeTokenValue] = [:]
    for tokenName in ThemeTokenName.allCases {
      let field = ThemeRefusal.fieldPath(parent: tokensField, name: tokenName.rawValue)
      let malformed = ThemeRefusal(
        reason: .malformedValue(field: field, expectation: expectation(for: tokenName.kind)))
      guard
        let written = try? tokens.decode(
          ThemeWrittenValue.self, forKey: ThemeFieldKey(stringValue: tokenName.rawValue)),
        let value = checked(written, as: tokenName.kind)
      else {
        throw malformed
      }
      values[tokenName] = value
    }
    return ThemeTokenValues(values: values)
  }

  private static func checked(_ written: ThemeWrittenValue, as kind: ThemeTokenKind)
    -> ThemeTokenValue?
  {
    switch (kind, written) {
    case (.colour, .text(systemValue)), (.fontFamily, .text(systemValue)):
      return .system
    case (.colour, .text(let text)):
      return ThemeColour(hexadecimal: text).map(ThemeTokenValue.colour)
    case (.fontFamily, .text(let text)):
      return ThemeText.isVisible(text, maximumCharacters: Theme.maximumFontFamilyCharacters)
        ? .fontFamily(text) : nil
    case (.number(_, let acceptsSystem), .text(systemValue)):
      return acceptsSystem ? .system : nil
    case (.number(let bounds, _), .number(let number)):
      return bounds.contains(number) ? .number(number) : nil
    // A whole number may be written 3 or 3.0, as JSON Schema's integer allows.
    case (.wholeNumber(let bounds), .number(let number)):
      guard number.rounded() == number, number >= Double(bounds.lowerBound),
        number <= Double(bounds.upperBound)
      else {
        return nil
      }
      return .wholeNumber(Int(number))
    case (.colour, .number), (.fontFamily, .number), (.number, .text), (.wholeNumber, .text):
      return nil
    }
  }

  private static func expectation(for kind: ThemeTokenKind) -> String {
    switch kind {
    case .colour:
      return "#rrggbb or system"
    case .fontFamily:
      let maximum = Theme.maximumFontFamilyCharacters
      return "a font family name of 1 to \(maximum) visible characters, or system"
    case .number(let bounds, let acceptsSystem):
      let range = "a number from \(formatted(bounds.lowerBound)) to \(formatted(bounds.upperBound))"
      return acceptsSystem ? "\(range), or system" : range
    case .wholeNumber(let bounds):
      return "a whole number from \(bounds.lowerBound) to \(bounds.upperBound)"
    }
  }

  private static func formatted(_ number: Double) -> String {
    String(format: "%g", number)
  }

  private static func checkNotes(in notes: KeyedDecodingContainer<ThemeFieldKey>) throws {
    let tokenNames = ThemeTokenName.allCases.map(\.rawValue)
    try refuseUnknownAndMissing(in: notes, path: notesField, known: Set(tokenNames), required: [])
    for key in notes.allKeys {
      _ = try boundedText(
        in: notes, field: key.stringValue,
        path: ThemeRefusal.fieldPath(parent: notesField, name: key.stringValue),
        maximumCharacters: Theme.maximumNoteCharacters)
    }
  }

  private static func boundedText(
    in container: KeyedDecodingContainer<ThemeFieldKey>, field: String, path: String,
    maximumCharacters: Int
  ) throws -> String {
    guard
      let text = try? container.decode(String.self, forKey: ThemeFieldKey(stringValue: field)),
      ThemeText.isVisible(text, maximumCharacters: maximumCharacters)
    else {
      throw ThemeRefusal(
        reason: .malformedValue(
          field: path,
          expectation: "visible text of 1 to \(maximumCharacters) characters"
        ))
    }
    return text
  }

}
