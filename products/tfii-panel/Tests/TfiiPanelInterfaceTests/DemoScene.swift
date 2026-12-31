import AppKit

/// One frame of the demonstration, and how long it stays.
struct DemoShot {
  /// The real panel's own frame, while it is shown.
  var panel: CGImage?
  var panelSize = CGSize.zero
  /// The windows from the back to the front.
  var front: [String]
  /// The browser's tab in front, counted from zero.
  var tab: Int
  var keys: [String]
  var caption: String
  var seconds: Double
}

/// The invented desktop the panel is shown over. All of it is drawn here, and
/// nothing is read from the screen.
@MainActor
struct DemoScene {
  static let canvas = CGSize(width: 1000, height: 700)
  static let scale = 1.4

  private func colour(_ hex: Int, _ alpha: Double = 1) -> NSColor {
    NSColor(
      srgbRed: Double(hex >> 16 & 255) / 255, green: Double(hex >> 8 & 255) / 255,
      blue: Double(hex & 255) / 255, alpha: alpha)
  }

  private func fill(_ rect: CGRect, _ hex: Int, radius: Double = 0) {
    colour(hex).setFill()
    NSBezierPath(roundedRect: rect, xRadius: radius, yRadius: radius).fill()
  }

  private func write(
    _ text: String, at point: CGPoint, size: Double = 12, hex: Int = 0x2b2d3a,
    weight: NSFont.Weight = .regular, mono: Bool = false, width: Double = 900
  ) {
    let font =
      mono
      ? NSFont.monospacedSystemFont(ofSize: size, weight: weight)
      : NSFont.systemFont(ofSize: size, weight: weight)
    let style = NSMutableParagraphStyle()
    style.lineBreakMode = .byTruncatingTail
    (text as NSString).draw(
      with: CGRect(x: point.x, y: point.y, width: width, height: size * 1.5),
      options: [.usesLineFragmentOrigin, .truncatesLastVisibleLine],
      attributes: [.font: font, .foregroundColor: colour(hex), .paragraphStyle: style])
  }

  func draw(_ shot: DemoShot) -> CGImage? {
    let width = Int(Self.canvas.width * Self.scale)
    let height = Int(Self.canvas.height * Self.scale)
    guard
      let context = CGContext(
        data: nil, width: width, height: height, bitsPerComponent: 8, bytesPerRow: 0,
        space: CGColorSpace(name: CGColorSpace.sRGB)!,
        bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue)
    else { return nil }
    context.interpolationQuality = .high
    // From the top left, as the scene is described.
    context.translateBy(x: 0, y: Double(height))
    context.scaleBy(x: Self.scale, y: -Self.scale)
    NSGraphicsContext.saveGraphicsState()
    NSGraphicsContext.current = NSGraphicsContext(cgContext: context, flipped: true)
    defer { NSGraphicsContext.restoreGraphicsState() }

    fill(CGRect(origin: .zero, size: Self.canvas), 0x3b3f63)
    fill(CGRect(x: 0, y: 0, width: Self.canvas.width, height: 24), 0x2c2f4b)
    let names = [
      "calendar": "Calendar", "browser": "Firefox", "mail": "Mail", "terminal": "Terminal",
      "notes": "Notes",
    ]
    write(
      names[shot.front.last ?? ""] ?? "", at: CGPoint(x: 18, y: 4), hex: 0xffffff, weight: .bold)
    write("File    Edit    View    Window    Help", at: CGPoint(x: 90, y: 4), hex: 0xe6e7f2)
    write("Fri 2 Jan  09:41", at: CGPoint(x: 890, y: 4), hex: 0xe6e7f2)
    for name in shot.front {
      window(name, isFront: name == shot.front.last, tab: shot.tab, in: context)
    }
    if let panel = shot.panel {
      context.saveGState()
      let origin = CGPoint(
        x: (Self.canvas.width - shot.panelSize.width) / 2, y: 24 + (626 - shot.panelSize.height) / 2
      )
      context.translateBy(x: origin.x, y: origin.y + shot.panelSize.height)
      context.scaleBy(x: 1, y: -1)
      context.draw(panel, in: CGRect(origin: .zero, size: shot.panelSize))
      context.restoreGState()
    }
    // The strip that says what is happening.
    fill(CGRect(x: 0, y: 650, width: Self.canvas.width, height: 50), 0x12131c)
    write(shot.caption, at: CGPoint(x: 27, y: 663), size: 17, hex: 0xf894f8, weight: .medium)
    var right = Self.canvas.width - 27
    for key in shot.keys.reversed() {
      let label = key as NSString
      let keyWidth =
        label.size(withAttributes: [.font: NSFont.systemFont(ofSize: 14, weight: .medium)]).width
        + 26
      right -= keyWidth
      fill(CGRect(x: right, y: 660, width: keyWidth, height: 30), 0xf894f8, radius: 6)
      write(key, at: CGPoint(x: right + 13, y: 666), size: 14, hex: 0x12131c, weight: .medium)
      right -= 10
    }
    return context.makeImage()
  }

  private func window(_ name: String, isFront: Bool, tab: Int, in context: CGContext) {
    let frames: [String: CGRect] = [
      "calendar": CGRect(x: 560, y: 60, width: 400, height: 300),
      "browser": CGRect(x: 60, y: 50, width: 700, height: 450),
      "mail": CGRect(x: 30, y: 240, width: 430, height: 310),
      "terminal": CGRect(x: 470, y: 290, width: 480, height: 270),
      "notes": CGRect(x: 250, y: 130, width: 420, height: 330),
    ]
    let titles = [
      "calendar": "January", "browser": "", "mail": "Inbox", "terminal": "harbour-api: deploy",
      "notes": "Packing list",
    ]
    guard let frame = frames[name] else { return }
    let isTerminal = name == "terminal"
    context.saveGState()
    context.setShadow(
      offset: CGSize(width: 0, height: -6), blur: isFront ? 26 : 12,
      color: colour(0x000000, isFront ? 0.5 : 0.28).cgColor)
    fill(frame, isTerminal ? 0x1b1d2a : 0xfbfbfd, radius: 10)
    context.restoreGState()
    context.saveGState()
    NSBezierPath(roundedRect: frame, xRadius: 10, yRadius: 10).addClip()
    fill(
      CGRect(x: frame.minX, y: frame.minY, width: frame.width, height: 32),
      isTerminal ? 0x2a2d3f : 0xe9e9f1)
    for (index, light) in [0xff5f57, 0xfebc2e, 0x28c840].enumerated() {
      fill(
        CGRect(x: frame.minX + 13 + Double(index) * 19, y: frame.minY + 10, width: 12, height: 12),
        isFront ? light : 0xc4c5d0, radius: 6)
    }
    write(
      titles[name] ?? "", at: CGPoint(x: frame.minX + 80, y: frame.minY + 8), size: 12.5,
      hex: isTerminal ? 0xe6e7f2 : 0x3a3c4b, weight: .semibold)
    let left = frame.minX + 20
    let top = frame.minY + 48
    switch name {
    case "browser": browser(frame, tab: tab)
    case "notes":
      write("Packing list", at: CGPoint(x: left, y: top), size: 20, weight: .bold)
      for (row, line) in [
        "Passport and tickets", "Comfortable shoes", "Rain jacket, just in case",
        "Phone charger and adaptor", "Book for the train",
      ].enumerated() {
        let y = top + 40 + Double(row) * 28
        fill(
          CGRect(x: left, y: y + 1, width: 14, height: 14), row < 2 ? 0xf2b134 : 0xdfe0e8, radius: 7
        )
        write(line, at: CGPoint(x: left + 24, y: y), size: 14)
      }
    case "mail":
      for (row, line) in [
        ("Moss & Fern", "Your order is on its way"), ("Community garden", "Seed swap on Saturday"),
        ("Library", "Two books are due back"), ("Harbour team", "Notes from Monday"),
      ].enumerated() {
        let y = top + Double(row) * 58
        write(line.0, at: CGPoint(x: left, y: y), size: 13.5, weight: .semibold)
        write(line.1, at: CGPoint(x: left, y: y + 19), size: 12.5, hex: 0x6b6d7c)
        fill(CGRect(x: left, y: y + 45, width: frame.width - 40, height: 1), 0xe3e4ec)
      }
    case "terminal":
      for (row, line) in [
        ("$ ./deploy harbour-api staging", 0xe6e7f2), ("building    done in 14s", 0x9aa0bd),
        ("tests       212 passed", 0x7ee0a1), ("migrations  nothing to do", 0x9aa0bd),
        ("rollout     3 of 3 healthy", 0x7ee0a1), ("deployed to staging", 0xe6e7f2),
        ("$ ", 0xe6e7f2),
      ].enumerated() {
        write(
          line.0, at: CGPoint(x: left, y: top + Double(row) * 24), size: 13.5, hex: line.1,
          mono: true)
      }
    default:
      for day in 0..<31 {
        let cell = CGRect(
          x: left + Double((day + 3) % 7) * 52, y: top + Double((day + 3) / 7) * 46, width: 48,
          height: 42)
        fill(cell, day == 1 ? 0xffd9d6 : 0xf0f1f6, radius: 4)
        write("\(day + 1)", at: CGPoint(x: cell.minX + 6, y: cell.minY + 4), size: 11)
      }
    }
    context.restoreGState()
  }

  private func browser(_ frame: CGRect, tab: Int) {
    // Every tab, too narrow to read, but for the one in front.
    let chosenWidth = 170.0
    let narrow = (frame.width - 90 - chosenWidth) / Double(InventedThings.tabTitles.count - 1)
    var x = frame.minX + 78
    for (index, title) in InventedThings.tabTitles.enumerated() {
      let width = index == tab ? chosenWidth : narrow
      fill(
        CGRect(x: x + 1, y: frame.minY + 5, width: width - 2, height: 22),
        index == tab ? 0xffffff : 0xd5d6e2, radius: 5)
      if index == tab {
        write(title, at: CGPoint(x: x + 9, y: frame.minY + 9), size: 11, width: width - 16)
      } else {
        fill(
          CGRect(x: x + narrow / 2 - 4, y: frame.minY + 12, width: 8, height: 8),
          [0x7a8cf0, 0xf08a7a, 0x6cc4a1, 0xe0b04c, 0xb58ae0][index % 5], radius: 2)
      }
      x += width
    }
    fill(
      CGRect(x: frame.minX + 14, y: frame.minY + 40, width: frame.width - 28, height: 24), 0xeeeef5,
      radius: 7)
    let isInvoice = tab == InventedThings.invoiceTab
    write(
      isInvoice ? "mossandfern.example/invoices/0042" : "slowtravel.example/lisbon",
      at: CGPoint(x: frame.minX + 26, y: frame.minY + 45), size: 11.5, hex: 0x6b6d7c)
    let left = frame.minX + 48
    let top = frame.minY + 90
    write(
      isInvoice ? "Invoice 0042" : "Weekend in Lisbon", at: CGPoint(x: left, y: top), size: 26,
      weight: .bold)
    if isInvoice {
      write(
        "Moss & Fern, garden supplies", at: CGPoint(x: left, y: top + 38), size: 14, hex: 0x6b6d7c)
      for (row, line) in [
        ("Fern, potted, 6", "42.00"), ("Moss, tray, 2", "18.00"), ("Delivery", "5.00"),
        ("Total", "65.00"),
      ].enumerated() {
        let y = top + 82 + Double(row) * 38
        fill(CGRect(x: left, y: y - 9, width: 560, height: 1), 0xe3e4ec)
        let weight: NSFont.Weight = row == 3 ? .bold : .regular
        write(line.0, at: CGPoint(x: left, y: y), size: 15, weight: weight)
        write(line.1, at: CGPoint(x: left + 510, y: y), size: 15, weight: weight)
      }
    } else {
      write(
        "Two days, one tram and a lot of tarts", at: CGPoint(x: left, y: top + 38), size: 14,
        hex: 0x6b6d7c)
      fill(CGRect(x: left, y: top + 74, width: 560, height: 170), 0xf2c879, radius: 8)
      fill(CGRect(x: left + 380, y: top + 100, width: 70, height: 70), 0xfbe8b8, radius: 35)
      fill(CGRect(x: left, y: top + 200, width: 560, height: 44), 0x5f8fb8, radius: 8)
    }
  }
}
