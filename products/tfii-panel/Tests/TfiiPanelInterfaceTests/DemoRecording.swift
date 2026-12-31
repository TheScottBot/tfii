import AppKit
import ImageIO
import TfiiPanelCore
import TfiiPanelModel
import TfiiProtocol
import UniformTypeIdentifiers
import XCTest

@testable import TfiiPanelInterface

/// Makes the README's demonstration: the real panel, asking a real daemon that
/// holds only invented things, over a desktop DemoScene draws. Nothing is shown
/// on the screen or read from it. scripts/record-demo.sh runs it; any other run
/// of the tests skips it.
@MainActor
final class DemoRecording: UnseenWindowsTestCase {
  private let tapped = ["right ⌘", "right ⌘"]
  private var shots: [DemoShot] = []
  private var windows = ["calendar", "browser", "mail", "terminal", "notes"]
  private var tab = 0

  func testRecord() async throws {
    let environment = ProcessInfo.processInfo.environment
    guard let socketPath = environment["TFII_DEMO_SOCKET"],
      let outputPath = environment["TFII_DEMO_OUTPUT"]
    else {
      throw XCTSkip("scripts/record-demo.sh makes the demonstration")
    }
    _ = NSApplication.shared
    let connector = UnixSocketConnector(socketPath: socketPath)
    let providers = [InventedThings.browser, InventedThings.windows]
    var streams: [any DaemonByteStream] = []
    defer { for stream in streams { stream.close() } }
    for provider in providers {
      let stream = try await connector.connect()
      streams.append(stream)
      try await provider.start(on: stream)
    }
    let client = try await connectedClient(connector, holding: providers)

    let viewModel = PanelViewModel(client: client, log: PanelLog { _ in })
    let controller = try UnseenWindows.drawnPanel(
      viewModel: viewModel, pointerLocation: UnseenWindows.sharpestScreenMiddle)

    await play(viewModel, controller)
    await client.stop()
    let focusedTabs = await InventedThings.browser.focused
    let focusedWindows = await InventedThings.windows.focused
    XCTAssertEqual(focusedTabs, ["tab-\(InventedThings.invoiceTab)"])
    XCTAssertEqual(focusedWindows, ["terminal"])
    try write(to: URL(fileURLWithPath: outputPath))
  }

  /// A client of the daemon, once the daemon holds everything the providers
  /// published.
  private func connectedClient(
    _ connector: UnixSocketConnector, holding providers: [InventedProvider]
  ) async throws -> ReconnectingDaemonClient {
    let client = ReconnectingDaemonClient(
      connector: connector, clientName: try ClientName("tfii-panel"), sleep: sleepInRealTime,
      log: PanelLog { _ in })
    let (happenings, tell) = AsyncStream<Void>.makeStream()
    await client.start(
      onLinkStateChange: { _ in tell.yield() }, onThingsChanged: { tell.yield() })
    let expected = providers.reduce(0) { total, provider in total + provider.things.count }
    for await _ in happenings {
      if case .success(let answer) = await client.search(try Query("")),
        answer.results.count == expected
      {
        break
      }
    }
    return client
  }

  // MARK: The story

  private func play(_ viewModel: PanelViewModel, _ controller: DrawnPanelController) async {
    func shoot(_ seconds: Double, keys: [String] = [], caption: String) {
      var shot = DemoShot(
        front: windows, tab: tab, keys: keys, caption: caption, seconds: seconds)
      if viewModel.isShown, let contents = controller.panelView.layer?.contents {
        shot.panel = (contents as! CGImage)
        shot.panelSize = controller.panelView.frame.size
      }
      shots.append(shot)
    }
    func find(_ query: String, caption: String, bringing window: String) async {
      for end in 1...query.count {
        await viewModel.queryChanged(to: String(query.prefix(end)))
        shoot(end == query.count ? 0.9 : 0.13, caption: caption)
      }
      shoot(0.45, keys: ["return"], caption: "Press Return")
      await viewModel.confirm()
      XCTAssertFalse(viewModel.isShown)
      windows.removeAll { $0 == window }
      windows.append(window)
    }

    let tapCaption = "Double tap right Command"
    shoot(
      1.1, caption: "\(InventedThings.tabTitles.count) tabs open. Where is that invoice?")
    shoot(0.18, keys: [tapped[0]], caption: tapCaption)
    shoot(0.12, caption: tapCaption)
    shoot(0.25, keys: tapped, caption: tapCaption)
    await viewModel.summon(by: .trigger)
    shoot(0.8, keys: tapped, caption: tapCaption)
    await find("invoice", caption: "Type a few letters", bringing: "browser")
    tab = InventedThings.invoiceTab
    shoot(
      2.2, caption: "You are there: tab \(tab + 1) of \(InventedThings.tabTitles.count)")

    let windowCaption = "Windows too"
    shoot(0.18, keys: [tapped[0]], caption: windowCaption)
    shoot(0.12, caption: windowCaption)
    await viewModel.summon(by: .trigger)
    shoot(0.6, keys: tapped, caption: windowCaption)
    await find("deploy", caption: windowCaption, bringing: "terminal")
    shoot(2.2, caption: "The fuck is it? There it is.")
  }

  private func write(to output: URL) throws {
    let destination = try XCTUnwrap(
      CGImageDestinationCreateWithURL(
        output as CFURL, UTType.gif.identifier as CFString, shots.count, nil))
    // A loop count of zero is without end.
    CGImageDestinationSetProperties(
      destination,
      [kCGImagePropertyGIFDictionary: [kCGImagePropertyGIFLoopCount: 0]] as CFDictionary)
    for shot in shots {
      CGImageDestinationAddImage(
        destination, try XCTUnwrap(DemoScene().draw(shot)),
        [
          kCGImagePropertyGIFDictionary: [
            kCGImagePropertyGIFUnclampedDelayTime: shot.seconds,
            kCGImagePropertyGIFDelayTime: shot.seconds,
          ]
        ] as CFDictionary)
    }
    XCTAssertTrue(CGImageDestinationFinalize(destination))
  }
}
