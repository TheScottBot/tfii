import Foundation

/// Finds a name repeated within one JSON object. `JSONDecoder` keeps the
/// first copy and drops the rest without a word, and .NET's readers differ
/// again, so a duplicate would make a theme mean different things to the two
/// panels; the format refuses it instead (shared/theme/README.md).
///
/// It reads only the structure: strings, braces, brackets and commas. Text it
/// cannot follow is left for `JSONDecoder` to refuse.
enum ThemeDuplicateFieldScan {
  /// The format nests two objects deep; anything past this is no theme.
  static let maximumDepth = 8

  private struct Container {
    let isObject: Bool
    let path: String
    var names: Set<String> = []
    var expectsName = false
    var lastName = ""
  }

  static func check(_ bytes: [UInt8]) throws(ThemeRefusal) {
    try walk(bytes) { name, hasEscape, container throws(ThemeRefusal) in
      try record(name: name, hasEscape: hasEscape, in: &container)
    }
  }

  /// Two copies of `format_version` at the root, however either is written,
  /// are refused as a duplicate before the version is read, so the file is
  /// never read as either version.
  static func checkFormatVersionIsWrittenOnce(_ bytes: [UInt8]) throws(ThemeRefusal) {
    let field = "format_version"
    var copies = 0
    do {
      try walk(bytes) { name, hasEscape, container throws(ThemeRefusal) in
        container.expectsName = false
        guard container.path.isEmpty, unescaped(name, hasEscape: hasEscape) == field else {
          return
        }
        copies += 1
        if copies > 1 {
          throw ThemeRefusal(reason: .duplicateField(field))
        }
      }
    } catch let refusal where refusal.reason == .duplicateField(field) {
      throw refusal
    } catch {
      // Nesting too deep is version 1's rule, refused after the version.
    }
  }

  /// A name as JSONDecoder reads it; nil if its escapes are not JSON.
  private static func unescaped(_ name: String, hasEscape: Bool) -> String? {
    guard hasEscape else {
      return name
    }
    return try? JSONDecoder().decode(String.self, from: Data("\"\(name)\"".utf8))
  }

  /// Calls `visitName` for each name of each object, with that object, which
  /// `visitName` must mark as no longer expecting a name.
  private static func walk(
    _ bytes: [UInt8],
    visitName: (String, Bool, inout Container) throws(ThemeRefusal) -> Void
  ) throws(ThemeRefusal) {
    var containers: [Container] = []
    var index = 0
    while index < bytes.count {
      switch bytes[index] {
      case UInt8(ascii: "\""):
        guard let (text, hasEscape, end) = string(in: bytes, openingAt: index) else {
          return
        }
        index = end
        guard let innermost = containers.last, innermost.isObject, innermost.expectsName else {
          continue
        }
        try visitName(text, hasEscape, &containers[containers.count - 1])
        continue
      case UInt8(ascii: "{"), UInt8(ascii: "["):
        guard containers.count < maximumDepth else {
          throw ThemeRefusal(reason: .malformedDocument)
        }
        let path = containers.last.map { parent in
          parent.isObject
            ? ThemeRefusal.fieldPath(parent: parent.path, name: parent.lastName) : parent.path
        }
        let isObject = bytes[index] == UInt8(ascii: "{")
        containers.append(
          Container(isObject: isObject, path: path ?? "", expectsName: isObject))
      case UInt8(ascii: "}"), UInt8(ascii: "]"):
        guard containers.popLast() != nil else {
          return
        }
      case UInt8(ascii: ","):
        if let innermost = containers.last, innermost.isObject {
          containers[containers.count - 1].expectsName = true
        }
      default:
        break
      }
      index += 1
    }
  }

  private static func record(
    name: String, hasEscape: Bool, in container: inout Container
  ) throws(ThemeRefusal) {
    let field = ThemeRefusal.fieldPath(parent: container.path, name: name)
    // Every name in the format is plain ASCII, so one written with an escape
    // is none of them, and comparing it as written could miss a duplicate.
    if hasEscape {
      throw ThemeRefusal(reason: .unknownField(field))
    }
    guard container.names.insert(name).inserted else {
      throw ThemeRefusal(reason: .duplicateField(field))
    }
    container.lastName = name
    container.expectsName = false
  }

  /// The string opening at `openingQuote`, whether it holds an escape, and the
  /// index after its closing quote; nil if it never closes or is not UTF-8.
  private static func string(
    in bytes: [UInt8], openingAt openingQuote: Int
  ) -> (text: String, hasEscape: Bool, end: Int)? {
    var index = openingQuote + 1
    var hasEscape = false
    while index < bytes.count {
      switch bytes[index] {
      case UInt8(ascii: "\\"):
        hasEscape = true
        index += 2
      case UInt8(ascii: "\""):
        guard
          let text = String(
            validating: bytes[(openingQuote + 1)..<index], as: UTF8.self)
        else {
          return nil
        }
        return (text, hasEscape, index + 1)
      default:
        index += 1
      }
    }
    return nil
  }
}
