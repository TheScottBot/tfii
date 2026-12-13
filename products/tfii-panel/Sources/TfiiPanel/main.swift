// The panel app's entry point. AppKit runs on the main thread, where the
// delegate is made; the app's activation policy comes from LSUIElement in
// AppBundle/Info.plist, and is set here too so a bare `swift run` also
// shows no Dock icon.

import AppKit
import TfiiPanelInterface

MainActor.assumeIsolated {
  let application = NSApplication.shared
  let delegate = PanelApplicationDelegate()
  application.delegate = delegate
  application.setActivationPolicy(.accessory)
  withExtendedLifetime(delegate) {
    application.run()
  }
}
