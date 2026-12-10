Read by delegate on 10 December 2026; see `../ACTUAL_CONTRACT_EVALUATION.md` for how each claim was obtained. Paths under `/private/tmp` were the agent's scratch directory at the time and are not kept.

# Plan-stage reading: Apple sources

Retrieval date for everything below: 10 December 2026. Machine: macOS 27.2.1 (26B7131), Apple Silicon.

## Sources and how they were read

- LOCAL SDK headers (Apple-authored, shipped with Command Line Tools): `/Library/Developer/CommandLineTools/SDKs/MacOSX.sdk` which is a symlink to `MacOSX27.2.sdk` (SDKSettings.json DisplayName "macOS 27.2"). Headers cited by path below. These are the most current Apple text available and are treated as official.
- developer.apple.com documentation, fetched as the DocC JSON behind each page: `https://developer.apple.com/tutorials/data/documentation/<path>.json`. The human URL is `https://developer.apple.com/documentation/<path>`. Raw copies are in `/private/tmp/claude-501/s/582141600964/scratchpad/plan-reading/web/`.
- WWDC session pages with transcripts (developer.apple.com/videos/play/...).
- Apple Platform Security guide (support.apple.com/guide/security).
- Local man page: `man launchd.plist | col -b` on this machine, saved to `/private/tmp/claude-501/s/582141600964/scratchpad/plan-reading/launchd.plist.txt`. Footer reads "Darwin 30 July, 2019 launchd.plist(5)" although it contains newer keys (BundleProgram, AssociatedBundleIdentifiers).
- Apple Developer Forums: NOT read. The forum pages redirect to a human-verification page for automated clients, and I did not try to get past it. Forum threads appear below only as labelled LEADS taken from search-result snippets, never as answers.


## 1. Accessibility API for windows

Sources:
- Header: `.../ApplicationServices.framework/Frameworks/HIServices.framework/Headers/AXUIElement.h`, `AXAttributeConstants.h`, `AXActionConstants.h`.
- https://developer.apple.com/documentation/applicationservices/1459374-axuielementcreateapplication
- https://developer.apple.com/documentation/applicationservices/axuielement_h

Findings (near-verbatim):
- `AXUIElementCreateApplication(pid_t pid)`: "Creates and returns the top-level accessibility object for the application with the specified process ID." Swift: `func AXUIElementCreateApplication(_ pid: pid_t) -> AXUIElement`.
- `kAXWindowsAttribute` = `CFSTR("AXWindows")`. Listed under "application-specific attributes" in AXAttributeConstants.h with no discussion text. Neighbours in the same block: `kAXMainWindowAttribute`, `kAXFocusedWindowAttribute`, `kAXFrontmostAttribute`, `kAXHiddenAttribute`.
- `kAXTitleAttribute` = `CFSTR("AXTitle")`: "The localized, human-readable string that is displayed as part of the element's normal visual interface." Writable: "No".
- `kAXMinimizedAttribute` = `CFSTR("AXMinimized")`: "Whether a window is currently minimized to the dock." "Writable? Yes." "Required for all window elements that can be minimized."
- `kAXMainAttribute` = `CFSTR("AXMain")`: "Whether a window is the main document window of an application." "Main does not necessarily imply that the window has key focus." "Writable? Yes." "Required for all window elements."
- `kAXRaiseAction` = `CFSTR("AXRaise")`. Header has an EMPTY discussion under a comment "Need discussion for following". Apple does not document what AXRaise does.
- `AXUIElementPerformAction(element, action)`: "Requests that the specified accessibility object perform the specified action." Caveat: "It is possible to receive the kAXErrorCannotComplete error code ... This does not necessarily mean that the function has failed". Suggests retry or `AXUIElementSetMessagingTimeout`.
- `AXUIElementSetAttributeValue(element, attribute, value)`: "Sets the accessibility object's attribute to the specified value." Errors include `kAXErrorAttributeUnsupported`, `kAXErrorCannotComplete`, `kAXErrorNotImplemented`.
- `AXUIElementSetMessagingTimeout`: passing the system-wide element sets "the timeout globally for this process".
- axuielement_h overview: "Assistive applications use the functions defined in this header file to communicate with and control accessible applications running in macOS."

CGWindowID from an AXUIElement:
- grep for `CGWindowID` across every HIServices header in the 27.2 SDK: no match. No public function maps AXUIElement to CGWindowID. `_AXUIElementGetWindow` is not declared in any SDK header. Result: "not found in official source". Apple documents nothing public for this.

Does NOT say: what AXRaise does relative to app activation; whether setting kAXMainAttribute brings a window forward or activates its app; ordering of the AXWindows array; whether AXWindows includes windows on other Spaces or minimised windows.

Uncertainty: medium for behaviour of AXRaise and AXMain (undocumented; must be tested). Low for signatures and constant strings (read from the 27.2 SDK).

## 2. AXObserver and notifications

Source: `AXUIElement.h`, `AXNotificationConstants.h` in the same Headers folder. Doc pages exist at https://developer.apple.com/documentation/applicationservices/1460133-axobservercreate , .../1462089-axobserveraddnotification , .../1459139-axobservergetrunloopsource .

- `AXObserverCreate(pid_t application, AXObserverCallback callback, AXObserverRef *outObserver)`: "Creates a new observer that can receive notifications from the specified application."
- `AXObserverCreateWithInfoCallback(...)` also exists (info dictionary variant).
- `AXObserverAddNotification(observer, element, notification, refcon)`: "Registers the specified observer to receive notifications from the specified accessibility object." Errors include `kAXErrorNotificationUnsupported` ("note that the system-wide accessibility object does not support notifications"), `kAXErrorNotificationAlreadyRegistered`, `kAXErrorCannotComplete`.
- `AXObserverGetRunLoopSource(observer)`: "The observer must be added to a run loop before it can receive notifications." "releasing the AXObserverRef automatically removes the run loop source from the run loop".
- AXNotificationConstants.h preamble: "An observer can receive notifications only from UIElements in that application. To handle multiple applications, you have to create at least one observer per application." And: register on the application element "if the UIElement does not exist yet, such as when a new window is created".
- `kAXWindowCreatedNotification` = "AXWindowCreated": "Notification that a window was created." "Value is a new window UIElement".
- `kAXUIElementDestroyedNotification` = "AXUIElementDestroyed": "The returned UIElement is no longer valid in the target application." You may still use it "with calls like CFEqual" but "should not pass it to the accessibility APIs."
- `kAXTitleChangedNotification` = "AXTitleChanged": "Notification that the title changed."
- `kAXFocusedWindowChangedNotification` = "AXFocusedWindowChanged": "Notification that the focused window changed." (Filed under "Need discussion for following".)
- `kAXWindowMiniaturizedNotification` = "AXWindowMiniaturized": "Notification that a window was minimized." Value is the window. (`kAXWindowDeminiaturizedNotification` also exists.)
- Moved/resized are sent "at the end of the window move, not continuously".

Reliability caveats Apple documents: only the generic `kAXErrorCannotComplete` ("messaging has failed in some way or the application has not yet responded") and `kAXErrorNotImplemented` ("The process does not fully support the accessibility API"). Apple does NOT document: delivery guarantees, ordering, coalescing, whether every app emits these notifications, or behaviour when the target app hangs. Any claim that notifications are "lossy" would come from forums or experience, not Apple.

Uncertainty: low for API shapes; high for real-world delivery reliability (undocumented).

## 3. AXIsProcessTrusted and AXIsProcessTrustedWithOptions

Sources: `AXUIElement.h` lines 47 to 86; https://developer.apple.com/documentation/applicationservices/1459186-axisprocesstrustedwithoptions ; https://developer.apple.com/documentation/applicationservices/1460720-axisprocesstrusted

- `Boolean AXIsProcessTrusted(void)` (10.4+): "Returns whether the current process is a trusted accessibility client."
- `Boolean AXIsProcessTrustedWithOptions(CFDictionaryRef options)` (10.9+): same abstract.
- `kAXTrustedCheckOptionPrompt` (CFStringRef, 10.9+): value is a CFBoolean "indicating whether the user will be informed if the current process is untrusted." "Prompting occurs asynchronously and does not affect the return value."
- `AXAPIEnabled` deprecated 10.9: "Use AXIsProcessTrustedWithOptions instead." `AXMakeProcessTrusted` deprecated 10.4 to 10.9 (required root).

Does NOT say: whether the result is cached per process, whether a grant made while running takes effect without relaunch, which process identity is checked (the calling process versus its responsible process), or that the prompt appears only once. "Current process" is the only wording.

Uncertainty: medium. The "current process" wording is ambiguous for helper processes (see section 7).

## 4. NSWorkspace.runningApplications, activationPolicy, activation in macOS 14+

Sources:
- `.../AppKit.framework/Headers/NSRunningApplication.h`, `NSApplication.h`
- https://developer.apple.com/documentation/appkit/nsworkspace/runningapplications
- https://developer.apple.com/documentation/appkit/nsrunningapplication/activate(options:)
- https://developer.apple.com/documentation/appkit/nsrunningapplication/activate(from:options:)
- https://developer.apple.com/documentation/appkit/nsapplication/activate()
- https://developer.apple.com/documentation/appkit/nsapplication/yieldactivation(to:)
- https://developer.apple.com/documentation/appkit/nsapplication/activationoptions/activateignoringotherapps
- https://developer.apple.com/documentation/macos-release-notes/appkit-release-notes-for-macos-14 (section "App Activation")

Findings:
- runningApplications: "Returns an array of running apps." Order "is unspecified, but it is stable". "this property will only change when the main run loop runs in a common mode. Instead of polling, use key-value observing". NSRunningApplication.h: "Only user applications are tracked; this does not provide information about every process on the system."
- Activation policies (NSRunningApplication.h): Regular "appears in the Dock and may have a user interface"; Accessory "does not appear in the Dock and does not have a menu bar, but it may be activated programmatically or by clicking on one of its windows. This corresponds to LSUIElement=1"; Prohibited "may not create windows or be activated" (LSBackgroundOnly, and "the default for unbundled executables that do not have Info.plists").
- `activateWithOptions:` / Swift `activate(options:)`: header "Attempts to activate the receiver." Returns YES if "the request to activate was successfully sent". Doc page: returns false "if the application has quit, or is not a type of application than can be activated."
- `NSApplicationActivateIgnoringOtherApps`: header "deprecated in macOS 14 and will have no effect."
- `activateFromApplication:options:` / `activate(from:options:)` (14.0+): "Calling this method doesn't guarantee app activation." "The other application should call -yieldActivationToApplication: or equivalent prior to this request being sent." Returns YES "if the request has been allowed by the system".
- `NSApplication.activate()` (14.0+): "You shouldn't assume the app will be active immediately ... The framework also does not guarantee that the app will be activated at all."
- `yieldActivationToApplication:` / `yieldActivation(to:)` (14.0+): "Calling this method will not deactivate the current app, nor will it activate the other app."
- AppKit 14 release notes: "In macOS 14, app activation is driven by user intent. It is treated by the system as a request and is not always guaranteed to be honored". Key line: "The cooperative activation mechanism guarantees successful activation as long as the yielding app is active at the time of the request and the receiver can become active."

On a background process activating another app: Apple's only guarantee is cooperative activation from an ACTIVE yielding app. Nothing says a background (inactive, accessory) process can reliably activate a third app. The 14 release notes say results depend on "the context in which the app is running, user activity, and other factors".

Does NOT say: what "user intent" means concretely; whether a recent keyboard event delivered to the requesting app counts; whether AXRaise or setting AXMain/AXFrontmost bypasses these rules.

Uncertainty: high for a background agent activating another app. Must be tested on 27.2.

## 5. NSPanel, nonactivating panels, agent apps

Sources:
- `.../AppKit.framework/Headers/NSPanel.h`, `NSWindow.h`
- https://developer.apple.com/documentation/appkit/nswindow/stylemask-swift.struct/nonactivatingpanel
- https://developer.apple.com/documentation/appkit/nspanel/becomeskeyonlyifneeded
- https://developer.apple.com/documentation/appkit/nswindow/canbecomekey
- https://developer.apple.com/documentation/appkit/nsview/needspaneltobecomekey
- https://developer.apple.com/documentation/bundleresources/information-property-list/lsuielement
- https://developer.apple.com/documentation/appkit/nsapplication/activationpolicy-swift.enum/accessory

Findings:
- `NSWindowStyleMaskNonactivatingPanel = 1 << 7`: "Specifies that a panel that does not activate the owning application. Only applicable for NSPanel". Doc abstract: "does not activate the owning app."
- NSPanel properties: `floatingPanel`, `becomesKeyOnlyIfNeeded`, `worksWhenModal`.
- becomesKeyOnlyIfNeeded: true means "the panel becomes the key window only when keyboard input is required"; default false. "If the panel is a non-activating panel, then it becomes key only if the hit view returns true from needsPanelToBecomeKey."
- canBecomeKey: true "if the window's style mask includes the titled flag". Note: "To make a window key without including the titled flag in its style mask, override this property in an NSWindow subclass to return true."
- `NSFloatingWindowLevel = kCGFloatingWindowLevel`.
- makeKeyAndOrderFront: "Moves the window to the front of the screen list, within its level, and makes it the key window".
- LSUIElement: "indicating whether the app is an agent app that runs in the background and doesn't appear in the Dock." Accessory policy "may be activated programmatically or by clicking on one of its windows."

How a background agent shows a panel that accepts typing immediately: NOT documented by Apple as a recipe. The pieces documented are: nonactivating mask (does not activate owner), canBecomeKey override for untitled windows, makeKeyAndOrderFront. Apple does NOT state that a key, nonactivating panel of an inactive accessory app receives keyboard events immediately, nor how this interacts with macOS 14 activation rules.

Uncertainty: high. Prototype required.

## 6. Global event monitoring and permissions

Sources:
- `.../AppKit.framework/Headers/NSEvent.h` lines 542 to 555
- https://developer.apple.com/documentation/appkit/nsevent/addglobalmonitorforevents(matching:handler:)
- `.../CoreGraphics.framework/Headers/CGEvent.h` lines 266 to 292 and 398 to 408
- https://developer.apple.com/documentation/coregraphics/cgpreflightlisteneventaccess() and .../cgrequestlisteneventaccess()
- `.../IOKit.framework/Versions/A/Headers/hidsystem/IOHIDLib.h` lines 143 to 231
- `.../Carbon.framework/Frameworks/HIToolbox.framework/Headers/CarbonEventsCore.h` lines 2966 to 3000
- WWDC19 session 701 "Advances in macOS Security": https://developer.apple.com/videos/play/wwdc2019/701/

addGlobalMonitorForEvents (header and current doc page agree):
- "Key-related events may only be monitored if accessibility is enabled or if your application is trusted for accessibility access (see AXIsProcessTrusted in AXUIElement.h)."
- "your handler will not be called for events that are sent to your own application."
- The doc's 10.6 list of monitorable types includes both `NSFlagsChanged` and `NSKeyDown`. The docs do NOT say whether flagsChanged counts as "key-related". No distinction between flagsChanged and keyDown is drawn anywhere.
- The page does NOT mention Input Monitoring or kTCCServiceListenEvent at all.

CGEventTapCreate (CGEvent.h): taps "may only receive key up and down events if access for assistive devices is enabled ... or the caller is enabled for assistive device access". If not permitted, "the appropriate bits in the mask are cleared." This header text is old (mentions AXMakeProcessTrusted) and conflicts with WWDC19.

CGPreflightListenEventAccess / CGRequestListenEventAccess (10.15+), header comments only:
- "Checks whether the current process already has event listening access"
- "Requests event listening access if absent, potentially prompting"
- Doc pages have no abstract or discussion. They do NOT name which APIs need listen access.
- Also CGPreflightPostEventAccess / CGRequestPostEventAccess ("event synthesizing access").

IOHIDCheckAccess / IOHIDRequestAccess (10.15+):
- `IOHIDAccessType IOHIDCheckAccess(IOHIDRequestType requestType)`; `bool IOHIDRequestAccess(IOHIDRequestType requestType)`; enum values `kIOHIDRequestTypePostEvent`, `kIOHIDRequestTypeListenEvent`; results `kIOHIDAccessTypeGranted`, `kIOHIDAccessTypeDenied`, `kIOHIDAccessTypeUnknown`.
- ListenEvent: "Request to listen to event through IOHIDManager/IOHIDDevice API. Access must be granted by the user". Request is made on your behalf "in IOHIDManagerOpen/IOHIDDeviceOpen calls."
- PostEvent covers "IOHIDPostEvent API".
- The header does NOT mention NSEvent monitors or CGEventTap.

WWDC19 701 transcript (official, but a talk, not reference docs):
- "Monitoring all keyboard events, including those for other apps, however, requires user approval." Example given is CGEventTapCreate for key events.
- "a listen-only event requires authorization for input monitoring, a modifying event app requires authorization for accessibility features."
- Check status "using the IOHIDCheckAccess function with the kIOHIDRequestTypeListenEvent parameter".
- Also relevant to the no-Screen-Recording rule: for CGWindowListCopyWindowInfo, "the window name and sharing state are not available, unless the user has preapproved the app for screen recording."
- The talk does NOT mention NSEvent.addGlobalMonitorForEvents.

The string kTCCServiceListenEvent: not found in any official Apple source I read. Apple uses "Input Monitoring" (UI) and "listen event" (API).

Secure Keyboard Entry (CarbonEventsCore.h, EnableSecureEventInput): "When secure event input is enabled, keyboard input will only go to the application with keyboard focus, and will not be echoed to other applications that might be using the event monitor target to watch keyboard input." It is reference counted; "Be sure to disable secure event input if your application becomes inactive." Does NOT say whether flagsChanged (modifier-only) events are also hidden, nor which modern APIs ("event monitor target" is Carbon terminology) are affected.

LEADS ONLY (forum titles seen in search results, not read): developer.apple.com/forums/thread/122492 "Why isn't my app required to get permission for input monitoring?"; thread/811443 "Why does NSEvent.addGlobalMonitorForEvents still work in a Sandboxed macOS app". These suggest real behaviour differs from the docs; not ground truth.

Uncertainty: HIGH. Official text is inconsistent: NSEvent docs say Accessibility for key events; WWDC19 says listen-only key monitoring needs Input Monitoring. Which TCC service NSEvent global keyDown/flagsChanged monitors consult on 27.2 is not settled by Apple text and must be tested empirically.

## 7. TCC attribution and code identity

Sources:
- WWDC23 session 10266 "Protect your Mac app with environment constraints": https://developer.apple.com/videos/play/wwdc2023/10266/
- https://developer.apple.com/documentation/security/defining-launch-environment-and-library-constraints
- TN3127 "Inside Code Signing: Requirements": https://developer.apple.com/documentation/technotes/tn3127-inside-code-signing-requirements
- https://developer.apple.com/documentation/servicemanagement/smappservice , .../smappservice/agent(plistname:) , .../smappservice/register() , .../updating-helper-executables-from-earlier-versions-of-macos
- Apple Platform Security, "Controlling app access to files in macOS": https://support.apple.com/guide/security/secddd1d86a6/web

Responsible process (only official definitions found are in the launch constraints context, not TCC):
- WWDC23 10266: "When your app requests a connection to your XPC service, launchd spawns the XPC service and is the parent of that XPC service but your app is "responsible" for that XPC service."
- "If your app later uses NSTask or posix_spawn to launch a helper, then it is both the parent of and responsible for that helper."
- "if the first helper posix_spawns a second helper, the first helper is the parent of the second helper, but the app is responsible for the second helper."
- Launch constraints doc: the OS checks "that the responsible process's executable satisfies the executable's responsible process constraint" (paraphrase; original contains Apple's dash punctuation).
- These sources do NOT say that TCC uses the responsible process for privacy decisions. They do NOT say who is responsible for a LaunchAgent started by launchd (whether from a legacy plist or SMAppService). Apple never states that a launchd-started agent is its own responsible process, though that is the natural reading of "launchd ... is the parent".

LEADS ONLY (search snippets of Apple DTS forum posts, unread): thread/731504 "What is a responsible process?" distinguishes "responsible process" from "responsible code" and says the latter is what shows in TCC; thread/751802 suggests AssociatedBundleIdentifiers when an agent is not attributed to its app; thread/853725 "Is it possible for a launch daemon to inherit TCC permissions from its enclosing app bundle?". Not ground truth.

Platform Security guide: says Accessibility and automation "require user permission" so they cannot circumvent other protections. It does NOT address helpers, attribution, or code identity, and does not mention Input Monitoring or Screen Recording.

SMAppService: agent plist "must correspond to a property list in the calling app's Contents/Library/LaunchAgents directory." register() for a LaunchAgent: "immediately bootstrapped and may begin running", and bootstraps "on each subsequent login". The SMAppService pages say NOTHING about TCC or privacy attribution. "Updating helper executables" says bundle-embedded agents "automatically associate with that app in the Login Items panel": this is Login Items attribution, not privacy (TCC) attribution.

Code identity (TN3127):
- "macOS solves this problem by recording your app's DR in its database of apps authorized to access the microphone. Each time your app tries to access the microphone, macOS checks that this version of the app satisfies the original DR."
- "Ad hoc signed code, called Sign to Run Locally by Xcode, has a DR but it's tied to that specific version of the code."
- "If you tweak the code and run it again, macOS repeats that prompt. Without a DR, macOS can't track this authorization across versions of your app."
- Embedded tool example: app and tool have different identifiers; "This is best practice, as it allows the system to identify the app and the tool as separate items of code."
- Apple Development DR is `identifier "<id>"` plus `anchor apple generic` plus certificate leaf checks; Developer ID DR adds Team ID checks.
- TN3127 uses the microphone as the example. It does not name Accessibility specifically, but describes "privacy-protected resources" generally.

Conclusion on ad hoc rebuilds: per TN3127, an ad hoc signed binary's DR pins that exact build (cdhash), so a rebuild will not satisfy the stored DR and the grant is effectively lost (prompt again, or stale entry in System Settings). A stable signing identity (Apple Development or Developer ID) with a stable identifier keeps grants across rebuilds.

Uncertainty: low on DR and ad hoc behaviour; HIGH on which process TCC attributes an Accessibility check to for a child process or a launchd agent. Apple reference docs do not specify TCC attribution rules.

## 8. LaunchAgent plist keys

Source: LOCAL man page on this machine, `man launchd.plist | col -b` (launchd.plist(5), footer dated 30 July 2019), plus "Updating helper executables" doc above.

- KeepAlive: "controls whether your job is to be kept continuously running or to let demand and conditions control the invocation. The default is false". "Jobs that exit quickly and frequently when configured to be kept alive will be throttled". "The use of this key implicitly implies RunAtLoad". Dictionary sub-keys include SuccessfulExit ("If true, the job will be restarted as long as the program exits and with an exit status of zero"), Crashed, PathState, OtherJobEnabled, AfterInitialDemand.
- RunAtLoad: "launched once at the time the job is loaded. The default is false. This key should be avoided, as speculative job launches have an adverse effect on system-boot and user-login scenarios."
- ThrottleInterval: "by default, jobs will not be spawned more than once every 10 seconds." Value in seconds overrides that.
- AssociatedBundleIdentifiers: "indicates which bundles are associated with this job in the System Settings Login Items UI. If an app installs a legacy plist the plist should include this key with a value of the app's bundle identifier."
- BundleProgram: "an app-bundle relative path to the executable for the job. This key is only supported for plists that are installed using SMAppService."
- ProcessType: unspecified means "light resource limits ... throttling its CPU usage and I/O bandwidth"; Interactive jobs "run with the same resource limitations as apps".
- CAVEATS: "Daemons and agents managed by launchd are subject to macOS user privacy protections."
- Updating-helper doc adds: "The Team Identifier of the Program or ProgramArguments executable in the legacy property list must match that of the app bundle for the AssociatedBundleIdentifiers key." Without the key, System Settings "displays the organization name in the app's signing certificate"; if unsigned and unattributable, it shows "the executable name".

Does NOT say: that AssociatedBundleIdentifiers affects Privacy and Security (TCC) attribution. Both Apple sources scope it to the Login Items UI only.


## Implications for the "Accessibility only" rule

1. Window enumeration, titles, minimise, raise and observation via AX need only Accessibility trust per the AX docs. Using AX titles avoids Screen Recording; CGWindowListCopyWindowInfo window names require Screen Recording (WWDC19 701). Do not rely on kCGWindowName.
2. Global keyboard monitoring is the risk. NSEvent docs say Accessibility suffices for key-related global monitors; WWDC19 says listen-only key monitoring needs Input Monitoring. No Apple text resolves this for NSEvent on 27.2. A Carbon `RegisterEventHotKey` style hotkey or a local monitor in a key panel avoids global monitoring, but RegisterEventHotKey was not part of this reading.
3. Never call CGRequestListenEventAccess or IOHIDRequestAccess(kIOHIDRequestTypeListenEvent), and avoid IOHIDManagerOpen on keyboards and listen-only CGEventTaps: each is documented or presented as an Input Monitoring path.
4. No public AX to CGWindowID mapping exists; the private `_AXUIElementGetWindow` is not in the SDK.
5. Sign with a stable identity; ad hoc rebuilds lose the Accessibility grant (TN3127).
6. Child-process attribution: WWDC23 says a posix_spawn/NSTask child has the spawning app as responsible process; an agent launched by launchd has launchd as parent. Apple reference docs do not state how TCC applies this, so the trust check should be done in, and the grant made to, the same signed binary that calls the AX APIs, and tested in the real launch path.
