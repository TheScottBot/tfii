// Start at login through the system's login item service, as Thyme's tray
// does (internal/desktop, SMAppService.mainAppService): it registers the
// app bundle itself, so it works only from an installed .app (WE10).

import ServiceManagement
import TfiiPanelModel

@MainActor
public final class SystemLoginItem: LoginItemControl {
  public init() {}

  public func state() -> StartAtLoginState {
    switch SMAppService.mainApp.status {
    case .enabled: .on
    case .notRegistered: .off
    case .requiresApproval: .unknown(explanation: "waiting for approval in System Settings")
    case .notFound: .unknown(explanation: "only an installed app can start at login")
    @unknown default: .unknown(explanation: "the system reported a state this app does not know")
    }
  }

  public func set(enabled: Bool) -> String? {
    do {
      if enabled {
        try SMAppService.mainApp.register()
      } else {
        try SMAppService.mainApp.unregister()
      }
    } catch {
      return error.localizedDescription
    }
    if SMAppService.mainApp.status == .requiresApproval {
      // Approval is the user's to give; the settings pane is opened for it.
      SMAppService.openSystemSettingsLoginItems()
    }
    return nil
  }
}
