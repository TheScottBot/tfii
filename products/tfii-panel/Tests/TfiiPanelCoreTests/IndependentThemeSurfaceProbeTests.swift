import Foundation
import TfiiPanelCore
import XCTest

/// Probes of the fix round's surface: the visible text rule, built in names,
/// the bounded read, version first ordering and the run time contrast check.
final class IndependentThemeSurfaceProbeTests: XCTestCase {
  private typealias Text = IndependentThemeText

  // MARK: The visible text rule against the schema

  private static func visibleTextExpression() throws -> NSRegularExpression {
    let schemaText = try ThemeFixtures.fileContents(named: "tfii-theme.schema.json")
    let schema = try XCTUnwrap(JSONSerialization.jsonObject(with: schemaText) as? [String: Any])
    let definitions = try XCTUnwrap(schema["$defs"] as? [String: Any])
    let visibleText = try XCTUnwrap(definitions["visible_text"] as? [String: Any])
    return try NSRegularExpression(pattern: try XCTUnwrap(visibleText["pattern"] as? String))
  }

  private static func schemaAccepts(_ scalarValues: [UInt32], _ expression: NSRegularExpression)
    -> Bool
  {
    var text = ""
    for value in scalarValues {
      guard let scalar = Unicode.Scalar(value) else { return false }
      text.unicodeScalars.append(scalar)
    }
    return expression.firstMatch(in: text, range: NSRange(text.startIndex..., in: text)) != nil
  }

  private static func loaderAcceptsName(_ scalarValues: [UInt32]) -> Bool {
    let text = Text.documentText(nameText: Text.escapedStringText(scalarValues))
    return (try? ThemeLoader.load(fileContents: Data(text.utf8)).get()) != nil
  }

  /// Whitespace, separators, controls, formatting and marks, and anything
  /// whose name says filler or blank: every scalar a person might read as
  /// nothing at all.
  private static func couldBeBlank(_ value: UInt32) -> Bool {
    guard let scalar = Unicode.Scalar(value) else { return false }
    let blankCategories: Set<Unicode.GeneralCategory> = [
      .spaceSeparator, .lineSeparator, .paragraphSeparator, .control, .format, .nonspacingMark,
      .enclosingMark,
    ]
    let name = scalar.properties.name ?? ""
    return scalar.properties.isWhitespace
      || blankCategories.contains(scalar.properties.generalCategory)
      || name.contains("FILLER") || name.contains("BLANK")
  }

  private static var everyBasicPlaneScalar: [UInt32] {
    (0x0000...0xFFFF).filter { value in !(0xD800...0xDFFF).contains(value) }.map(UInt32.init)
  }

  /// Every scalar of the basic plane, alone and between two letters, read as
  /// a name by the loader and matched against the schema's own pattern.
  func testTheLoaderAgreesWithTheSchemaPatternOnEveryBasicPlaneScalar() throws {
    let expression = try Self.visibleTextExpression()
    var disagreements: [String] = []
    for value in Self.everyBasicPlaneScalar {
      // Between letters, every scalar tests the forbidden set; alone, only
      // a scalar that could be taken for blank tests the space set.
      let forms =
        Self.couldBeBlank(value) ? [[value], [0x41, value, 0x42]] : [[0x41, value, 0x42]]
      for scalarValues in forms {
        let schema = Self.schemaAccepts(scalarValues, expression)
        if schema != Self.loaderAcceptsName(scalarValues) {
          disagreements.append(
            String(
              format: "U+%04X in %d scalars: schema %@", value, scalarValues.count,
              schema ? "accepts" : "refuses"))
        }
      }
    }
    XCTAssertEqual(disagreements, [], disagreements.prefix(20).joined(separator: "; "))
  }

  func testTheFontFamilyAndNotesFollowTheSameRuleAsTheName() throws {
    let expression = try Self.visibleTextExpression()
    let samples: [[UInt32]] = [
      [0x20], [0x3000], [0x41, 0x85, 0x42], [0x41, 0x202E, 0x42], [0x41, 0xFEFF, 0x42],
      [0x41, 0x20, 0x42], [0x41, 0x00A0, 0x42], [0x3164], [0x41, 0x2066, 0x42], [0x41],
    ]
    for scalarValues in samples {
      let schema = Self.schemaAccepts(scalarValues, expression)
      let fontText = Text.document(
        replacingToken: "font_family", with: Text.escapedStringText(scalarValues))
      let noteText = Text.documentText(
        trailingMembers: ["\"notes\": {\"dim_text\": \(Text.escapedStringText(scalarValues))}"])
      let label = scalarValues.map { value in String(format: "U+%04X", value) }.joined()
      XCTAssertEqual((try? Text.load(fontText).get()) != nil, schema, "font family \(label)")
      XCTAssertEqual((try? Text.load(noteText).get()) != nil, schema, "note \(label)")
    }
  }

  func testTextMadeOnlyOfSpacesIsRefused() {
    let spaces: [UInt32] = [0x20, 0xA0, 0x1680, 0x2000, 0x2005, 0x200A, 0x202F, 0x205F, 0x3000]
    for space in spaces {
      XCTAssertFalse(Self.loaderAcceptsName([space]), String(format: "U+%04X", space))
      XCTAssertFalse(Self.loaderAcceptsName([space, space, 0x3000]))
      XCTAssertTrue(Self.loaderAcceptsName([space, 0x41, space]))
    }
  }

  /// The README: visible text holds no invisible formatting character, by
  /// category (Cc, Cf, Zl, Zp) and by the listed ranges: variation selectors,
  /// tags, musical, shorthand and Egyptian format controls, U+2800.
  func testInvisibleFormattingCharactersOutsideTheListedRangesAreRefused() {
    let invisible: [UInt32] = [
      0xFE00, 0xFE0F, 0xE0001, 0xE0020, 0xE0041, 0xE007F, 0xE0100, 0xE01EF, 0x1D173, 0x1D17A,
      0x1BCA0, 0x1BCA3, 0x13430, 0x2800, 0x200D, 0x200C, 0x0600, 0x110BD, 0xE0FFF, 0x180E,
    ]
    let accepted = invisible.filter { value in Self.loaderAcceptsName([0x41, value, 0x42]) }
    XCTAssertEqual(
      accepted.map { value in String(format: "U+%04X", value) }, [],
      "invisible characters accepted in a name")
  }

  func testABrailleBlankAloneOrBesideLettersIsRefused() {
    XCTAssertFalse(Self.loaderAcceptsName([0x2800]))
    XCTAssertFalse(Self.loaderAcceptsName([0x41, 0x2800]))
  }

  /// Characterises a suggestion: refusing every format character and every
  /// variation selector also refuses names people write. A Persian name
  /// needing a zero width non joiner, an emoji joined by a zero width joiner,
  /// and a heart with its emoji presentation selector are all refused.
  func testCharacterisationNamesNeedingJoinersOrPresentationSelectorsAreRefused() {
    XCTAssertFalse(
      Self.loaderAcceptsName([0x0645, 0x06CC, 0x200C, 0x062E, 0x0648, 0x0627, 0x0645]))
    XCTAssertFalse(Self.loaderAcceptsName([0x1F469, 0x200D, 0x1F4BB]))
    XCTAssertFalse(Self.loaderAcceptsName([0x2764, 0xFE0F]))
    XCTAssertTrue(Self.loaderAcceptsName([0x2764]))
  }

  // MARK: Built in names

  private static func userThemeRefusal(named nameText: String) -> ThemeRefusal? {
    let text = Text.documentText(nameText: nameText)
    switch ThemeLoader.loadUserTheme(fileContents: Data(text.utf8)) {
    case .success:
      return nil
    case .failure(let refusal):
      return refusal
    }
  }

  func testEveryPromisedSpellingOfABuiltInNameIsRefused() {
    let spellings = [
      "\"Thyme\"", "\"thyme\"", "\"THYME\"", "\"tHyMe\"", "\" Thyme\"", "\"Thyme  \"",
      "\"\\u00a0Thyme\\u3000\"", "\"\\u2009Thyme\\u202f\"", "\"Thym\\u00e9\"", "\"Th\\u00fdme\"",
      "\"Thy\\u0301me\"", "\"\\uff34\\uff48\\uff59\\uff4d\\uff45\"", "\"System\"", "\"system\"",
      "\"SYSTEM\"", "\"\\uff33\\uff59\\uff53\\uff54\\uff45\\uff4d\"", "\"S\\u00ffst\\u00e8m\"",
      "\"\\u1680System\\u205f\"",
    ]
    for spelling in spellings {
      XCTAssertEqual(Self.userThemeRefusal(named: spelling)?.reason, .builtInName, spelling)
    }
    XCTAssertEqual(Self.userThemeRefusal(named: "\"Thyme\"")?.field, "name")
  }

  func testOtherNamesAndTheBuiltInFilesThemselvesLoad() throws {
    for spelling in ["\"Thyme Dark\"", "\"Thymes\"", "\"Systems\"", "\"My System\""] {
      XCTAssertNil(Self.userThemeRefusal(named: spelling), spelling)
    }
    XCTAssertNoThrow(try ThemeLoader.load(fileContents: ThemeFixtures.thymeFileContents()).get())
    XCTAssertNoThrow(try ThemeLoader.load(fileContents: ThemeFixtures.systemFileContents()).get())
    XCTAssertEqual(
      try? ThemeLoader.loadUserTheme(fileContents: ThemeFixtures.systemFileContents()).get(), nil)
  }

  /// A name that differs from a built in one only by an invisible scalar the
  /// visible text rule lets through reads as the built in name in a menu,
  /// which the built in name rule exists to prevent.
  func testABuiltInNameWithAnInvisibleScalarAppendedIsRefused() {
    for invisible in ["\\ufe0f", "\\udb40\\udc20", "\\ud834\\udd73"] {
      XCTAssertNotNil(Self.userThemeRefusal(named: "\"Thyme\(invisible)\""), invisible)
    }
  }

  /// Look alike letters from other scripts, small capitals, mathematical
  /// letters, rn for m and inner spaces all compare as the built in name;
  /// a Braille blank is not visible text at all.
  func testLookAlikeNamesAreRefused() {
    let lookAlikes = [
      "\"\\u0422hyme\"", "\"S\\u0443stem\"", "\"\\u03a4hyme\"",
      "\"\\u1d1b\\u029c\\u028f\\u1d0d\\u1d07\"",
      "\"\\ud835\\udc13\\ud835\\udc21\\ud835\\udc32\\ud835\\udc26\\ud835\\udc1e\"",
      "\"Thyme\\u2800\"",
      "\"Thy me\"", "\"T h y m e\"", "\"Thyrne\"", "\"\\u0405\\u0443stem\"",
    ]
    for spelling in lookAlikes {
      XCTAssertNotNil(Self.userThemeRefusal(named: spelling), spelling)
    }
  }

  // MARK: The bounded read

  private var scratchDirectory: URL!

  override func setUpWithError() throws {
    scratchDirectory = FileManager.default.temporaryDirectory.appendingPathComponent(
      "IndependentThemeSurface-\(UUID().uuidString)")
    try FileManager.default.createDirectory(at: scratchDirectory, withIntermediateDirectories: true)
  }

  override func tearDownWithError() throws {
    if let scratchDirectory {
      try? FileManager.default.removeItem(at: scratchDirectory)
    }
  }

  private func themeFile(named fileName: String, holding fileContents: Data) throws -> URL {
    let fileURL = scratchDirectory.appendingPathComponent(fileName)
    try fileContents.write(to: fileURL)
    return fileURL
  }

  private static func userThemeData() -> Data {
    Data(Text.documentText().utf8)
  }

  /// Loads on another thread, so a read that blocks fails the test instead
  /// of hanging the suite; `unblock` then releases it.
  private func load(
    _ fileURL: URL, unblock: () -> Void = {}
  ) -> Result<LoadedTheme, ThemeRefusal>? {
    let finished = DispatchSemaphore(value: 0)
    let outcome = OutcomeBox()
    DispatchQueue.global().async {
      let before = clock_gettime_nsec_np(CLOCK_THREAD_CPUTIME_ID)
      outcome.result = ThemeLoader.loadUserTheme(at: fileURL)
      outcome.processorNanoseconds = clock_gettime_nsec_np(CLOCK_THREAD_CPUTIME_ID) - before
      finished.signal()
    }
    if finished.wait(timeout: .now() + themeLoadBackstop) == .timedOut {
      unblock()
      _ = finished.wait(timeout: .now() + themeLoadBackstop)
      return nil
    }
    lastLoadProcessorNanoseconds = outcome.processorNanoseconds
    return outcome.result
  }

  /// What the last load cost, whatever else the machine was doing.
  private var lastLoadProcessorNanoseconds: UInt64 = 0

  private final class OutcomeBox: @unchecked Sendable {
    var result: Result<LoadedTheme, ThemeRefusal>?
    var processorNanoseconds: UInt64 = 0
  }

  private func category(_ result: Result<LoadedTheme, ThemeRefusal>?) -> ThemeRefusalCategory? {
    guard case .failure(let refusal) = result else { return nil }
    return refusal.category
  }

  func testARegularFileAtAndPastTheBoundIsReadAndRefusedBySize() throws {
    let atBound = try themeFile(
      named: "at.json",
      holding: Data(
        IndependentThemeProbeTests.padded(Text.documentText(), toByteCount: 16_384).utf8))
    XCTAssertNoThrow(try ThemeLoader.loadUserTheme(at: atBound).get())
    let pastBound = try themeFile(
      named: "past.json",
      holding: Data(
        IndependentThemeProbeTests.padded(Text.documentText(), toByteCount: 16_385).utf8))
    guard case .failure(let refusal) = ThemeLoader.loadUserTheme(at: pastBound) else {
      return XCTFail("a file one byte over the bound must be refused")
    }
    XCTAssertEqual(refusal.reason, .fileTooLarge(byteCount: 16_385))
  }

  func testAHugeSparseFileIsRefusedAfterReadingOnlyPastTheBound() throws {
    let fileURL = try themeFile(named: "huge.json", holding: Data())
    let writer = try FileHandle(forWritingTo: fileURL)
    try writer.truncate(atOffset: 4 << 30)
    try writer.close()
    guard case .failure(let refusal)? = load(fileURL) else {
      return XCTFail("a file of 4 GiB must be refused")
    }
    XCTAssertEqual(refusal.reason, .fileTooLarge(byteCount: 16_385), "the bytes read")
    // Copying 4 GiB out of the system takes a good part of a second.
    XCTAssertLessThan(lastLoadProcessorNanoseconds, 100_000_000)
  }

  func testMissingDirectoryLoopingAndDanglingPathsAreUnreadable() throws {
    let missing = scratchDirectory.appendingPathComponent("missing.json")
    XCTAssertEqual(category(load(missing)), .unreadableFile)
    XCTAssertEqual(category(load(scratchDirectory)), .unreadableFile)
    let first = scratchDirectory.appendingPathComponent("loop-a.json")
    let second = scratchDirectory.appendingPathComponent("loop-b.json")
    try FileManager.default.createSymbolicLink(at: first, withDestinationURL: second)
    try FileManager.default.createSymbolicLink(at: second, withDestinationURL: first)
    XCTAssertEqual(category(load(first)), .unreadableFile)
    let dangling = scratchDirectory.appendingPathComponent("dangling.json")
    try FileManager.default.createSymbolicLink(at: dangling, withDestinationURL: missing)
    XCTAssertEqual(category(load(dangling)), .unreadableFile)
  }

  func testAFileWithoutReadPermissionIsUnreadable() throws {
    try XCTSkipIf(getuid() == 0, "root reads any file")
    let fileURL = try themeFile(named: "locked.json", holding: Self.userThemeData())
    try FileManager.default.setAttributes([.posixPermissions: 0o000], ofItemAtPath: fileURL.path)
    defer {
      try? FileManager.default.setAttributes(
        [.posixPermissions: 0o600], ofItemAtPath: fileURL.path)
    }
    XCTAssertEqual(category(load(fileURL)), .unreadableFile)
  }

  func testSymbolicLinksAreFollowedAndSpecialFilesAreUnreadable() throws {
    let target = try themeFile(named: "target.json", holding: Self.userThemeData())
    let link = scratchDirectory.appendingPathComponent("link.json")
    try FileManager.default.createSymbolicLink(at: link, withDestinationURL: target)
    XCTAssertNoThrow(try load(link)?.get())
    let zeroLink = scratchDirectory.appendingPathComponent("zero.json")
    try FileManager.default.createSymbolicLink(
      at: zeroLink, withDestinationURL: URL(fileURLWithPath: "/dev/zero"))
    XCTAssertEqual(category(load(zeroLink)), .unreadableFile)
    for devicePath in ["/dev/urandom", "/dev/null", "/dev/zero", "/dev/tty"] {
      XCTAssertEqual(
        category(load(URL(fileURLWithPath: devicePath))), .unreadableFile,
        devicePath)
    }
    let directoryLink = scratchDirectory.appendingPathComponent("folder.json")
    try FileManager.default.createSymbolicLink(
      at: directoryLink, withDestinationURL: scratchDirectory)
    XCTAssertEqual(category(load(directoryLink)), .unreadableFile)
  }

  /// A FIFO in the configuration folder, with nothing writing to it, must
  /// be refused rather than block the panel's read for ever (datum 0.10:
  /// every operation that can fail is checked and surfaced; 0.15: a fault is
  /// visible, not silent).
  func testAFifoWithNoWriterIsRefusedPromptly() throws {
    let fifoURL = scratchDirectory.appendingPathComponent("fifo.json")
    XCTAssertEqual(mkfifo(fifoURL.path, 0o600), 0)
    let result = load(fifoURL) {
      // Opening the write end releases a reader blocked in open; closing it
      // then gives the reader end of file.
      let writeEnd = open(fifoURL.path, O_WRONLY | O_NONBLOCK)
      if writeEnd >= 0 { close(writeEnd) }
    }
    XCTAssertNotNil(result, "reading a FIFO with no writer blocked for 3 seconds")
    XCTAssertEqual(category(result), .unreadableFile)
  }

  func testAFifoBehindASymbolicLinkIsRefusedPromptly() throws {
    let fifoURL = scratchDirectory.appendingPathComponent("hidden-fifo")
    XCTAssertEqual(mkfifo(fifoURL.path, 0o600), 0)
    let link = scratchDirectory.appendingPathComponent("theme.json")
    try FileManager.default.createSymbolicLink(at: link, withDestinationURL: fifoURL)
    let result = load(link) {
      let writeEnd = open(fifoURL.path, O_WRONLY | O_NONBLOCK)
      if writeEnd >= 0 { close(writeEnd) }
    }
    XCTAssertNotNil(result, "reading a FIFO through a link blocked for 3 seconds")
    XCTAssertEqual(category(result), .unreadableFile)
  }

  func testAFifoWithAWriterHoldingItOpenIsStillUnreadable() throws {
    let fifoURL = scratchDirectory.appendingPathComponent("busy-fifo")
    XCTAssertEqual(mkfifo(fifoURL.path, 0o600), 0)
    // A reader opened without waiting lets the write end open too.
    let holdingReader = open(fifoURL.path, O_RDONLY | O_NONBLOCK)
    let writeEnd = open(fifoURL.path, O_WRONLY | O_NONBLOCK)
    defer {
      close(writeEnd)
      close(holdingReader)
    }
    XCTAssertGreaterThanOrEqual(writeEnd, 0)
    XCTAssertEqual(category(load(fifoURL)), .unreadableFile)
  }

  func testOfferingAnUnreadableFileKeepsTheLastGoodTheme() throws {
    let thyme = try ThemeFixtures.loaded(ThemeFixtures.thymeFileContents())
    var selection = ThemeSelection(startingWith: thyme)
    let outcome = selection.offer(themeFileAt: scratchDirectory.appendingPathComponent("none"))
    XCTAssertEqual(outcome, .refused(ThemeRefusal(reason: .unreadableFile)))
    XCTAssertEqual(selection.current, thyme)
    let good = try themeFile(named: "good.json", holding: Self.userThemeData())
    guard case .applied = selection.offer(themeFileAt: good) else {
      return XCTFail("a good user theme file must be applied")
    }
    XCTAssertEqual(selection.current.theme.name, "Probe")
  }

  // MARK: Version first

  func testALaterVersionIsCountedAsOneWhateverElseTheFileBreaks() {
    let version = "2"
    let laterFiles: [(String, String)] = [
      (
        "duplicate token",
        Text.documentText(
          formatVersionText: version,
          tokensText: Text.tokensText(appending: ["\"visible_rows\": 2"]))
      ),
      (
        "duplicate name",
        Text.documentText(
          formatVersionText: version, trailingMembers: ["\"name\": \"B\""])
      ),
      (
        "escaped name",
        Text.documentText(
          formatVersionText: version, trailingMembers: ["\"no\\u0074es\": {}"])
      ),
      (
        "unknown field",
        Text.documentText(
          formatVersionText: version, trailingMembers: ["\"palette\": {}"])
      ),
      (
        "unknown token",
        Text.documentText(
          formatVersionText: version, tokensText: Text.tokensText(appending: ["\"x\": 1"]))
      ),
      (
        "missing token",
        Text.documentText(
          formatVersionText: version, tokensText: Text.tokensText(removing: ["panel_fill"]))
      ),
      ("tokens not an object", Text.documentText(formatVersionText: version, tokensText: "[]")),
      (
        "malformed value",
        Text.documentText(
          formatVersionText: version, tokensText: Text.tokensText(replacing: ["dim_text": "1"]))
      ),
      ("invisible name", Text.documentText(formatVersionText: version, nameText: "\"\\u202e\"")),
      (
        "deep nesting",
        Text.documentText(
          formatVersionText: version,
          trailingMembers: [
            "\"notes\": " + String(repeating: "[", count: 20)
              + String(repeating: "]", count: 20)
          ])
      ),
      ("version last", "{\"name\": \"A\", \"tokens\": {}, \"format_version\": 2}"),
      ("version written 2.0", Text.documentText(formatVersionText: "2.0")),
      ("only the version", "{\"format_version\": 2}"),
    ]
    for (label, text) in laterFiles {
      XCTAssertEqual(Text.refusal(text)?.category, .unsupportedFormatVersion, label)
    }
    // Through the user path too, with a built in name.
    let builtInNamed = Text.documentText(formatVersionText: version, nameText: "\"Thyme\"")
    guard
      case .failure(let refusal) = ThemeLoader.loadUserTheme(
        fileContents: Data(builtInNamed.utf8))
    else {
      return XCTFail("a later version must be refused")
    }
    XCTAssertEqual(refusal.category, .unsupportedFormatVersion)
  }

  func testOnlySizeAndEncodingComeBeforeTheVersion() {
    let later = Text.documentText(formatVersionText: "2")
    XCTAssertEqual(
      Text.refusal(IndependentThemeProbeTests.padded(later, toByteCount: 16_385))?.category,
      .fileTooLarge)
    XCTAssertEqual(
      Text.refusal(Data([0xEF, 0xBB, 0xBF] + Array(later.utf8)))?.category, .malformedDocument)
    XCTAssertEqual(
      Text.refusal(Data(Array(later.utf8) + [0xFF]))?.category, .malformedDocument)
  }

  /// The README: format_version written twice, in any order and either way
  /// of writing the name, is a duplicate, since it gives no one version.
  func testARepeatedFormatVersionIsADuplicateInEveryOrderAndSpelling() {
    let laterFirst =
      "{\"format_version\": 2, \"format_version\": 1, \"name\": \"A\", \"tokens\": {}}"
    let laterSecond =
      "{\"format_version\": 1, \"format_version\": 2, \"name\": \"A\", \"tokens\": {}}"
    let escapedSecond =
      "{\"format_version\": 1, \"format\\u005fversion\": 2, \"name\": \"A\", \"tokens\": {}}"
    let escapedFirst =
      "{\"format\\u005fversion\": 2, \"format_version\": 1, \"name\": \"A\", \"tokens\": {}}"
    let bothLater = "{\"format_version\": 2, \"format_version\": 2}"
    for text in [laterFirst, laterSecond, escapedSecond, escapedFirst, bothLater] {
      XCTAssertEqual(Text.refusal(text)?.category, .duplicateField, text)
    }
  }

  // MARK: Run time contrast

  private static let thymeColours: [ThemeTokenName: ThemeColour] = [
    .panelFill: ThemeColour(red: 0x12, green: 0x13, blue: 0x1C),
    .primaryText: ThemeColour(red: 0xF8, green: 0x94, blue: 0xF8),
    .secondaryText: ThemeColour(red: 0xE4, green: 0x8B, blue: 0xE6),
    .dimText: ThemeColour(red: 0xD5, green: 0x83, blue: 0xD7),
    .dividerColour: ThemeColour(red: 0xD5, green: 0x99, blue: 0xD7),
    .selectionFill: ThemeColour(red: 0xF8, green: 0x94, blue: 0xF8),
    .selectionText: ThemeColour(red: 0x12, green: 0x13, blue: 0x1C),
    .outlineColour: ThemeColour(red: 0xF5, green: 0x9E, blue: 0xF3),
    .glowColour: ThemeColour(red: 0xF5, green: 0x9E, blue: 0xF3),
  ]

  private static let thymeSizes: [ThemeTokenName: Double] = [
    .queryFontSize: 18, .titleFontSize: 17, .detailFontSize: 14,
  ]

  private func systemTheme() throws -> Theme {
    try ThemeFixtures.loaded(ThemeFixtures.systemFileContents()).theme
  }

  func testSystemResolvedToThymesValuesGivesThymesReport() throws {
    let thymeReport = try ThemeFixtures.loaded(ThemeFixtures.thymeFileContents()).contrast
    let report = ThemeContrast.check(
      try systemTheme(), platformColours: Self.thymeColours, platformFontSizes: Self.thymeSizes)
    XCTAssertEqual(report, thymeReport)
    XCTAssertEqual(report.skipped, [])
  }

  func testAPairIsCheckedOnlyWhenBothItsSidesAreResolved() throws {
    let onlyFill = ThemeContrast.check(
      try systemTheme(), platformColours: [.panelFill: Self.thymeColours[.panelFill]!],
      platformFontSizes: [:])
    XCTAssertEqual(onlyFill.skipped.count, 7)
    let fillAndPrimary = ThemeContrast.check(
      try systemTheme(),
      platformColours: [
        .panelFill: Self.thymeColours[.panelFill]!, .primaryText: Self.thymeColours[.primaryText]!,
      ],
      platformFontSizes: [:])
    XCTAssertEqual(fillAndPrimary.skipped.count, 6)
    let primary = fillAndPrimary.findings.first { finding in finding.foreground == .primaryText }
    XCTAssertEqual(primary?.requirement, .normalText)
    if case .meets = primary?.verdict {} else { XCTFail(String(describing: primary)) }
  }

  func testAnUnresolvedSizeCountsAsNormalTextEvenWhenItsPartnerIsLarge() throws {
    let lowColours = Self.thymeColours.merging([
      .primaryText: ThemeColour(red: 0x7D, green: 0x7D, blue: 0x7D)
    ]) {
      _, replacement in replacement
    }
    let partly = ThemeContrast.check(
      try systemTheme(), platformColours: lowColours, platformFontSizes: [.queryFontSize: 30])
    let partlyPrimary = partly.findings.first { finding in finding.foreground == .primaryText }
    XCTAssertEqual(partlyPrimary?.requirement, .normalText)
    XCTAssertEqual(partly.warnings.map(\.foreground), [.primaryText])
    let fully = ThemeContrast.check(
      try systemTheme(), platformColours: lowColours,
      platformFontSizes: [.queryFontSize: 30, .titleFontSize: 24])
    XCTAssertEqual(fully.findings.first?.requirement, .largeText)
    XCTAssertEqual(fully.warnings, [])
  }

  func testPlatformValuesNeverReplaceAThemesOwnValues() throws {
    let thyme = try ThemeFixtures.loaded(ThemeFixtures.thymeFileContents())
    let white = ThemeColour(red: 0xFF, green: 0xFF, blue: 0xFF)
    let everyColourWhite = Dictionary(
      uniqueKeysWithValues: ThemeTokenName.allCases.map { token in (token, white) })
    let everySizeLarge = Dictionary(
      uniqueKeysWithValues: ThemeTokenName.allCases.map { token in (token, 72.0) })
    XCTAssertEqual(
      ThemeContrast.check(
        thyme.theme, platformColours: everyColourWhite, platformFontSizes: everySizeLarge),
      thyme.contrast)
    // Keys of the wrong kind resolve nothing.
    let system = try systemTheme()
    let wrongKinds = ThemeContrast.check(
      system, platformColours: [.queryFontSize: white, .panelWidth: white],
      platformFontSizes: [.panelFill: 30, .primaryText: 30])
    XCTAssertEqual(wrongKinds, ThemeContrast.check(system))
    XCTAssertEqual(
      ThemeContrast.check(system, platformColours: [:], platformFontSizes: [:]),
      ThemeContrast.check(system))
  }

  // MARK: Every refusal category

  func testEveryRefusalCategoryCanBeReachedAndHasAFieldUnlessTheWholeFileIsRefused() throws {
    var refusals: [ThemeRefusal] = IndependentThemeProbeTests.refusedFiles.compactMap {
      fileContents in
      guard case .failure(let refusal) = ThemeLoader.load(fileContents: fileContents) else {
        return nil
      }
      return refusal
    }
    let more: [Result<LoadedTheme, ThemeRefusal>] = [
      ThemeLoader.load(fileContents: Data(repeating: 0x20, count: 16_385)),
      ThemeLoader.load(
        fileContents: Data(Text.documentText(trailingMembers: ["\"name\": \"x\""]).utf8)),
      ThemeLoader.load(
        fileContents: Data(
          Text.documentText(tokensText: Text.tokensText(removing: ["dim_text"])).utf8)),
      ThemeLoader.loadUserTheme(fileContents: try ThemeFixtures.thymeFileContents()),
      ThemeLoader.loadUserTheme(at: scratchDirectory.appendingPathComponent("none.json")),
    ]
    for result in more {
      if case .failure(let refusal) = result { refusals.append(refusal) }
    }
    var categoriesSeen = Set<ThemeRefusalCategory>()
    for refusal in refusals {
      categoriesSeen.insert(refusal.category)
      XCTAssertFalse(refusal.description.isEmpty)
      switch refusal.category {
      case .fileTooLarge, .malformedDocument, .unreadableFile:
        XCTAssertNil(refusal.field, refusal.description)
      default:
        XCTAssertNotNil(refusal.field, refusal.description)
      }
    }
    XCTAssertEqual(categoriesSeen, Set(ThemeRefusalCategory.allCases))
  }
}
