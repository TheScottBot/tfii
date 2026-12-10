Read by delegate on 10 December 2026; see `../ACTUAL_CONTRACT_EVALUATION.md` for how each claim was obtained. Paths under `/private/tmp` were the agent's scratch directory at the time and are not kept.

# Browser extension and native messaging host on macOS: Plan-stage reading

Retrieval date for every source below: 10 December 2026.
Source code was read at HEAD / tip on that date (chromium.googlesource.com `+/HEAD`, hg.mozilla.org `mozilla-central/raw-file/tip`, the same tree searchfox.org indexes). Local copies: `/private/tmp/claude-501/s/582141600964/scratchpad/plan-reading/src/`.

Status labels: DOC = official documentation; SRC = browser source; LEAD = unofficial or inferred, needs verification.

## Summary of design impact

| Design assumption | Verdict |
|---|---|
| One WebExtension for Chromium MV3 and Firefox | Holds. Use `background.scripts` plus `background.service_worker`; separate `browser_specific_settings.gecko.id` is needed for Firefox; Chrome ignores that key with a warning only (LEAD on the warning level). |
| Rust native host per browser instance | Partly. The browser starts one host process per `connectNative` port, not per browser instance. Several profiles, several extensions, or Chrome `split` incognito mode each give another host with the same parent PID. The host must tolerate siblings. |
| Browser PID as anchor (host's parent PID) | Holds per SRC: in both Chromium and Firefox the host is spawned by the browser (parent) process, not a helper. Caveats: PPID becomes 1 (launchd) if the browser dies; Chrome PWA windows on macOS may be owned by app shim processes (LEAD); both browsers set responsibility disclaim, so TCC attributes the host separately. |
| Focus by `tabs.update({active:true})` plus `windows.update(id,{focused:true})` | Holds per SRC: both Chrome and Firefox call `[NSApp activateIgnoringOtherApps:YES]`, which brings the application forward. Docs only promise "brings the window to the front". macOS 14+ cooperative activation makes this an empirical-test item. |
| One native host manifest JSON for all browsers | Does not hold cleanly. Firefox's schema appears to reject the unknown `allowed_origins` key (SRC, medium confidence). Ship two files; they live in different directories anyway. |

## 1. Native messaging host manifest on macOS

### Sources
- DOC https://developer.chrome.com/docs/extensions/develop/concepts/native-messaging
- DOC https://learn.microsoft.com/en-us/microsoft-edge/extensions/developer-guide/native-messaging (page updated 2 September 2026)
- DOC https://developer.mozilla.org/en-US/docs/Mozilla/Add-ons/WebExtensions/Native_manifests
- DOC https://developer.mozilla.org/en-US/docs/Mozilla/Add-ons/WebExtensions/Native_messaging
- SRC https://chromium.googlesource.com/chromium/src/+/HEAD/chrome/common/chrome_paths.cc
- SRC https://chromium.googlesource.com/chromium/src/+/HEAD/chrome/browser/extensions/api/messaging/native_messaging_host_manifest.cc
- SRC https://chromium.googlesource.com/chromium/src/+/HEAD/chrome/browser/extensions/api/messaging/launch_context.cc and launch_context_posix.cc
- SRC https://hg.mozilla.org/mozilla-central/raw-file/tip/toolkit/components/extensions/NativeManifests.sys.mjs
- SRC https://hg.mozilla.org/mozilla-central/raw-file/tip/toolkit/components/extensions/schemas/native_manifest.json
- SRC https://hg.mozilla.org/mozilla-central/raw-file/tip/toolkit/components/extensions/Schemas.sys.mjs

### Per-user directories (macOS)
- Chrome: `~/Library/Application Support/Google/Chrome/NativeMessagingHosts/<name>.json` (DOC). System: `/Library/Google/Chrome/NativeMessagingHosts/<name>.json` (DOC).
- Chromium source: user path is `DIR_USER_DATA` + `NativeMessagingHosts` (SRC chrome_paths.cc: `cur = cur.Append(FILE_PATH_LITERAL("NativeMessagingHosts"));`). So it follows the user data directory: a Chrome started with `--user-data-dir` or a different channel (Beta, Canary) reads a different per-user folder. Unbranded Chromium system path is `/Library/Application Support/Chromium/NativeMessagingHosts`.
- Lookup order (SRC launch_context_posix.cc `FindManifest`): user-level directory first if allowed by policy, then system directory.
- Edge: `~/Library/Application Support/Microsoft Edge {Channel_Name}/NativeMessagingHosts/com.my_company.my_app.json`; "When using the Stable channel, ` {Channel_Name}` isn't required." Channel is one of Canary, Dev, Beta. System: `/Library/Microsoft/Edge/NativeMessagingHosts/` (DOC). Stable Edge per-user is therefore `~/Library/Application Support/Microsoft Edge/NativeMessagingHosts/`.
- Firefox: per-user `~/Library/Application Support/Mozilla/NativeMessagingHosts/<name>.json`; global `/Library/Application Support/Mozilla/NativeMessagingHosts/<name>.json` (DOC).

### Required keys
- Chrome DOC: manifest must be "valid JSON and contain the following fields:" name, description, path, type, allowed_origins. "allowed_origins values can't contain wildcards."
- Chromium SRC `Parse()`: requires `name` (valid name), non-empty `description`, `type == "stdio"`, non-empty `path`, `allowed_origins` list of extension-scheme URL patterns; rejects `match_all_urls` or subdomain patterns. Optional `supports_native_initiated_connections` (behind feature `kOnConnectNative`). The parser never looks at other keys, so an extra `allowed_extensions` key is ignored by Chromium (SRC inference, high confidence).
- Edge DOC: same five keys; name "must only contain lowercase alphanumeric characters, underscores, and dots."
- Firefox DOC: name, description, path, type ("stdio"), allowed_extensions ("An array of Add-on ID values"). Firefox SRC schema `manifest.NativeManifest`: properties name (pattern `^\w+(\.\w+)*$`), description, path, type (`pkcs11` or `stdio`), allowed_extensions (minItems 1). No `additionalProperties`.

### allowed_origins versus allowed_extensions
- MDN DOC: "The app manifest lists `allowed_extensions` as an array of app IDs, while Chrome lists `allowed_origins`, as an array of `"chrome-extension"` URLs."
- Chrome form: `"chrome-extension://<32-char id>/"`. Firefox form: the gecko id string, for example `"name@example.org"`.

### Can one manifest file serve both?
- Docs: silent.
- SRC Firefox Schemas.sys.mjs: for an object type without `additionalProperties`, remaining properties produce `Unexpected property "..."` unless `context.ignoreUnrecognizedProperties`. NativeManifests.sys.mjs calls `Schemas.normalize(manifest, "manifest.NativeManifest", context)` and on error calls `Cu.reportError` and returns null. I did not trace whether the extension context sets `ignoreUnrecognizedProperties`; I found no place that does. Conclusion: a combined file containing `allowed_origins` is likely rejected by Firefox. Medium confidence. Chromium tolerates the reverse.
- Practical answer: the directories differ per browser anyway, so write one file per browser. The JSON content for Chrome and Edge can be identical (both list Chrome and Edge IDs if they differ).

### Must path be absolute?
- Chrome DOC: "On Linux and macOS the path must be absolute."
- Chromium SRC: non-absolute path on non-Windows gives `RESULT_NOT_FOUND` with log "Native messaging host path must be absolute".
- Edge DOC: "On macOS and Linux, the path must be absolute."
- Firefox DOC: "On macOS and Linux, it must be absolute." SRC NativeManifests.sys.mjs rejects with "has relative path value ... (expected absolute path)".

### Not said / uncertainty
- Edge source is not public; Edge behaviour is taken from its docs plus the assumption that it shares Chromium's launcher code (LEAD).
- No doc states what happens with duplicate host names across user and system directories beyond Chromium's user-first lookup (SRC).

## 2. How the browser launches the host

### Sources
- DOC Chrome and Edge native messaging pages above; MDN Native_messaging.
- SRC https://chromium.googlesource.com/chromium/src/+/HEAD/chrome/browser/extensions/api/messaging/launch_context.cc
- SRC https://chromium.googlesource.com/chromium/src/+/HEAD/chrome/browser/extensions/api/messaging/launch_context_posix.cc
- SRC https://chromium.googlesource.com/chromium/src/+/HEAD/base/process/launch_mac.cc
- SRC https://hg.mozilla.org/mozilla-central/raw-file/tip/toolkit/components/extensions/NativeMessaging.sys.mjs
- SRC https://hg.mozilla.org/mozilla-central/raw-file/tip/toolkit/components/extensions/ExtensionParent.sys.mjs
- SRC https://hg.mozilla.org/mozilla-central/raw-file/tip/toolkit/modules/subprocess/subprocess_unix.worker.js

### Arguments
- Chrome DOC: "The first argument to the native messaging host is the origin of the caller, usually" `chrome-extension://[ID]`. `--parent-window=<decimal handle value>` is Windows only.
- Chromium SRC: `command_line.AppendArg(origin.spec());` with comment "The origin must be the first argument". `--parent-window` inside `#if BUILDFLAG(IS_WIN)`. Further optional arguments: an error argument, `--reconnect-command=<base64 JSON>` when the manifest has `supports_native_initiated_connections`, and `--<connect-id switch>=...`. A host must not assume argc == 2.
- Firefox DOC: "Two arguments are passed to the native app when it starts:" the complete path to the app manifest, and the add-on ID (Firefox 55+). SRC: `arguments: [hostInfo.path, context.extension.id]`.
- MDN DOC on Chrome: "On Linux and Mac, Chrome passes _one_ argument". (Out of date relative to SRC extras above, but the first argument rule holds.)

### Working directory
- Chrome DOC: "The host process is started with the current directory set to the directory that contains the host binary." SRC: `options.current_directory = command_line.GetProgram().DirName();`
- Edge DOC: same sentence.
- Firefox DOC: silent. SRC: `workdir: PathUtils.parent(command)`, that is the binary's directory too.

### Parent process (critical for the PID anchor)
- Docs: silent for all three browsers. Chrome DOC says only that Chrome "starts each native messaging host in a separate process."
- Chromium SRC: the launcher lives in `chrome/browser/` and calls `base::LaunchProcess(command_line, options)` from `LaunchContext::LaunchNativeProcess`, run on a thread pool task of the browser process. On macOS `base::LaunchProcess` uses `posix_spawn` in the calling process (launch_mac.cc). So the host's parent is the main browser process (the `Google Chrome` executable), not a `Google Chrome Helper` process. High confidence.
- Chromium SRC macOS detail: `options.disclaim_responsibility = true;` with comment "This is executing a third-party binary, so do not associate any system private data requests with Chrome." This calls `responsibility_spawnattrs_setdisclaim`. Effect: the host is its own responsible process for TCC prompts (Accessibility, Screen Recording, Automation). It does not change the parent PID.
- Firefox SRC: `NativeApp` is imported by `ExtensionParent.sys.mjs` (the parent process side of the extension framework) and spawned via `Subprocess.call` with `disclaim: true`. Subprocess on Unix runs `IOUtils.launchProcess` from a worker thread of that same process. So the parent is the main Firefox process (`firefox` binary), not a content process (`plugin-container`). High confidence.
- Edge: no source; assume Chromium behaviour (LEAD).
- Caveats for the anchor:
  - If the browser crashes or quits without closing the pipe cleanly, the host is reparented to launchd (PPID 1). Read PPID once at start-up, and exit on stdin EOF.
  - Several hosts can share one parent PID (several profiles in one Chrome process; several `connectNative` calls; Chrome `split` incognito).
  - LEAD (unverified): Chrome installed web apps (PWAs) on macOS use app shim processes with remote Cocoa, so some browser-owned windows may be owned by a PID other than the browser's. Verify with `CGWindowListCopyWindowInfo` if PWAs matter.

### Uncertainty
- I did not trace the exact thread that runs `LaunchNativeProcess`, only that it is browser-process code. Process identity follows from file location and `base::LaunchProcess` semantics.

## 3. Framing and size limits

| Browser | Framing | Host to browser max | Browser to host max |
|---|---|---|---|
| Chrome | JSON, UTF-8, "preceded with 32-bit message length in native byte order" (DOC) | "1 MB" (DOC); SRC `kMaximumNativeMessageSize = 1024 * 1024` | "64 MiB" (DOC) |
| Edge | same text (DOC) | "1 MB" (DOC); debugging section "must not exceed 1024\*1024" | "4 GB" (DOC; text appears copied from older Chrome docs, treat 64 MiB as the safe figure) |
| Firefox | JSON, UTF-8, "unsigned 32-bit value containing the message length in native byte order" (DOC) | "1 MB" (DOC); SRC `MAX_READ = 1024 * 1024`, pref `webextensions.native-messaging.max-input-message-bytes` | "4 GB" (DOC); SRC `MAX_WRITE = 0xffffffff` |

- On Apple silicon and Intel Macs native byte order is little-endian.
- Not said: whether the 64 MiB Chrome limit is enforced in the native code path or the general messaging layer (I found only a histogram constant in native_message_process_host.cc). Design to the minimum: 1 MiB in both directions.
- stderr: Chrome logs host stderr to its error log (Edge DOC); Firefox pipes stderr and logs it to the Browser Console (SRC `stderr: "pipe"`). stdout must carry only framed messages.

## 4. Lifetime

- Chrome DOC (native messaging): "Chrome starts a native messaging host process and keeps it running until the port is destroyed."
- Chrome DOC https://developer.chrome.com/docs/extensions/develop/concepts/service-workers/lifecycle : Chrome 105: "Connecting to a native messaging host using browser.runtime.connectNative() will keep a service worker alive." Caveat: "If the host process crashes or is shut down, the port is closed and the service worker will terminate after timers complete." Idle rules: terminated "After 30 seconds of inactivity" and when a single request takes "longer than 5 minutes". Chrome 114: "Opening a port no longer resets the timers." (applies to ordinary ports; the native port rule is separate).
- Edge: inherits Chromium; no Edge-specific statement found.
- Firefox DOC (MDN Native_messaging): "The application stays running until the extension calls `Port.disconnect()` or the page that connected to it is closed."
- Firefox SRC https://hg.mozilla.org/mozilla-central/raw-file/tip/toolkit/components/extensions/parent/ext-backgroundPage.js : event pages "with a nativeMessaging port still open or a sendNativeMessage request still pending an answer are exempt from being terminated when the idle timeout expires." Default idle timeout pref `extensions.background.idle.timeout` 30000 ms (clamped 100 ms to 5 min). I did not find the Firefox version that introduced the exemption, nor an MDN statement of it.
- Firefox SRC shutdown: on disconnect Firefox closes stdin, waits `GRACEFUL_SHUTDOWN_TIME = 3000` ms, then kills. Host should exit promptly on stdin EOF.
- Implication: after a browser restart, an extension update, or a host crash, the background context must reconnect. Chrome then spawns a new host process (new host PID, same browser PID).

## 5. tabs and windows APIs

### Sources
- DOC https://developer.chrome.com/docs/extensions/reference/api/tabs
- DOC https://developer.chrome.com/docs/extensions/reference/api/windows
- DOC https://developer.mozilla.org/en-US/docs/Mozilla/Add-ons/WebExtensions/API/tabs/onUpdated
- DOC https://developer.mozilla.org/en-US/docs/Mozilla/Add-ons/WebExtensions/API/windows/update
- SRC https://chromium.googlesource.com/chromium/src/+/HEAD/chrome/browser/extensions/api/tabs/windows_api.cc
- SRC https://chromium.googlesource.com/chromium/src/+/HEAD/ui/views/widget/native_widget_mac.mm
- SRC https://chromium.googlesource.com/chromium/src/+/HEAD/components/remote_cocoa/app_shim/native_widget_ns_window_bridge.mm
- SRC https://hg.mozilla.org/mozilla-central/raw-file/tip/browser/components/extensions/parent/ext-windows.js
- SRC https://hg.mozilla.org/mozilla-central/raw-file/tip/widget/cocoa/nsCocoaWindow.mm
- SRC https://hg.mozilla.org/mozilla-central/raw-file/tip/modules/libpref/init/StaticPrefList.yaml

### Events (Chrome DOC; Firefox mirrors them)
- `tabs.onCreated` "Fired when a tab is created."
- `tabs.onUpdated` changeInfo: title "The tab's new title.", url "The tab's URL if it has changed.", favIconUrl "The tab's new favicon URL."
- `tabs.onMoved` (within a window), `tabs.onAttached` / `tabs.onDetached` (between windows), `tabs.onActivated`, `tabs.onReplaced` (prerender swaps tab IDs; must be handled).
- `tabs.onRemoved`: removeInfo.isWindowClosing "True when the tab was closed because its parent window was closed."
- `windows.onCreated`, `windows.onRemoved`, `windows.onFocusChanged` ("Returns `chrome.windows.WINDOW_ID_NONE` if all Chrome windows have lost focus.").
- Firefox only: `tabs.onUpdated` accepts a `filter` with `properties` such as "title", "url", "favIconUrl" (url since Firefox 88). Chrome has no such filter; feature-detect.

### Focusing
- Chrome DOC tabs.update `active`: "Whether the tab should be active. Does not affect whether the window is focused." So both calls are needed.
- Chrome DOC windows.update `focused`: "If `true`, brings the window to the front; cannot be combined with the state 'minimized'."
- MDN windows.update `focused`: "If `true`, brings the window to the front. If false, brings the next window in the z-order to the front."
- Docs: silent on whether the browser application comes to the front on macOS.
- Chromium SRC: `windows.update` with focused true calls `window->Activate()`; `NativeWidgetMac::Activate()` sets `kShowAndActivateWindow`; the bridge then runs `[NSApp activateIgnoringOtherApps:YES]` (unless the window has activation independence) and `[window_ makeKeyAndOrderFront:nil]`. So Chrome does bring itself to the front. Exception in SRC: during session restore activation is downgraded to `kShowInactive`.
- Firefox SRC: ext-windows.js `if (updateInfo.focused) { win.window.focus(); }`. nsCocoaWindow `SetFocus(Raise::Yes)` calls `makeKeyAndOrderFront:` and, if the pref `mozilla.widget.raise-on-setfocus` (default `true`) and `!NSApp.isActive`, `[NSApp activateIgnoringOtherApps:YES]`. Source comment: "the cooperative -activate is refused for a background application." I did not fully trace that the extension `focus()` reaches `Raise::Yes` (medium confidence).
- Uncertainty: `activateIgnoringOtherApps:` is deprecated by Apple from macOS 14 in favour of cooperative activation. Both browsers still call it today. Treat "app comes to front" as an item to verify on the target macOS version. Fallback if it fails: the Rust host activates the browser via `NSRunningApplication` for the anchor PID (not researched here).

## 6. Private and incognito

- Chrome DOC https://developer.chrome.com/docs/extensions/reference/manifest/incognito : "The default mode is "spanning", which means that the extension will run in a single shared process." "split": "all pages in an incognito window will run in their own incognito process." The processes "are unable to communicate with each other." "not_allowed": "The extension cannot be enabled in incognito mode."
- Chrome DOC https://developer.chrome.com/docs/extensions/reference/api/extension : isAllowedIncognitoAccess "corresponds to the user-controlled per-extension 'Allowed in Incognito' setting". Chrome DOC declare-permissions page (found via search on developer.chrome.com): users must enable incognito access on the extension's details page at chrome://extensions.
- Chrome DOC tabs: `Tab.incognito` "Whether the tab is in an incognito window."
- Firefox DOC https://developer.mozilla.org/en-US/docs/Mozilla/Add-ons/WebExtensions/manifest.json/incognito : "By default, extensions do not run in private browsing windows. Whether an extension can access private browsing windows is under user control." "Firefox doesn't support "split" mode." Requests for split are installed as "not_allowed". "not_allowed": "private tabs and windows are invisible to the extension."
- Firefox DOC tabs.Tab: incognito "Whether the tab is in a private browsing window."
- Design: keep the default `spanning` (omit the key). In split mode Chrome would run a second background context and, by inference, a second host connection (LEAD, docs silent on native messaging). With spanning, one context sees incognito tabs only when the user allows it.
- Not said: whether a non-allowed extension still receives `windows.onFocusChanged` for incognito windows (expected not; unverified).

## 7. Permissions for title, url, favIconUrl

- Chrome DOC tabs: the `tabs` permission "grants an extension the ability to call tabs.query() against four sensitive properties": url, pendingUrl, title, favIconUrl. Host permissions "allow an extension to read and query a matching tab's four sensitive" properties, and also allow interacting with matching tabs.
- Chrome DOC windows: declare `"tabs"` to see those properties on `tabs.Tab` inside windows results.
- Firefox DOC tabs.Tab: url "Only present if the extension has the `"tabs"` permission or a matching host permissions." title same with host permissions "that matches the tab's URL". favIconUrl "Only present if the extension has the `"tabs"` permission or host permissions."
- Recommendation: `"permissions": ["tabs", "nativeMessaging"]`, no host permissions, no `scripting`, no content scripts. `tabs` alone does not grant page content access (DOC implied by the list of four properties; no doc says it grants content).
- Not said: the exact install warning text on each browser today.

## 8. Firefox self-distribution and the add-on ID

- DOC https://extensionworkshop.com/documentation/publish/signing-and-distribution-overview/ : "Add-ons need to be signed before they can be installed into release and beta versions of Firefox." "Unsigned extensions can be installed in the Developer Edition, Nightly, and ESR versions of Firefox" after setting `xpinstall.signatures.required` (to false) in about:config. Unlisted signing: AMO supports "Public listing on AMO or self-distribution (unlisted)"; the Signing API supports "Initial submissions for self-distributed (unlisted) extensions". "All add-ons are subject to a manual code review at any time after submission." Signing can take up to 24 hours.
- DOC https://extensionworkshop.com/documentation/develop/extensions-and-the-add-on-id/ : MV3: "you must add an ID to your extension's manifest.json file before it's submitted to AMO." Native messaging is listed among APIs that need a stable ID. Temporary installs via about:debugging without an ID get "a randomly-generated temporary ID" that changes after a Firefox restart.
- DOC MDN Native_messaging: "Specify your add-on ID explicitly. Use the browser_specific_settings manifest key." The native app "must grant permission for the extension by including the ID in the `"allowed_extensions"` field".
- Firefox SRC NativeManifests.sys.mjs: rejects when `allowed_extensions` does not include `context.extension.id`.
- So: yes, set `browser_specific_settings.gecko.id` and list exactly that string in the Firefox host manifest's `allowed_extensions`.
- Not said: whether unlisted signing for an extension using `nativeMessaging` triggers extra review. Unknown.

## 9. Chromium unpacked extension ID stability

- DOC https://developer.chrome.com/docs/extensions/reference/manifest/key : "This value maintains the unique ID of an extension, or theme when it is loaded during development." "Preserving a single ID is essential during development." Documented way to get a key: upload (without publishing) to the Chrome Developer Dashboard, "View public key", copy the base64 between the PEM markers, "Remove the newlines", put it in `"key"`.
- SRC https://chromium.googlesource.com/chromium/src/+/HEAD/components/crx_file/id_util.cc : ID is "First 16 bytes of SHA256 hashed public key", hex mapped to letters a to p. Without a key, unpacked IDs come from `GenerateIdForPath(path)`, so the ID changes if the folder moves.
- Inference (not in docs): a locally generated RSA public key (DER, base64) in `key` yields a stable ID computable with the SHA256 rule above, without the Dashboard. Chrome docs do not describe this route, so treat as LEAD backed by SRC.
- Edge DOC: sideloaded ID may differ from the published Edge Add-ons ID; "update `allowed_origins`" if so. If both stores are used, list both IDs.
- Chrome DOC: `allowed_origins` cannot contain wildcards, so every ID must be listed.

## 10. One codebase for Chromium MV3 and Firefox

- MDN DOC background: Firefox: "`background.service_worker` is not supported". Firefox uses `background.scripts` as an event page. "From Firefox 121, the background page starts as expected, regardless of the presence of `service_worker`." Chrome: "From Chrome 121, their presence in a Manifest V3 extension is ignored." Recommended: `"background": {"scripts": ["background.js"], "service_worker": "background.js"}`. MV3 `persistent: true` "results in an error".
- Consequences for this design:
  - The background code must run in both a service worker (no DOM, no `window`) and a document. Avoid DOM APIs; use `globalThis`.
  - Register all event listeners synchronously at top level (both browsers re-create the context on events).
  - Global state is lost when the context unloads. With an open native port both browsers keep the context alive (Chrome 105+ DOC; Firefox SRC), but plan for restart and reconnect, and for state rebuild via `tabs.query` and `windows.getAll` on start.
  - `chrome.*` versus `browser.*`: Firefox supports `chrome.*` with callbacks and promises in MV3 (not re-verified here). Chrome supports promises in MV3. Use `globalThis.browser ?? globalThis.chrome`.
  - `browser_specific_settings` is Firefox-only; MDN: "Chrome does not support the browser_specific_settings key." A single manifest still loads in Chrome with an unrecognised-key warning (LEAD; MDN suggests a separate manifest). A build step emitting two manifests is safest.
  - `key` is Chromium-only; Firefox ignores or warns (LEAD).
  - Firefox does not support incognito `split`.
- Not said: Firefox version that introduced the native-port idle exemption.

## Open items to test empirically
1. Host PPID equals the browser main PID on Chrome, Edge, Firefox (expected yes).
2. `windows.update({focused:true})` from the background brings the app forward on the target macOS version when another app is frontmost.
3. Firefox rejection of a manifest containing `allowed_origins` (check Browser Console).
4. Behaviour with two Chrome profiles open: two hosts, one PPID.
