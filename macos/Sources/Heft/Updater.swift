import AppKit
import Sparkle

/// Updates through Sparkle. A build without the public key in its
/// Info.plist (anything not made by the release workflow) can't check a
/// download, so it doesn't look for any.
@MainActor
final class Updater {
    let controller: SPUStandardUpdaterController?

    init() {
        let key = Bundle.main.object(forInfoDictionaryKey: "SUPublicEDKey") as? String ?? ""
        controller = key.isEmpty
            ? nil
            : SPUStandardUpdaterController(
                startingUpdater: true, updaterDelegate: nil, userDriverDelegate: nil)
    }

    var checksAutomatically: Bool {
        get { controller?.updater.automaticallyChecksForUpdates ?? false }
        set { controller?.updater.automaticallyChecksForUpdates = newValue }
    }
}
