/// Why a theme file was refused, as a category a caller counts (datum 0.15).
public enum ThemeRefusalCategory: String, CaseIterable, Sendable {
  case fileTooLarge = "file_too_large"
  case malformedDocument = "malformed_document"
  case duplicateField = "duplicate_field"
  case unknownField = "unknown_field"
  case missingField = "missing_field"
  case unsupportedFormatVersion = "unsupported_format_version"
  case malformedValue = "malformed_value"
  case builtInName = "built_in_name"
  case unreadableFile = "unreadable_file"
}

public enum ThemeRefusalReason: Equatable, Sendable {
  case fileTooLarge(byteCount: Int)
  /// Not UTF-8 JSON holding one object.
  case malformedDocument
  case duplicateField(String)
  case unknownField(String)
  case missingField(String)
  case unsupportedFormatVersion
  case malformedValue(field: String, expectation: String)
  /// A user theme named as a built in theme is.
  case builtInName
  /// The file could not be opened or read.
  case unreadableFile
}

/// A refused theme file. It names the field and the rule broken, never the
/// value, so it can be logged and shown as it is.
public struct ThemeRefusal: Error, Equatable, Sendable, CustomStringConvertible {
  public let reason: ThemeRefusalReason

  public init(reason: ThemeRefusalReason) {
    self.reason = reason
  }

  public var category: ThemeRefusalCategory {
    switch reason {
    case .fileTooLarge: return .fileTooLarge
    case .malformedDocument: return .malformedDocument
    case .duplicateField: return .duplicateField
    case .unknownField: return .unknownField
    case .missingField: return .missingField
    case .unsupportedFormatVersion: return .unsupportedFormatVersion
    case .malformedValue: return .malformedValue
    case .builtInName: return .builtInName
    case .unreadableFile: return .unreadableFile
    }
  }

  /// The field refused, as a dotted path such as `tokens.dim_text`, or nil
  /// when the refusal is of the file as a whole.
  public var field: String? {
    switch reason {
    case .fileTooLarge, .malformedDocument, .unreadableFile:
      return nil
    case .builtInName:
      return "name"
    case .duplicateField(let field), .unknownField(let field), .missingField(let field):
      return field
    case .unsupportedFormatVersion:
      return "format_version"
    case .malformedValue(let field, _):
      return field
    }
  }

  public var description: String {
    switch reason {
    case .fileTooLarge(let byteCount):
      return
        "theme file is \(byteCount) bytes, over the limit of \(ThemeLoader.maximumFileBytes)"
    case .malformedDocument:
      return "theme file is not UTF-8 JSON holding one object"
    case .duplicateField(let field):
      return "\(field) appears more than once"
    case .unknownField(let field):
      return "\(field) is not part of the theme format"
    case .missingField(let field):
      return "\(field) is missing"
    case .unsupportedFormatVersion:
      let supported = ThemeLoader.supportedFormatVersion
      return "format_version is not supported; this panel reads version \(supported)"
    case .malformedValue(let field, let expectation):
      return "\(field) must be \(expectation)"
    case .builtInName:
      return "name is a built in theme's name; a user theme needs its own"
    case .unreadableFile:
      return "theme file could not be read"
    }
  }

  /// The longest name a refusal repeats; a name from a hostile file may be
  /// as long as the file.
  static let maximumShownNameCharacters = 64

  /// A dotted path naming a field, safe to log: a name that is long, or holds
  /// anything but letters, digits and underscores, is described by its length
  /// instead of repeated.
  static func fieldPath(parent: String, name: String) -> String {
    let isPlain =
      !name.isEmpty
      && name.unicodeScalars.count <= maximumShownNameCharacters
      && name.unicodeScalars.allSatisfy { scalar in
        scalar.isASCII
          && (scalar.properties.isAlphabetic || ("0"..."9").contains(scalar) || scalar == "_")
      }
    let shownName = isPlain ? name : "(a name of \(name.unicodeScalars.count) characters)"
    return parent.isEmpty ? shownName : "\(parent).\(shownName)"
  }
}
