import AppKit
import CTfiiDrawnPanelFFI
import CoreText
import TfiiPanelCore
import TfiiPanelModel
import XCTest

@testable import TfiiPanelInterface

/// The fonts the drawn panel gathers through CoreText (section 13): every
/// character some installed font can draw is seen, whatever was shown before
/// it, and none is taken from a font the library cannot draw from.
@MainActor
final class DrawnPanelFontFilesTests: XCTestCase {
  /// One session of the panel in a theme: its fonts, kept from one frame to
  /// the next, and a renderer.
  @MainActor
  private struct Session {
    let fonts: DrawnPanelFontFiles
    private let theme: TfiiDrawnPanelTheme
    private let renderer: DrawnPanelRenderer

    init(theme: BuiltInTheme, languages: [String] = ["en"]) throws {
      _ = NSApplication.shared
      renderer = DrawnPanelRenderer()
      let appearance = try XCTUnwrap(NSAppearance(named: .aqua))
      let loaded = try PanelResources.loadBuiltInTheme(theme).get().theme
      let styleSheet = PanelStyleSheet(theme: loaded, preferences: .none)
      fonts = try DrawnPanelFontFiles.load(for: styleSheet.titleFont, languages: languages).get()
      self.theme = TfiiDrawnPanelTheme(styleSheet: styleSheet, appearance: appearance)
    }

    /// A frame with one title, its fonts gathered as the panel gathers them.
    func draw(_ title: String) throws -> (pixels: Data, report: TfiiDrawnPanelReport) {
      fonts.cover(title)
      let row = DrawnPanelRowContent(
        title: title, detail: "", neighbours: "", unavailable: false, iconPixels: nil)
      let content = DrawnPanelContent(
        query: "", markedText: "", queryAfterMarked: "", placeholder: "", resultCount: "",
        rows: [row], iconSidePixels: 0, selectedRow: nil, scrollAnchorRow: 0, notices: [])
      let frame = try renderer.render(theme: theme, fonts: fonts, content: content, scale: 1).get()
      return (try XCTUnwrap(frame.image.dataProvider?.data as Data?), frame.report)
    }
  }

  /// Titles whose every character must be seen, in each script.
  private static let seenTitles = [
    "Latin": "Quarterly report, final (2026) & -> fi",
    "Cyrillic": "Квартальный отчёт",
    "Greek": "Ελληνικά ἀρχὴ ΐ",
    "accents": "Cafe\u{301} mélange Åse Tiếng Việt x\u{323}\u{307}",
    "simplified Chinese": "会议记录草稿，直骨",
    "traditional Chinese": "會議紀錄草稿「直骨」",
    "Japanese": "会議の議事録、カタカナ ｶﾞ",
    "Korean": "한국어 회의",
    "Arabic": "تقرير الربع السنوي مُحَمَّد",
    "Hebrew": "שלום עולם שָׁלוֹם",
    "Thai": "รายงาน น้ำ ที่",
    "Devanagari": "तिमाही रिपोर्ट क्षत्रिय",
    "Tamil": "காலாண்டு அறிக்கை",
    "emoji": "🚀✅👩🏽‍💻👨‍👩‍👧🏳️‍🌈🇬🇧1️⃣❤️",
  ]

  /// The library's counts say what it knows; the pixels say what is seen.
  /// So each character is drawn as a title by itself, from the fonts the
  /// panel gathers, and must change the frame.
  func testEveryCharacterOfEveryScriptShowsInkInTheFrame() throws {
    for theme in [BuiltInTheme.thyme, .system] {
      let session = try Session(theme: theme)
      let blank = try session.draw(" ").pixels
      for (script, title) in Self.seenTitles {
        for text in [title] + title.filter({ !$0.isWhitespace }).map(String.init) {
          let drawn = try session.draw(text)
          let place = "\(theme), \(script): \(text)"
          XCTAssertNotEqual(drawn.pixels, blank, "\(place) shows nothing")
          XCTAssertEqual(drawn.report.missing_glyphs, 0, "\(place) is an empty box")
          XCTAssertEqual(drawn.report.undrawable_glyphs, 0, place)
          XCTAssertEqual(drawn.report.unreadable_fallback_fonts, 0, place)
        }
      }
    }
  }

  /// CoreText's answer for a character no font has is `LastResort`, which has
  /// a box for every character there is: held, it would draw all that follows.
  /// Terminals title their windows with icons that only some fonts have.
  func testACharacterNoFontHasLeavesTheTextAfterItDrawn() throws {
    for theme in [BuiltInTheme.thyme, .system] {
      let session = try Session(theme: theme)
      let icons = "\u{f120} \u{e5ff} \u{e700} \u{10fffd}"
      XCTAssertEqual(try session.draw(icons).report.missing_glyphs, 4, "\(theme)")
      for title in ["会议记录", "회의", "ประชุม", "会議の"] {
        let after = try session.draw(title)
        XCTAssertEqual(after.report.missing_glyphs, 0, "\(theme): \(title)")
        let alone = try Session(theme: theme).draw(title)
        XCTAssertEqual(after.pixels, alone.pixels, "\(theme): \(title)")
      }
      let held = session.fonts.fallbackPostScriptNames
      XCTAssertFalse(held.contains { $0.contains("LastResort") }, "\(theme): \(held)")
      XCTAssertEqual(try session.draw(icons).report.missing_glyphs, 4, "\(theme)")
    }
  }

  /// CoreText is slow to say that nothing has a character, and a title stays
  /// for many frames.
  func testCoreTextIsAskedForACharacterOnce() throws {
    let fonts = try Session(theme: .system).fonts
    var asked: [String] = []
    let findFont = fonts.findFont
    fonts.findFont = { text in
      asked.append(text)
      return findFont(text)
    }
    for title in ["\u{f120} 会", "\u{f120} 会", "会 \u{f120}"] {
      fonts.cover(title)
    }
    XCTAssertEqual(asked.sorted(), ["会", "\u{f120}"])
  }

  /// In CoreText's lists only `PingFang` has these, and it cannot be drawn.
  func testCharactersOnlyAnotherInstalledFontHasAreDrawn() throws {
    for theme in [BuiltInTheme.thyme, .system] {
      let session = try Session(theme: theme)
      for title in ["㋀㋋", "㏠㏾", "㇀"] {
        let report = try session.draw(title).report
        XCTAssertEqual(report.missing_glyphs, 0, "\(theme): \(title)")
      }
    }
  }

  /// One of the fonts opened for those has most scripts, and is still the
  /// last looked in.
  func testAFontForARareCharacterLeavesOtherTextInItsOwnFonts() throws {
    for theme in [BuiltInTheme.thyme, .system] {
      let session = try Session(theme: theme)
      XCTAssertEqual(try session.draw("㋀").report.missing_glyphs, 0, "\(theme)")
      for title in ["会议记录", "会議の", "회의", "ประชุม", "㋀ 会"] {
        let after = try session.draw(title)
        let alone = try Session(theme: theme).draw(title)
        XCTAssertEqual(after.pixels, alone.pixels, "\(theme): \(title)")
        XCTAssertEqual(after.report.missing_glyphs, 0, "\(theme): \(title)")
      }
    }
  }

  /// What a private character means is known only to the font it is written
  /// for: the fonts opened for rare characters, which have signs of their own
  /// for many, are not opened for one.
  func testAPrivateCharacterIsNotLookedForInOtherFonts() throws {
    for theme in [BuiltInTheme.thyme, .system] {
      let fonts = try Session(theme: theme).fonts
      fonts.cover((0xe000...0xf8ff).compactMap(Unicode.Scalar.init).map(String.init).joined())
      let held = fonts.fallbackPostScriptNames
      for name in ["STHeitiSC-Light", "STSongti-TC-Regular", "ArialUnicodeMS"] {
        XCTAssertFalse(held.contains(name), "\(theme): \(name)")
      }
    }
  }

  /// A mark the font of its letter lacks is found as any character is.
  func testAMarkItsLettersFontLacksIsDrawn() throws {
    for theme in [BuiltInTheme.thyme, .system] {
      let session = try Session(theme: theme)
      let unmarked = try session.draw("ab").pixels
      for mark in ["\u{20d7}", "\u{0487}", "\u{0730}"] {
        let drawn = try session.draw("a\(mark)b")
        let place = "\(theme): U+\(String(mark.unicodeScalars.first!.value, radix: 16))"
        XCTAssertEqual(drawn.report.missing_glyphs, 0, place)
        XCTAssertNotEqual(drawn.pixels, unmarked, place)
      }
    }
  }

  /// Chinese and Japanese write some of the same characters differently.
  func testHanCharactersHaveTheFormsOfTheUsersLanguage() throws {
    for theme in [BuiltInTheme.thyme, .system] {
      func firstHiragino(_ languages: [String]) throws -> String? {
        let fonts = try Session(theme: theme, languages: languages).fonts
        fonts.cover("直骨")
        return fonts.fallbackPostScriptNames.first { $0.hasPrefix("Hiragino") }
      }
      for languages in [
        ["zh-Hans-CN", "en"], ["en", "zh-Hans", "ja"], ["zh-Hant-TW"], ["yue-Hant-HK"],
      ] {
        XCTAssertEqual(try firstHiragino(languages), "HiraginoSansGB-W3", "\(theme) \(languages)")
      }
      for languages in [["ja-JP", "zh-Hans"], ["en"]] {
        XCTAssertEqual(try firstHiragino(languages), "HiraginoSans-W3", "\(theme) \(languages)")
      }
    }
  }

  /// The library refuses a frame with more fallback fonts than its bound.
  func testNoMoreFontsAreHeldThanTheLibraryTakes() throws {
    let session = try Session(theme: .system)
    var others = ["Helvetica Neue", "Avenir Next", "Avenir Next Condensed", "Apple SD Gothic Neo"]
      .flatMap { family in
        NSFontManager.shared.availableMembers(ofFontFamily: family) ?? []
      }
      .compactMap { member in member.first as? String }
      .map { name in CTFontCreateWithName(name as CFString, 13, nil) }
    XCTAssertGreaterThan(others.count, 40)
    session.fonts.findFont = { _ in
      others.popLast() ?? CTFontCreateWithName("Menlo" as CFString, 13, nil)
    }
    let unknown = (0..<80).compactMap { Unicode.Scalar(0xf0000 + $0) }.map(String.init).joined()
    let report = try session.draw(unknown).report
    XCTAssertEqual(report.unreadable_fallback_fonts, 0)
    XCTAssertEqual(
      session.fonts.fallbackPostScriptNames.count, DrawnPanelFontFiles.maximumFallbacks)
  }

  /// Which fonts the library draws from: those with outlines or colour images
  /// in a table it reads. `PingFang` on macOS 27 has neither.
  func testAFontIsHeldOnlyWithATableTheLibraryDrawsFrom() throws {
    for (table, isDrawn) in [
      (kCTFontTableGlyf, true), (kCTFontTableCFF, true), (kCTFontTableCFF2, true),
      (kCTFontTableSbix, true), (kCTFontTableCBDT, true), (0x6876_676c, false),
    ] {
      var tags = [kCTFontTableCmap, table].map { UnsafeRawPointer(bitPattern: UInt($0)) }
      let tables = try XCTUnwrap(CFArrayCreate(nil, &tags, tags.count, nil))
      XCTAssertEqual(DrawnPanelFontFiles.hasDrawnTable(tables), isDrawn, "\(table)")
    }
    for theme in [BuiltInTheme.thyme, .system] {
      let fonts = try Session(theme: theme, languages: ["zh-Hans"]).fonts
      fonts.cover("会㋀")
      XCTAssertFalse(fonts.fallbackPostScriptNames.isEmpty)
      for held in fonts.coreTextFonts {
        let tables = try XCTUnwrap(CTFontCopyAvailableTables(held, []))
        XCTAssertTrue(DrawnPanelFontFiles.hasDrawnTable(tables), "\(theme): \(held)")
      }
    }
  }
}
