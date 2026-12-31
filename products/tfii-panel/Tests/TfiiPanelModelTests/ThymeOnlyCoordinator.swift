import Foundation
import TfiiPanelCore
import TfiiPanelModel

/// A coordinator over the given settings storage and login item with the
/// Thyme theme alone, as each launch of the app makes one.
@MainActor
func thymeOnlyCoordinator(
  storage: any PanelSettingsStorage, loginItem: any LoginItemControl,
  viewModel: PanelViewModel? = nil,
  systemVersion: OperatingSystemVersion = OperatingSystemVersion(
    majorVersion: 27, minorVersion: 3, patchVersion: 0),
  openSettingsPage: @escaping @MainActor (String) -> Bool = { _ in false }
) throws -> PanelCoordinator {
  PanelCoordinator(
    viewModel: viewModel ?? PanelViewModel(client: PanelClientDouble(), log: PanelLog { _ in }),
    settingsStore: PanelSettingsStore(storage: storage), loginItem: loginItem,
    themes: ThemeCatalogue(
      builtIn: [try PanelResources.loadBuiltInTheme(.thyme).get()], user: []),
    quit: {}, log: PanelLog { _ in }, systemVersion: systemVersion,
    openSettingsPage: openSettingsPage)
}
