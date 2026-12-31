<!--
SPDX-FileCopyrightText: 2026 Plux contributors
SPDX-License-Identifier: Apache-2.0
-->

# Changelog

## 0.7.0

- **The first start waits once (NFR-001, RT-004, ADR-0029):** The first `Plux.initialize` of a process asked the platform's main thread up to eight times, one after the other, while that thread lays out the app's window. The storage directory is now handed over by the Android plugin, the secrets are read beside the main thread, the files of the baseline are read together, and the sync isolate begins the launch (newer baseline, staged release, count of the launch) in the answer it starts with. Nothing a host calls changes.
- **Mini apps (HST-020, ADR-0157):** `PluxMiniApp.open` runs an app of a partner beside the host, in a runtime of its own with separate releases, state, storage, keys and grants; `PluxMiniAppView` shows it in the host's frame. The host offers functions with `PluxHostFunction`, checked by schema, rate and permission, also with pages of its own above the mini app. A plugin kill switch of its identifier closes it.
- **A pass can say what the phone knows about itself (SEC-113, ADR-0152):** with `PluxApplicationSecurity.hints` each pass states whether a call runs, the screen is shown elsewhere or a foreign app controls the phone, as `yes`, `no` or `unknown`, without a new permission.
- **A data source that a function answers (DAT-001, ADR-0156):** a source of kind `function` loads the output of a function the plugin holds a grant for, on the device or on the server, with the cache, selection and mocks of other sources. It answered `PLX-5108` before.
- **The server learns the push token (SYN-060):** the host passes the token of its push SDK to `Plux.setPushToken`; the runtime sends it once the device is registered, and again after the next sync when the server could not be reached. Until now no device sent one, so a silent push for a control check reached none.
- **Money in minor units (DAT-005, ADR-0154):** with `money: minorUnits` a data source reads and sends money as a whole count of the smallest unit, for currencies with 0 to 4 places. Nothing is rounded: an amount with more places is refused.
- **A secret that only the application can read (SEC-112, ADR-0152):** `SecretInput` is a native keypad that keeps the digits of a PIN out of Dart, seals them to a key of the application behind the gateway and overwrites them; the page gets the envelope. The plugin's manifest adds the normal permission `HIDE_OVERLAY_WINDOWS`, so that no other app draws over the keypad.
- **The runtime keeps the application's session and signs its calls (SEC-110, SEC-111, ADR-0152):** `PluxConfig.application` names the operations that start, renew and end a session; the token stays on the sync isolate and never reaches a page. With `requestKey: true` each call carries a pass signed with a key in secure hardware, which `Plux.requestKey()` names for the application's enrolment.
- **The server can vouch for the request key (SEC-037, ADR-0153):** the key is attested at the registration, or enrolled later on a registered device; the binding of a device without one keeps its value.
- **Direct and sealed calls (SEC-033, SEC-034, ADR-0150):** a data source or operation with `transport: sealed` is encrypted on the sync isolate to a key of the application behind the gateway (HPKE, RFC 9180), and its answer is opened there; the gateway sees neither operation nor content. `PluxConfig.application` names the application and its two root keys, `minimumTransport` refuses a weaker way (`PLX-6077`), and a sealed call goes to `secondAddress` when the gateway does not answer. Needs runtime 0.7.0 (`data.transport.v1`).
- **A forced rollback holds (REL-006, REL-060, SYN-014, SYN-060, ADR-0077, ADR-0021, build log #525):** an order in the signed control document now also names the newest release it withdraws. While it stands, those releases are not installed again, whether or not the device had them before, and a newer release is installed as usual and is not taken away when the document is renewed. A withdrawn release that was staged is dropped at the next launch, and one that was rolled back is installed again once the order is withdrawn. A mandatory update to a release up to the last withdrawn one no longer keeps the pages off the screen, and a required release that does not arrive is asked for again at the next check, not at once. A document that cannot be kept, on a full disk, is in force all the same; one that cannot be read holds later releases back until a check has replaced it. Background sync can no longer write its copy of the store's pointer over a rollback: every change of the pointer reads it again under a lock that all engines of the process share, and so does every change of the update metadata's version floors.
- **A person confirms any operation, not only a payment (SEC-028, ADR-0145):** a data source with a `confirmation` has the runtime show a content of codes and values on its own sheet, with the words of the release and every value formatted by its type, and sign the content, the release, the language and the lines with the SCA key. The button works only after the last line was visible; while another app may see or cover the screen the sheet warns, or refuses where the source asks for it. The server checks the signature, or the application does with the evidence, for which `PluxConfig.confirmationIdentity` holds the two texts of its challenge and `Plux.confirmationKey()` gives the public key. The runtime declares `data.confirmation.v1`.
- **The user approves in the app what they started over USSD (USSD-028):** when an app's channel asks for it, a transfer started by phone waits for the same person here. The runtime asks for it (`ScaService.GetAppApproval`) when the app comes to the foreground, when the user signs in and when the notification with `plux: approval` reaches `Plux.handlePushPayload` or `Plux.handleSilentPush`; it shows the summary on the confirmation sheet of every other transaction and signs the server's challenge with the SCA key. Closing the sheet declines. The host's token is exchanged for the audience `plux:approval` only once the server asks who the user is, and the server forgets them at logout. A summary the sheet would not show in full is not signed (`PLX-6072`). An app whose release names no code to dial makes no such call unless a notification asks for it.
- **A phone sends a declared SMS (CHN-027):** `sendSms` calls `MessagingService.SendSms` with a template key, its typed parameters and an idempotency key, never a text, and the runtime now declares `messaging.sms.v1`. A plugin without `sms` (or `sms.anyRecipient` for `to`) and a sensitive parameter are refused with `PLX-6313` before anything is sent; the server's refusals reach `steps.<id>.error`. It needs a user token for the audience `plux:messaging`.
- **An edit keeps what the pages on screen hold (DEV-010, STA-040, ADR-0089, build log #523):** in a dev session every hot-applied bundle built the shown pages from their defaults, so each edit lost what a page held in memory, and the frame's list of the state scopes the edit changed was never read. A page now takes over the memory values of the page it replaces wherever the entry is declared the same, and the scopes the frame names (`page.<entry>`) start from their defaults and are reported to Studio with `PLX-9231`. The scopes of a frame the device refused are reset by the next one that applies; a scope no version of the page declares is ignored. Stored values follow `STA-040` as before, and a form's fields and a component's own state still start again. Nothing changes outside a live dev session.
- **A kill switch applies while a sync runs (SYN-060, NFR-024, REL-006, REL-060, SEC-050, SEC-051, build log #522):** the signed control document was checked after a running sync, which takes minutes when its downloads wait for the device's allowance, so a kill switch or a forced rollback missed its 60 seconds. The check now runs beside the sync and waits for neither it nor a re-attestation. The two keep what they accept in single steps on the state as it is then, so neither puts back a version, a root or a pin the other accepted, and control checks run one after the other. A sync looks again before it accepts a release and before it stages one: after a rollback was ordered it ends as failed (`PLX-3050`, with cause `PLX-3104`) and stages nothing, and under a root that changed meanwhile it verifies the metadata chain again first. A feature that is switched off does not end the sync, since the switch holds in every release. An activation, a revert and the launch's health marks no longer wait for a sync either (SYN-004, SYN-006): one that waited kept an ordered rollback, and every later control check, waiting behind it.
- **Gateway calls are answered while a sync runs (SEC-030, SEC-021, SEC-025, SEC-027, DAT-094, FN-020, build log #518):** the sync isolate reads its commands one after the other, so a page's data source call, a live configuration value, a transaction's challenge and a server function waited until a running sync ended, which takes minutes when its downloads wait for the device's allowance. They now go over the port that authenticates downloads, beside the sync and with the same access token: one exchange serves every request that needs a token, and a refusal drops only the token the refused request carried, so a late one no longer discards its replacement. Calls made after a re-attestation still wait for it, and closing still answers the calls made before it. The enrolment of a transaction key keeps its turn behind the sync, since it can register the device.
- **Stored files that are not public are downloaded as this device (DEP-041, AST-005, SEC-021, SEC-053, DEV-010, ADR-0117, build log #368):** the server serves the files of a public release to anyone and every other file to a device that may have it. A sync, an asset fetched on demand and a full bundle are asked for without credentials first and, on a 404, once more with the device's access token and a DPoP proof of that `GET`; a confidential release's assets and a dev session's files are asked for that way at once; a delta that is not served is replaced by the full bundle. Credentials go to the configured server only, never to a URL of the manifest and never through a redirect, and each request, retry and resume has a proof of its own. A 429 is waited out as `Retry-After` says, up to ten times a file (`RetryPolicy.waits`), without counting as a failed attempt, and the wait ends with the session, the release or the runtime. The dev overlay's background isolate asks the isolate that holds the token for the two headers of each request. Every file is still checked against its signed SHA-256, and a server that serves everything publicly works as before.
- **An icon-only segment whose icon cannot be drawn stays a segment (THM-005, RT-020, build log #300):** explore's `SegmentedButton` names an icon and no label for each segment; where the release has no glyph for it — no icon font, as in the golden harness and the render worker, which compile without one — the runtime reported the missing font and decoded the icon to nothing, and Flutter asserted that the `ButtonSegment` had neither an icon nor a label, so the page failed on every frame. Such a segment now gets the empty square of the icon's size that the `Icon` widget draws for an icon it cannot draw; the report is unchanged, and a segment with a label still shows its label alone.
- **The app's and a plugin's computed state read `data` and `device` (STA-004, DAT-001, Appendix E.2, build log #436):** a computed entry of the app or of a plugin failed with PLX-4002 (no value for root `data` or `device`), as a page's did before ae36352c. Both scopes now read the sources their scope names and the device root, and an entry is computed again when a source's revision, the environment, the locale or the platform (window size, brightness, text scale, accessibility settings) changes.
- **Turning inspect off clears the selection (DEV-030, build log #502):** the selected node's outline stayed on screen, over whatever page was shown, after the Dev sheet's switch turned inspect off, and kept a frame scheduled every frame.
- **A node of a component is placed at its instance (DEV-020, DEV-030, build log #500):** the source map names only a page's nodes, so an overflow inside a component the device reports lands at the component's instance on the page in Studio's Problems list, and a tap there in inspect mode selects that instance. Before, both kept the runtime's path (`home/11/<component>/2`), which Studio cannot find.
- **A device names a node as Studio does (DEV-030, CMP-041, build log #499):** the dev bundle's source map gives a node of a page as `/pages/<page ID>` and its JSON Pointer in the page document (`/pages/<id>/root/slots/body`), so an overflow the device reports lands at its widget in Studio's Problems list, a tap in inspect mode selects it, and Studio's highlight finds it. It gave the bare pointer, which names no page. A node of a component keeps the runtime's path.
- **Media from Plux storage, fetched when shown (AST-005, ADR-0122, build log #428 and #446):** an asset the bundle marks on demand — every video and audio file, and an image, Lottie or Rive file whose index entry says `"delivery": "onDemand"` — is left out of the baseline and of every sync; the release records its files (`ReleaseRecord.onDemand`, absent from older records). The first time a widget shows it, the active release downloads it from the object route with the renderer's pinned client (`ActiveRelease.fetchOnDemand`), stops past its signed size, checks its SHA-256 off the UI isolate before anything reads it, and keeps it in the store, where garbage collection keeps it while a kept release lists it; callers asking at once share one download. A file that would take the kept releases past `device.diskQuota` is refused before it is fetched (PLX-3030), a mismatch is PLX-3045 and never kept, and a failed download is PLX-4002, each reported. An on-demand image shows through the new `PluxOnDemandImage`, and a widget package reads a media asset `asset:<key>` its plugin lists in `dynamicAssets` with `NodeContext.assetFile`, which returns the checked stored file, or null with a report.
- **A page its guards sent to sign-in follows the sign-in (NAV-013, build log #495):** a page whose guards decided its entry in place — a shell tab's first page, a `PluxView` — ran them once, so with the Dev app's stand-in user on, the Account tab still showed the sign-in page it had been sent to. It now runs them again when the sign-in state changes: a new auth delegate (`Plux.setAuthDelegate`), a new user context (`Plux.setUserContext`) or `Plux.notifyAuthChanged()`, new, which a host calls when its delegate's user signs in or out with the same delegate.
- **A page whose bundle cannot be checked is refused, never entered past its guards (NAV-009, SEC-052, build log #496):** before a page's guards ran, its sections were checked on a background isolate; when that check could not run — an isolate that did not start, as when the system was short of memory — the decision entered the page without running its guards, and the page could open past them once a later check passed. It now refuses the entry: the page's fallback shows the check's own error, or `PLX-4102` naming the failure. Seen as an intermittent guard test in a full suite run.
- **Cupertino back buttons draw their chevron, not a stray character (RT-061, ADR-0120, build log #426):** `cl-welcome` and `cl-queue` showed a CJK glyph before "Back": Flutter's Cupertino widgets draw `CupertinoIcons` from the font of `cupertino_icons`, which no Plux package depended on, so a host without it fell back to a system font. `plux_flutter` now depends on `cupertino_icons` (MIT, about 250 KB), so every host bundles the font.
- **PLX-6009 says which Play Integrity error it was (SEC-009, SEC-092, build log #409):** on Android a failed integrity token now carries Play Integrity's own error code (`StandardIntegrityErrorCode`, an integer such as `-8` for too many requests) as `integrityCode` in the error's details, for the developer's reports and the Dev app's Problems tab. Only an integer is echoed; the message is unchanged, and the end user's fallback shows neither. It is the device's own status: no evidence, token or key identifier.
- **`nameStepperControls` (WGT-002, build log #489):** the decoder of the new `StepperControls` enum is exported for `plux_components`, whose `Stepper` hides Flutter's Continue and Cancel with `controls: none`.
- **A `FilledButton` takes an icon slot (WGT-002, build log #473):** mt-buttons' "end" button looked like its "start" one: the star was the first child of the label's Row, and a `ButtonStyle`'s `iconAlignment` moves only the icon of Flutter's `FilledButton.icon`. `FilledButton` gains the slot `icon` (revision 2, runtime 0.6.0); while it is filled the button is built by `FilledButton.icon` with the child as its label, so the style's `iconAlignment` puts the icon at the start or the end. Without it the button is built as before. Its builder is now written by hand, as the floating action button's is, and keeps the `enabled` gate of row 396; Studio's canvas places the icon the same way.
- **A button can be disabled by a condition (WGT-002, build log #396):** `FilledButton`, `ElevatedButton`, `OutlinedButton`, `TextButton`, `IconButton`, `FloatingActionButton` and `CupertinoButton` take `enabled`, a bool that may be bound and is true by default (their descriptors' revision 2, runtime 0.6.0). While it is false the button gets none of its callbacks, so Flutter draws it in its disabled style and none of its actions run. A button was drawn disabled only when it had no action, so ln-interests' SubmitBar drew Done enabled with nothing picked and only checked `props.enabled` when tapped. The generated builders gate every event of a widget whose `enabled` no Flutter parameter takes; the floating action button's hand-written builder does the same.
- **An image named by data as `asset:<key>` shows an image its plugin lists (AST-004, build log #456):** Apply Register's API answers listing photos, merchandise and speaker avatars as `asset:<file>`, and every such image failed with PLX-6030: an image URL must be HTTPS on a declared domain, and an image's `asset` takes only a fixed `$asset`. A plugin now lists the images its expressions may choose in `dynamicAssets`, which the compiler carries in its bundle with their keys (`Meta.dynamic_assets`), and an image source whose `url` is `asset:<key>` shows the listed asset of that key from the release, checked against its hash like any asset. Any other `asset:` key shows the image's error slot and is reported (PLX-4002): it is never requested and never resolved to an asset the plugin does not list.
- **A problem a node reports on the device names the node in Studio (DEV-020, CMP-041, build log #423):** the dev bundles' source maps were never read on the device, so inspect mode and the problems a node reports gave the runtime's own path (`<plugin>/<page>/<node index>`), which Studio could place only at the page. The active release now looks a node's document path up in its development bundles' source maps (`Plux.devSourcePointer`); a Flutter error inside a node carries it as `docPath`, and the dev session's error event sends it as the node's path, which Studio's Problems place on the widget. A release bundle has no source map, so nothing changes there.
- **The KYC capture step speaks the locale (SEC-090, I18N-004, build log #478):** its hint, buttons and quality messages were English on every locale (vf-id, vf-selfie under German); they now read the runtime strings `plux.kyc.*`.
- **An unset prop keeps Flutter's default where Flutter's parameter is nullable but has one (WGT-002, ADR-0031, build log #466):** mt-inputs' `CupertinoTextField`s had no border or fill and a black placeholder on the phone: the generated builder passed `decoration: null` and `placeholderStyle: null`, and an explicit null replaces Flutter's rounded border and its placeholder grey. A `TextField` with no `decoration` lost its underline the same way, a `CupertinoListSection` with no `topMargin` its top margin, and `autofillHints` of `TextField` and `CupertinoTextField` became null. The generator now follows such a decode with Flutter's default, or leaves the argument out while it is null when the default is private.
- **A `Scrollbar` shares a controller with the scroll view it wraps (WGT-002, RT-020, build log #463):** mt-scroll's four Scrollbars with `thumbVisibility` sit in a page whose own `SingleChildScrollView` takes the PrimaryScrollController and hides it from what it holds; each failed Flutter's assertion "A ScrollController is required when Scrollbar.thumbVisibility is true" as the page opened and showed no thumb. A horizontal list never inherits the primary controller either, and desktop lists do not take it. The builder is now written by hand: the scrollbar owns a controller and gives it to the scroll view below as its primary one on every platform, along the axis its orientation names (horizontal for `top` and `bottom`, else vertical).
- **A dismissed `Dismissible` leaves the tree (WGT-020, RT-020, build log #462):** mt-gestures' cards have no `onDismissed`; after a swipe the card collapsed but Flutter's `Dismissible` stayed mounted, and the next build of it (a theme, text-scale or reduce-motion change while the page was in the stack) failed Flutter's assertion "A dismissed Dismissible widget is still part of the tree" and showed an error in place of the card. A node cannot remove itself, so once dismissed it now builds nothing, and `onDismissed` still fires. In an item template the item that takes a dismissed item's place, once `onDismissed` removed it from the list, gets a `Dismissible` of its own; it inherited the dismissed one.
- **A text field's keyboard action is one the platform offers (WGT-002, build log #461):** a `TextField`, `TextFormField`, `CupertinoTextField` or `DropdownMenu` with `textInputAction` `continueAction`, `join`, `route` or `emergencyCall` took focus on Android but opened no keyboard, and nothing reached Studio's console: Flutter asserts that Android keyboards lack these actions (and iOS keyboards `none` and `previous`) as the field attaches, so its connection never opened. The decoder of `TextInputAction` is now written by hand: an action the platform does not offer leaves Flutter its default action, so the keyboard opens, and is reported once per node with PLX-4002.
- **A `KycCameraCapture` step fits a box shorter than it (SEC-090, RT-020, build log #472):** the step's guide, hint and buttons need about 225 dp (document) and 317 dp (selfie) at 160 dp wide, and mt-l2's 160 x 120 boxes overflowed by 105 and 197 px. In a bounded box the step is now laid out at the box's width and drawn smaller when it is taller, so it stays inside and still takes taps; in a scroll view it is laid out as before.
- **A `DualCalendarDatePicker` chooses a day when nothing listens, and circles today (WGT-002, I18N-003, build log #467):** mt-l10n's four pickers have no `onChanged`, and every day was drawn disabled, grey at about 2.4:1, and could not be chosen. Like Flutter's `CalendarDatePicker`, whose `onDateChanged` is required, the picker now keeps its own selection and enables every day of its range; `onChanged` fires when it is handled. Today is circled in the primary colour while it is not selected.
- **A remote image that failed is not fetched again on every build, and is reported once (AST-002, RT-014, build log #470):** a page that built or opened again fetched a failed image again, and its node reported PLX-4002 on every build — 40 lines for mt-paint's four images, which went on while another page covered it. A failed fetch now fails again at once, with the same error, until the host says the network is back (`Plux.setNetworkAvailable(true)`) or the app returns to the foreground, and a node reports an image failure once.
- **Every error Flutter reports reaches a dev session, once (DEV-020, build log #471):** `Plux.reportFlutterError` reported only an error whose information names a render object inside a Plux node, so an assertion in a post-frame callback (a Scrollbar's check of its controller) or one thrown from a gesture or focus handler (an unsupported `TextInputAction`) never reached Studio's console, even in debug, and the walk saw "0 errors" on a broken page; a layout error was reported again each time Flutter reported it. In builds with the device tools, an error that names no render object is now recorded as PLX-4001 with the route on screen (`details.route`), for the dev session only — not telemetry or `PluxConfig.onError`; one inside a node keeps its node path, and one that names a render object outside every node is still the host's. The same error for the same node or route is reported once per release, and the message is the summary of a Flutter error or an assertion, or only the type of any other error, whose text may hold app data.
- **A typography token sets a text's type, not its colour (THM-001, build log #465):** a `typography.<style>` role was read from the theme's text theme with its colour, onSurface, so a `Text` whose style named the token drew in onSurface wherever it was; inside a `FilledButton` or a filled `CupertinoButton` that overrode the button's onPrimary foreground, and the labels read navy on indigo, about 2.8:1. The role now carries the family, size, weight, letter spacing and height only, so the text takes the colour around it (a button's foreground, the page's onSurface); a style that sets `color` over the token keeps it.
- **The default fallback panel says what happened (RT-020, I18N-004, build log #485):** the panel drew only an icon and, in debug builds, the code; "Content unavailable" was only a screen-reader label. The message is now visible under the icon in the runtime's locale, the code stays below it in debug builds only, and a panel that fills a route that can be popped offers a back button.
- **Slider and progress values are spoken as the locale writes a percent (I18N-011, A11Y-001, build log #483):** under German a screen reader heard "27%" on a `Slider`, `RangeSlider`, `LinearProgressIndicator` and `CircularProgressIndicator`, where German writes "27 %" with a no-break space. Flutter's default `semanticFormatterCallback` and `semanticsValue` write `(v*100).round()%` for every locale. The generated builders now give them the percent of the locale data in scope (a slider's value is taken over its `min` to `max`); a `semanticsValue` the document sets is kept, and without locale data Flutter's text stays.
- **Plural runtime strings (I18N-004, build log #486):** `RuntimeStrings.plural` chooses the key `base.zero` to `base.other` by the CLDR plural category of the locale; `plux.rating.stars.*` and `plux.chart.label` are new runtime strings.
- **The Cupertino date wheel is written in the locale (I18N-004, I18N-011, build log #475):** a German wheel read "Dezember / Fri 11 / 2026" with the month first. The day and its weekday now come from the locale data ("Fr 11"), the column order and the date-time order from the locale's Flutter strings, and the hour and minute semantics are plurals in the locale.
- **The runtime's own labels are shown and spoken in the locale (I18N-004, A11Y-001, build log #477, #479):** the one-time code field's label and error, the PIN pad's "0 of 6 digits entered" and "Delete", the secure field's and masked value's Show/Hide and the lock screen were English on every locale. They are now runtime strings (`plux.otp.*`, `plux.pin.*`, `plux.secure.*`, `plux.masked.*`, `plux.lock.*`) in English, German, Arabic and Amharic, as are the strings of the KYC step and the scanners (`plux.kyc.*`, `plux.scanner.*`).
- **Flutter's labels and a dialog's barrier are read in the locale (I18N-004, A11Y-001, build log #479):** under German, screen readers heard "Collapsed" on `ExpansionTile`s, "30000 characters remaining" on counted text fields, "Tab 1 of 3" on Cupertino tab bars and "Dismiss" on every dialog. The runtime's Material and Cupertino localizations now answer the expansion hints, the remaining character count (a plural, with the count in the locale's digits), the Cupertino tab label and the timer picker units from the locale's Flutter strings, and a dialog's or sheet's barrier is labelled in the runtime's locale rather than the host app's.
- **A calendar's week starts on the locale's first day (I18N-004, I18N-011, build log #476):** German calendars started their weeks on Sunday: the runtime's `MaterialLocalizations` read `firstDayOfWeekIndex` from the ARB data, which never carries it, and fell back to English. It now answers from CLDR's week data for the requested locale (as Flutter's own localizations do through `intl`): Monday in German and `en-GB`, Sunday in English and Amharic, Saturday in Arabic and Persian.
- **`DualCalendarDatePicker` names months and eras in the page's locale (I18N-003, I18N-004, build log #474):** the grid wrote its month names from a built-in English table in every locale, so German pages read "December 2026" and "December 2026 – January 2027" beside German weekday letters, and an Ethiopic year of the current era read "AA". The title, the secondary calendar's span and the day labels now format with the locale data in scope (skeletons `yMMMM`, `LLLL` and `y`, which the compiler keeps): "Dezember 2026", "Radschab 1448 AH", "Dezember 2026 – Januar 2027", "Tahsas 2019 AM". Without data the English names remain, with the Ethiopic eras in CLDR's order.
- **Studio's open-screen replaces the screen it opened before, and opens a tab's page in its shell (DEV-011, NAV-005, build log #431, #448):** each open pushed the route as a deep link does, so after N opens N pages stayed alive, kept building and logging, and one secure page kept the window secure for every later one; a route a shell tab starts at opened outside its shell, where its `switchTab` failed with PLX-4102. A dev open now replaces the pages above the app's entry, so Back returns to the entry; a tab's start route is shown on that tab by the shell on screen, or opens in its shell above the entry. Deep links and push payloads still push.
- **What the runtime builds in a sliver's place is a sliver (WGT-012, RT-020, DEV-020, build log #432):** a `CustomScrollView` page showed Flutter's red error screen, "A RenderViewport expected a child of type RenderSliver but received a child of type RenderErrorBox", and no PLX error was reported. The runtime took `SliverPersistentHeader` for a box, so a test ID or semantics wrapped it in a box `Semantics`, and a dev session in its box node marker; a hidden or failed node, a placeholder and a component's fallback built a box wherever they were. A box in a viewport fails as it is attached, and the `ErrorWidget` that replaces it is a box too. `SliverPersistentHeader` is now a sliver; in a sliver's place a hidden or failed node builds an empty `SliverToBoxAdapter`, a placeholder and a fallback are shown in one, a component node takes `SliverSemantics`, and no node marker is added. A failed node there is reported as `PLX-4001`, and its boundary shows the fallback.
- **A page's and a component's computed state read `data` and `device` (STA-004, DAT-001, ADR-0119, build log #436):** the compiler checks computed state in the full scope of its page or component, and the runtime evaluated it with no `data` and no `device` root; a page entry such as `first(data.reg.value ?? [])` failed with PLX-4002 "no value for root "data"" and stayed null. Computed entries now read the page's data sources and device, as its nodes do: an entry is evaluated again when a source it reads changes (it watches the source's revision, as a node does) and after a build that changed the device, and only then.
- **Studio's open-screen passes object, list, map and money parameters (DEV-011, build log #434):** a dev session's `openScreen` sends every parameter as text, and the runtime converted it as a deep link's, which cannot carry a composite value, so a page with `current: Filters` or `amount: money` refused to open with PLX-4101. The text of a parameter of such a type is now JSON there, converted strictly by the type; a deep link's or a redirect's text keeps the text-only rule. `PageRenderer.textParams` takes `json`.
- **A page's `onResume` and `onLeave` run after the frame (ACT-002, build log #450):** the page heard its route become or stop being the top route while the tree was building, and ran the handler at once; a step that changed state or the environment there, such as `setThemeMode`, failed with "Tried to modify a provider while the widget tree was building" or marked widgets for build mid-build. The handlers now run after the frame, as `onInit` and `onEnter` do, in order and once per change.
- **A data request survives the Dev tools attaching meanwhile (DEV-020, DAT-001, build log #435):** `DataClient` read its dev tap twice, once when a request began and once when it ended; a request that began before the Dev tools attached ended with "Null check operator used on a null value", and its source lost its result (PLX-4001 on a page node). A request now reads the tap once, and reports only to the tap it began with while that one is still attached.
- **The Cupertino date picker writes a year as a year (I18N-004, I18N-011, build log #429):** `CupertinoLocalizations.datePickerYear` formatted the year as a number, with the locale's grouping, so the picker's year column read "2,026"; it now uses the locale's year format (skeleton `y`), as `MaterialLocalizations.formatYear` does, in the locale's digits.
- **`Plux.initialize` decodes the AVIF probe once, and keeps its answer (NFR-001, ADR-0027 Revision 2026-12-09):** every call decoded the probe image again, which allocates a platform decoder — 174–226 ms of the 218–288 ms a later call took on a Galaxy A34. The answer does not change while the process runs; a later call now takes 10–30 ms there. The answer is also kept in `avif-probe.json` in the storage directory, with the runtime's version, the engine's Dart VM, the operating system's build and `hostBuild`; a launch with all four the same takes it and decodes nothing, so the first call in a later launch no longer waits for the decode (161–266 ms of it there).
- **The sync isolate makes its HTTP client at its first request (NFR-001):** it made the platform's client before answering the runtime, and `Plux.initialize` waited for it — 234 ms the first time in a process on a Galaxy A34. The first call there now takes 230–310 ms, from 450–600 ms.
- **`Plux.initialize` shows its steps on the timeline (NFR-001, RT-004):** `plux.initialize.<step>` spans (storage, keys, avif, root, syncWorker, security, state, startup and its importBaseline, activate, beginLaunch and load) under `plux.initialize`, and `plux.sync.start` with its messenger, store, engine and loadSettings in the sync isolate.
- **A page is drawn from a snapshot while it moves in or out (NAV-010, NFR-002, ADR-0119):** `PluxPageRoute` draws the page entering or leaving, and the page beneath while another moves over it, from a snapshot taken when the transition starts, as Flutter's zoom transition does, and draws it live again once the transition ends. Impeller keeps no raster cache, so each frame of a transition drew both pages again in full: on a Galaxy A34 the middle of the platform transition cost about 15.5 ms of raster a frame, and about 4 ms from snapshots. The page holds still for the transition; one with a platform view, one the user drags back with a gesture, and a route whose new `allowSnapshotting` is false move live. `PluxTransition.none` takes no snapshot.
- **An expanding text field draws (WGT-002, build log #419):** a `TextField`, `TextFormField` or `CupertinoTextField` with `expands: true` and no `maxLines` got the default of one line, which Flutter refuses for a field that expands, and showed an error in place of the field. While a field expands, `maxLines` and `minLines` now take only what the document gives.
- **A segmented button's selection reaches its action as a list (ACT-001, PXL-002, build log #415):** `SegmentedButton` reports its selection as a set, and the runtime passed the set to the action unchanged, while the event's payload is declared `list<string>`; an expression such as `first(event)` failed its step with "arguments of first do not match its signature", so picking Dark in a theme picker showed an error and changed nothing. A set now reaches PXL as a list, in its iteration order.
- **Debug and profile builds register without the platform's attestation (SEC-008, ADR-0012, build log #409):** `PlatformAttestation` in a debug or profile build always offers development evidence for registration and SCA enrolment and calls neither Play Integrity nor App Attest; it tried them first and fell back only where the platform had no service, so a Play Integrity failure stopped the Dev app from joining with PLX-6009. It gives no per-request evidence either (`integrityToken` and `assertion` answer null), so a re-attestation uses development evidence too; on Android it asked Play Integrity for the re-attestation token on every build and failed with PLX-6009 where no project was set. A function that requires per-request evidence (FN-020) refuses a debug build, as it refuses emulators. Release builds are unchanged, and the server still accepts development evidence only where the development provider is enabled, never in production.
- **Clearing the data cache never fails on a write that lands meanwhile (DAT-010, build log #413):** the file cache moves its directory aside in one rename, then deletes it; it deleted the directory in place, and a write that created its file while the delete ran made the clear fail with "Directory not empty" (errno 39). No entry written before a clear is readable once it returns, a write during it goes into a new directory, and a directory moved aside that cannot be deleted is deleted by the next clear.
- **The first icons draw with their pages (THM-005, NFR-002):** when a release becomes active, the icon fonts of the app bundle, the entry route's plugin and each shell tab's plugin start loading, so the tab bar and the first pages draw their icons with their first frames; on the phone the tab bar's icons were empty boxes for about 330 ms and the home page's for 230 ms after its first frame. Other plugins' fonts still load when a page of theirs first needs one. An icon font's load is a `plux.iconFont.load` timeline event.
- **A shell builds a tab's page when the tab is first shown (RT-011, NAV-005, ADR-0119):** as `plux_go_router`'s `StatefulShellRoute.indexedStack` does, and keeps its stack afterwards; it built every tab's page when it opened, four pages in the first frames of Apply Register. A tab's load actions now run when the tab is first shown.
- **A node that builds again does not build its children again (RT-012, ADR-0119):** a node that rebuilt for the state or data it reads made new widgets for its children, so its whole subtree built again; on Apply Register's home a data load built 146 and 193 nodes. It now returns the widgets it made for them before, and a child builds again only for what it reads itself or when its scope changes.
- **A data source's change rebuilds only the nodes that read it (RT-012, DAT-001, ADR-0119):** a node subscribes to each source its bindings read, and to the source a `DataScope` node names, as it does to the state it reads; a load, a refresh or a failure built the whole page again — on Apply Register's home a pull to refresh built its 228 nodes twice (14–21 ms each on a Galaxy A34). A binding that reads the whole `data` root, or a source by a computed name, follows every source.
- **A page builds again only when what it reads changes (RT-012, NFR-003, ADR-0119):** every node of every page in a shell was built again on each frame of the keyboard's animation, on each tab switch and on each push or pop above the page — about 355 nodes on Apply Register's home, 42–88 ms of UI thread per event on a Galaxy A34 in a profile build. A page now reads only the parts of the `MediaQuery` it shows (width, text scale, motion, contrast, bold text, screen reader, platform brightness), returns the very widget it built when none of what it reads changed, and compares host themes by value as well as identity (`Theme.of` returns a new localized copy once more than five themes are alive, so the shell and every page resolved their themes from tokens again on every tab switch). A new control document still builds open pages again, so flags and experiments read in them change at once (ABT-006).
- **A mock switched on a paired device applies at once (DEV-031, DAT-080, build log #398):** a dev session's mock selection now notifies its sources, so `switchMock` and `openScreen` reload every started source whose own selected state changed — a plugin-level source or one on the page on screen shows the new mock state at once, and clearing it loads the source for real again, bypassing the cache; it showed only after the source happened to reload. Sources not started stay idle, and a disposed source stops listening.
- **A list showing a status slot stays a scroll view (WGT-012, build log #394):** a `ListView` or `GridView` that shows its `empty`, `loading` or `error` slot keeps a scroll view with its own scroll props, the slot filling its viewport inside its padding, as Flutter's own list stays scrollable with no items; the slot replaced the scroll view, so pull to refresh could never fire on an empty inbox or a failed list, and the slot sat where the parent put it. With items nothing changes.
- **A sheet page's drag handle sits on its own surface (THM-002, build log #393):** a page shown as a bottom sheet draws the drag handle its app's theme asks for (`bottomSheetTheme.showDragHandle`) inside the surface it paints, in Material 3's look; its route no longer draws the host theme's, which floated on the scrim above the sheet. A sheet that cannot be dragged away shows none.
- **`device.locale` is the app's effective locale (I18N-005, spec Appendix E.2, ADR-0066, build log #370):** pages, guards and the app's and plugins' own action graphs read the tag the release resolved, one of the app's supported tags, so a language picker can compare it with them; it was the host's tag (`en-US` for an app in `en`), and guards and pages could disagree. `PageRenderer.runGuard` takes the effective `locale`.
- **Layout errors reach the dev session (DEV-020, RT-020, ADR-0031, build log #390):** `Plux.reportFlutterError(details)` reports a layout or paint error that Flutter gave the host's `FlutterError.onError` as `PLX-4001` with the path of the Plux node that holds the failing render object, so Studio's console shows it with the node; it returns false for an error outside every node. Plux still sets no handler: a host calls it from its own. Nodes are known on screen in builds with the device tools.
- **`env` reads the configured environment's variables (GOV-010, ADR-0061, build log #364):** app bundles carry each app variable's value per environment, and `env.<name>` in pages, components, actions, guards and shell labels reads the one of `PluxConfig.environment`; a variable that environment gives no value is null.
- **An unreadable font file is reported (THM-004, build log #299):** a font asset file the store no longer holds is reported as a `PluxException`, as a file that fails its check is, and the app's other fonts still load; it escaped as an uncaught `PathNotFoundException`.
- **A toast closes before its first frame (build log #299):** a `showToast` whose time runs out before a frame built it is removed, then disposed; it was disposed while still in the overlay, which asserts in debug builds.
- **`PositionedDirectional` (WGT-002, build log #148):** a child of a `Stack` placed by its `start` and `end` edges, which follow the reading direction, so an overlay such as a favourite button on a photo stays on the same side as the text in Arabic. Its props are `Positioned`'s with `start` and `end` for `left` and `right`.
- **The AVIF probe is what the variants are (CMP-030, build log #278):** the image the runtime decodes at start to decide whether a device is offered AVIF variants now has an alpha plane, as a transparent PNG's variants do, so a decoder that handles opaque AVIF only is offered WebP instead of failing on the variants; it is still 1×1, the smallest a variant can be. The probe runs beside the store's opening instead of before the sync isolate starts.
- **A host knows when a dev bundle arrived (DEV-001, build log #247):** `DevChannel.applied` counts the dev bundles that arrived and were not refused, so a host waiting for its first screen can say Studio has sent nothing yet instead of that the app has no entry screen.
- **A dev socket the server closes says why (DEV-021, build log #276):** the dev channel prints the server's close code and reason once per distinct reason; `StreamFrame.closeReason` carries a WebSocket's close reason.
- **The runtime declares the PXL locale groups (BND-008, PXL-006, build log #257):** `pxl.format.v1`, `pxl.l10n.v1` and `pxl.calendar.v1`, which it has evaluated since 0.5.0, are now among its supported features; a bundle using `format.*`, `t`, `plural` or a calendar was refused with `PLX-3010`. A test keeps the declared groups equal to the groups the evaluator implements.
- **A refused dev bundle is kept for the host (DEV-010):** `DevChannel.refused` holds why the last dev bundle was refused, and is cleared once one applies.
- **A readConfig step can name its value's type (DAT-090, `enum.ConfigValueType.v1`, build log
  #112):** with `type` set, the step's output has that type; a value the server holds with
  another type fails the step with `PLX-6074`, and a decimal arrives as an exact `decimal`
  rather than its string.
- **A database source can watch the record a page names (DB-006, `db.v2`, build log #106):**
  a filter's comparison takes `"param": "<name>"` in place of a `value`, and the source's `params`,
  bound in its scope like a REST source's, give it when the watch starts; values reach the
  database as bound SQL parameters, never as SQL text.
- **A text style can start from another (WGT-004, build log #84):** TextStyle revision 2 adds
  `base`, usually a typography token; the style's own fields are merged over it as
  `TextStyle.merge` does, so a headline in another colour keeps the theme's type scale.
- **A screenshot says what it was drawn under (DEV-033):** the `screenshot` event carries the
  device's dark mode, text scale and the logical heights of its system bars, so Studio draws its
  canvas the same way to compare them.
- **A device joining a dev session sends what it already holds (DEV-020):** the problems the
  runtime reported and its last sync stage go first, so the session's console shows what the
  device's own debug log shows; the rest is what happens from then on.
- **A phone signed in to the Plux Dev app (DEV-002, ADR-0104):** `DevPhone` claims the sign-in of
  Studio's QR code (`DevSignInLink`, `plux-dev://signin?…`) with a P-256 key it creates in the
  platform keystore, completes it with the number Studio shows, keeps the phone token in the
  platform's encrypted secret store, and lists the person's apps and joins their Studio sessions
  with a number match; every call carries a DPoP proof of that key (`DevPhoneException` says what
  failed, a lapsed or revoked sign-in forgets itself).
- **The dev channel says when it is live (DEV-020):** `DevChannel.link` is `connecting`, `live`,
  `reconnecting` or `ended` as the socket opens, drops and comes back, for a status the developer
  sees.
- **`Plux.entryRoute`:** the app's entry route in the release pages render from, following it
  (a dev bundle that changes it included), so a host such as the Dev app opens the entry screen.

- **The dev socket's proof names its HTTP request (DEV-002):** the DPoP proof of the dev socket
  carries `htu = https://…/dev/socket` (`http` for `ws`), the request that opens the WebSocket
  (RFC 9449 §4.2), as the server checks; it carried the `wss://` URL, which the server refuses, so
  no device could connect. The proof also carries the server's current DPoP nonce
  (`PluxApiClient.tokenlessProof`), which the server requires of every device proof (SEC-024). A
  socket that does not connect is printed (`debugPrint`), once per reason.

- **A dev socket that stays live (DEV-021):** the device pings the dev socket every 10 s
  (`StreamRequest.pingInterval`), so a link that died without closing is found and the socket
  reconnects; `PluxDevPairing.reconnectNow()` ends the reconnect wait at once, for a host to call
  when the app returns to the foreground.
- **The dev channel uses the host's WebSocket client (DEV-002):** a paired device opens its dev
  socket with `PluxConfig.webSocketClient` when the host gives one, as the runtime's other
  WebSockets do, so a host that trusts its own certificate authority (the Plux Dev app with
  `PLUX_DEV_CA`) can pair with a development server; without one it keeps `dart:io`'s default.

- **Opt-in background sync (SYN-014, ADR-0092):** `PluxConfig.backgroundSync`
  (`BackgroundSyncConfig`, off by default; interval default 360 minutes, never below 15;
  network, charging and battery constraints). Android schedules a unique periodic WorkManager
  job (`androidx.work:work-runtime`); iOS a `BGAppRefreshTask` under the identifier
  `dev.plux.backgroundSync` that the host declares in its `Info.plist`. A headless Dart entry
  point runs the sync worker, verifies and stages a release and never activates it.
  `PLX-3500`–`3503`.

## 0.6.0

The runtime of Plux Phase 9: controls, experiments, reconstruction and the enterprise seams.
Not released yet.

- **Signed control document (SYN-060, SEC-142):** the device applies the signed control
  document on start-up and on each sync; a switched-off graph, source or function fails with
  its own code; a kill switch applies only on the devices its rule matches; the verifier layout
  is generated from the schema.
- **Flags and experiments (ABT-002):** flags and experiment allocations are read from the
  control document; the device assigns its variant from the bundle's embedded defaults, and
  `Variant` nodes render the assigned branch.
- **Device targeting and reconstruction:** sync sends the device's targeting inputs and the
  reconstruction inputs; the viewer host verifies reconstructions under build-time pinned root
  keys and renders them in a reconstruction mode.
- **Mandatory updates (REL-070):** the update screen shown while a mandatory update is
  pending, with `PluxConfig.updateScreen` for the host's own.
- **Errors and limits:** the Phase 9 error codes and limit keys the runtime reads.

## 0.5.0

The runtime of Plux Phase 8: localisation, accessibility and the catalogue catch-up. Not
released yet.

- **Locale data and switching (I18N-001–I18N-006, I18N-011, I18N-012):** each app locale's
  reduced CLDR data, Flutter's widget strings and the runtime's own strings arrive in the app
  bundle and are parsed off the UI isolate; `LocaleController` resolves the effective locale
  along the CLDR parent chain (`setLocale`, `Plux.setLocale`, `PluxConfig.locale`, the host),
  follows host locale changes and switches without a restart, keeping page state; text
  direction, Plux's own Material, Cupertino and Widgets localizations, Latin or native digits,
  per-locale assets and node `localeOverrides`; missing messages fall back along the chain
  with `PLX-4401` and a sampled `l10n_missing` event.
- **Formatting and calendars (I18N-001, I18N-003, PXL-006):** ICU MessageFormat, numbers,
  currencies, dates and plurals from CLDR; Gregorian, Ethiopian, Umm al-Qura and Persian
  calendars; the PXL `format`, `l10n` and `calendar` groups; `DualCalendarDatePicker`.
- **Accessibility (A11Y-001–A11Y-008):** semantics on every builder, minimum tap targets from
  the descriptors, focus order, groups, heading levels, `announce`, `setThemeMode`, reduce
  motion and high contrast.
- **Catalogue catch-up (ADR-0071):** the Appendix C widgets of P3–P5 that had no descriptor,
  including the Layer 2 money, form, commerce and status components; `PluxWidgetPackage` for
  optional widget packages (`plux_charts`, `plux_components`, `plux_markdown`, `plux_player`,
  `plux_maps`, `plux_maps_google`, scanner widgets in `plux_scanner`, `SignaturePad`,
  `LottieView`, `RiveView`).
- **Size (RT-060, RT-061):** the catch-up grew the core past its budgets, so the Layer 2
  components most apps do not use and the Layer 1 widgets that pull large parts of the
  framework (`Table`, `ReorderableListView`, `NestedScrollView`, `DataTable`, `Stepper`,
  `SearchBar`, `SearchAnchor`, `Autocomplete`, `CalendarDatePicker`, `NavigationRail`,
  `CupertinoPicker`, `CupertinoDatePicker`, `CupertinoContextMenu`, `Draggable`, `DragTarget`,
  `InteractiveViewer`) moved to the optional package `plux_components`: register
  `PluxComponents()` in `PluxConfig.widgetPackages`. The public API gains what a widget
  package needs: `NodeContext.validateFields`, `filePicker`, `fileUpload` and
  `reportDevicePackageMissing`, the decoders and value types the moved builders use
  (`Money`, `Decimal`, `PluxLocaleScope`, `PluxLocaleData`, `keepScope`, …) and the phone and
  IBAN checks.
- **Integration (SEC-080, SEC-041, AST-002, SCH-012):** widgets that need a device API are
  refused without it; every remote image, Markdown image, Lottie and Rive file loads only from
  a declared HTTPS domain through the pinned client; under `pinnedMediaOnly` network video and
  audio are downloaded through the pinned client first (`media.pinnedDownloadSize`); overlays
  keep the page scope; sensitive event payloads are redacted from traces.

## 0.4.0

The runtime of Plux Phase 6, milestones S0–S6: device trust, configuration, update
metadata and transport. Not released yet.

- **Device keys and DPoP (SEC-001, SEC-021):** the DPoP key is created in StrongBox, the
  TEE or the Secure Enclave, falling back to a flagged software key only where no secure
  hardware exists; every device request carries `Authorization: DPoP` and a proof, retried
  once with the server's nonce on `use_dpop_nonce`.
- **Attested registration (SEC-002–SEC-005, SEC-008):** registration sends Android Key
  Attestation and a Play Integrity token, or an App Attest attestation, bound to the
  server's challenge and the key's thumbprint; debug and profile builds on emulators and
  simulators use the development provider. `PluxConfig.playIntegrityCloudProjectNumber`
  is new. The device-secret registration is removed (B17).
- **Tokens (SEC-020, SEC-025):** access tokens are refreshed by proof, with an App Attest
  assertion on iOS; `PLX-6007` re-attests and `PLX-6006` registers again.
- **Remote security configuration (SEC-182):** the manifest request carries the applied
  configuration version; a merge patch is applied only when the result matches the hash in
  the signed manifest, kept encrypted, and exposed as `PluxRuntime.settings`.
- **Update metadata (SEC-050, SEC-051, SEC-056):** timestamp → snapshot → targets →
  manifest verification on every sync, root rotation, an embedded `root.json`, and the last
  good release kept when metadata is expired or invalid.
- **Certificate pinning (SEC-041, SEC-042):** `PluxConfig.pins` (at least two SPKI hashes;
  required for https endpoints in release builds), updated only by the verified root;
  Cronet and URLSession pin natively and keep HTTP/2; customer domains can be pinned from
  the app document; a mismatch fails with `PLX-6020` and records `pin_failure`.
- **Testing:** `SoftwareDeviceKeys`, `DevelopmentAttestation` and `MemorySecretStore` for
  host-side tests; release code never selects them.

Phase 7 adds Plux Functions to the same unreleased version:

- **`invokeFunction` (FN-008, FN-020, FN-022):** a step calls a function by the placement the
  compiler resolved: a device function runs on the engine `PluxConfig.functionEngine`
  registers (`plux_functions`), off the UI isolate; a server function goes through
  `FunctionService.Invoke` with the version its release pinned, an idempotency key stable
  across retries, per-request App Attest or Play Integrity evidence where the function
  declares `attestation`, and an SCA confirmation where it declares `sca`. Business errors
  reach the error branch with their code, key and parameters.
- **Device functions (FN-050–FN-055):** the bundle's `wasm` section is verified before load;
  a bundle that carries one requires `section.wasm.v1`, supported when an engine is
  registered; device limits come from the registry, cancellation stops a run, and
  `deviceFunctions` turns placement off (`PLX-7014`).
- **User claims (SEC-026, HST-010):** the auth delegate's token is exchanged for the
  audience `function:<name>` and sent as `Plux-User-Token`, refreshed once on `PLX-6016`.
- **Fixes:** the built-in database adapter closes after an operation made in a test's
  fake-async zone. An unexpected failure in a sync, such as a platform call that fails
  with `MissingPluginException` on a desktop or a keystore `PlatformException`, is now a
  failed sync (`PLX-3050`, naming only the error's type) instead of ending the
  sync isolate. Before, the sync never finished and no later sync ran, a first start with
  no baseline never returned, and `Plux.dispose()` waited out its 1 s settle and 5 s
  close timeouts (SYN-013).

## 0.3.0

The runtime of Plux Phase 5: actions, state, data, local database and animation. Not
released yet.

- The action engine is complete (P5 R1, plan §5.1): every concurrency policy (`parallel`,
  `drop`, `restart`, `queue`, `debounce`, `throttle`) with per-trigger defaults; detached
  runs that outlive their page; retries with exponential backoff, jitter and a
  retryable-error filter; optimistic updates rolled back with a failed step or run; `forEach`
  bounded by `action.forEachItems`; `parallel`, whose first error cancels the other lanes;
  `callFlow` with flows of other plugins; `switch`, `delay`, `trackEvent`, `sync` and
  `emitEvent`.
- Triggers besides widget events: timers, state watchers, app lifecycle, push opening, host
  events and data-source events, through a `TriggerHub` that later milestones feed; errors no
  `onError` handled go to the page's, the plugin's and the app's error handlers, and
  otherwise show a built-in message.
- Every run is traced into a bounded ring buffer (`action.traceRuns`, `action.traceSteps`)
  with its steps, status and errors; values are recorded only in debug builds and never when
  sensitive; each run is a timeline task in DevTools.
- Bundles may require `actions.triggers.v1`, `actions.concurrency.v1`, `actions.retry.v1`,
  `actions.flows.v1` and `actions.control.v1`, which this runtime is the first to support.
- Data layer I (ADR-0048): REST and GraphQL sources and operations on the
  runtime's HTTP client, on a data isolate; base URLs per environment; the
  auth delegate's token, refreshed once on `401`; every request checked
  against the plugin's network domains first (`PLX-5100`); size and time
  limits from the registry; mapping by selectors and PXL transforms; the
  `networkOnly`, `cacheFirst`, `networkFirst` and `staleWhileRevalidate`
  cache policies with optional AES-GCM encryption; cursor, page and offset
  pagination bound to lists through `data.<name>.status` and `hasMore`;
  `apiCall` and `refreshData` (with `more`); mock states in tests and
  development builds; `api_call` telemetry without payloads. Requires the
  feature `data.v1`.
- PXL `matches` (`pxl.regex.v1`): a bounded, linear-time RE2 subset (schema/pxl/regex.md)
  on the runtime's own Pike VM, identical to the compiler's; patterns are literals checked
  at publish time (`PLX-2020`–`PLX-2022`) and bounded by `pxl.regexPatternLength`,
  `pxl.regexProgramSize` and `pxl.regexRepeat`.
- PXL `isPhone` (`pxl.phone.v1`): phone validation by region from libphonenumber v9.0.40
  metadata (schema/pxl/phone.md); `format.phone` moves to the `format` group (P8).
- Form validators (`STA-020`, internal until forms land): required, length, range, regex,
  e-mail, phone by region, IBAN, date range and decimal precision.
- State engine (P5 R2): scopes `app`, `plugin`, `page`, `component` and `run` as Riverpod
  providers with `select`-level rebuilds; `setState`, `patchState` and `resetState` with
  typed writes (`PLX-5301`, `PLX-5302`); computed entries evaluated only when what they
  read changes; `session`, `persisted` and `secure` entries in a built-in store encrypted
  with AES-256-GCM under per-installation keys kept by the platform's secure storage, off
  the UI isolate, versioned by type fingerprint and migrated (`PLX-5303`–`PLX-5306`); plugin
  writes to exposed app state reach `Plux.state<T>`; `Plux.sendEvent` (`PLX-5307`) and
  `Plux.wipeData`; features `state.write.v1`, `state.computed.v1`, `state.persistence.v1`.
- Integration of R1, R2 and R4: state watchers listen to the state engine's change stream;
  `Plux.sendEvent` reaches the host-event triggers; data-source loads and failures fire
  `onLoaded` and `onFailed`; the app's and the plugins' triggers and error handlers run with
  their release, and an unhandled error goes from the page to the plugin to the app;
  `emitEvent` reaches the component instance's handler or `PluxView.onEvent`; a component's
  runs are cancelled with it; `apiCall`'s and `patchState`'s optimistic changes roll back on
  failure; the encrypted data cache gets a per-installation key; the `logout` action and
  `Plux.wipeData` clear cached responses.
- `persisted` state is kept in a plain, atomically written file (plan D6, maintainer
  decision): encryption made saves and loads about ten times slower; `secure` state stays
  encrypted.
- Forms (P5 R3, `STA-020`, ADR-0047): pages and components declare forms of typed fields
  whose state (`values`, `errors`, `dirty`, `touched`, `status`, `valid`, `validating`)
  lives in their scope; eleven validator kinds, among them regex (`pxl.regex.v1`), phone by
  region (`pxl.phone.v1`), IBAN, custom PXL rules and debounced asynchronous checks that
  discard stale results; `validateForm`, `submitForm` and `resetForm`. Requires `forms.v1`.
- `FormScope` scopes a declared form to its subtree (`PLX-1240` for an unknown form);
  `submitForm` follows its `invalid` branch when the step wires one.
- Data layer II (P5 R5, ADR-0048): WebSocket, Server-Sent Events and GraphQL subscription
  streams bound to state, with reconnection, capped backoff and resubscription; an encrypted
  offline outbox for `offlineCapable` mutations, replayed in order with idempotency keys on
  resume or reconnection, with its success, failure and conflict events; uploads and
  downloads with progress, cancellation and size limits. Every limit is a registry entry.
- `PluxConfig.webSocketClient` creates the `dart:io` client WebSockets connect with, for a
  host that trusts its own certificate authority; `httpClient` does not reach WebSockets.
- An `http` failure keeps its status for the step's error (`steps.<id>.error.status`).
- Local database (P5 R6, ADR-0049): the `PluxDatabaseAdapter` interface; the built-in store
  behind persisted state, the key-value store (`kvGet`, `kvSet`, `kvRemove`), the response
  cache and the outbox; collections with `dbQuery`, `dbInsert`, `dbUpdate`, `dbUpsert` and
  `dbDelete`, watched queries as data sources whose list items are reused by key, and
  `PluxConfig.databaseAdapter` for `plux_db_drift` or the host's own adapter.
- Animation (P5 R7, ADR-0050): implicit animation of bound props, enter and exit
  transitions, Hero between Plux and native pages, timelines with keyframes, staggering and
  `startAnimation`/`controlAnimation`, the platform's reduce-motion setting, custom route
  transitions from timelines (`NAV-010`), and native slots for `plux_lottie` and
  `plux_rive`.
- Device and feedback actions (P5 R8, ADR-0051): `showSnackbar`, `showToast`, `haptic`,
  `copyToClipboard`, `openUrl`, `share`, `requestPermission`, and through
  `PluxConfig.devicePackages` the pickers, camera, scanner and location of `plux_media`,
  `plux_scanner` and `plux_location`; every operation a plugin did not declare in its
  capabilities, or the app did not approve, is blocked and reported (`SEC-080`).
- `Plux.sendEvent` checks a payload against the host event the app declares (`PLX-5307`).
- Start-up opens only the bundles that may declare triggers, and a bundle carries only the
  limits it overrides.

## 0.2.0

The runtime of Plux Phase 4: actions and routing. Not released yet; this entry grows with
each milestone of the phase.

- Actions run (ADR-0039): widget events start runs of their action graphs on a bounded,
  cancellable engine that routes failures to `onError` and never lets an error reach host
  code. It runs `navigate`, `pop`, `openDialog`, `openBottomSheet`, `switchTab`,
  `callNative`, `condition`, `emitHostEvent` and `stop`; every other action fails its step
  with `PLX-4010`.
- Navigation by route name (ADR-0040): `Plux.open<T>` returns the page's typed result and
  presents dialog and sheet pages as such; `Plux.pageFor` builds a `PluxPage` for Navigator
  2.0 pages lists; `PluxShell` shows a tabbed shell with one stack per tab; page transitions,
  with Android's predictive back; parameters checked on entry (`PLX-4101`); unknown routes
  show the not-found page (`PLX-4100`). `PluxConfig.navigationDelegate` is the seam every
  navigation goes through, and `PluxConfig.notFoundBuilder` the host's not-found page.
- `Plux.events`: the typed events plugins emit (`PluxHostEvent`).
- Route guards (ADR-0040): before a page is entered, its plugin's kill switch, the
  assurance level it requires and its guard graphs decide whether it opens, redirects or
  shows its fallback (`PLX-4102`). Pages that require an assurance level above `AL0` fail
  closed until attestation arrives. Bundles with guarded pages require
  `navigation.guards.v1`, which this runtime supports.
- `Plux.handleDeepLink` and `Plux.handlePushPayload` open the pages links and
  notifications name, through the app document's deep links and push key and the route's
  guards, on the navigator of the new `PluxConfig.navigatorKey`; a link nothing maps
  reports `PLX-4103`.
- `Plux.setUserContext` attributes are typed by the app document's `userContext`;
  undeclared or ill-typed ones are left out and reported (`PLX-4204`). The user's ID is no
  longer readable as `user.id`, which the compiler never accepted.
- Native routes, slots and custom actions (ADR-0041): `PluxConfig.nativeRoutes`,
  `nativeSlots` and `nativeActions` register what plugins use, with
  `PluxNativeRoute<P, R>`, `PluxNativeSlot` and `PluxNativeAction<I, O>`; every value
  crossing into host code is checked against the app bundle's native catalogue both ways,
  and a failing host handler reports `PLX-4205`. `PluxConfig.router` takes a router
  adapter (`PluxRouterAdapter`), such as `plux_go_router`'s or `plux_auto_route`'s.
- For router adapters: `Plux.resolveLocation` resolves the route a URL names through its
  guards, `PluxShell.routed` shows a shell's tab bar around a router's tab stacks, and
  `PluxShellTab` shows a tab's first page.
- Registry value types reaching expressions, such as a graph's `GuardResult`, are keyed by
  their field names; they were keyed by mismatched strings.
- Breaking: `PluxAuthDelegate` gains `isAuthenticated`, which PXL reads as
  `user.authenticated`.
- `PluxView` of an unknown route reports `PLX-4100` (was `PLX-8031`).
- Mixed screens (ADR-0023): `PluxView` shows a page or an exported component by name, with
  `onEvent` (`PluxViewEvent`; an inline page's `pop` arrives as the `pop` event) and
  `sizing` (`PluxViewSizing.intrinsic`, `expand`, `fixed`). Breaking: its `route` and
  `params` are now `name` and `inputs`.
- Exposed app state (ADR-0023): `Plux.state<T>(name)` reads, writes and watches an
  exposed entry of the app document, type-checked (`PLX-4203`); plugin bindings read app
  state as `app.<name>` and rebuild when the host writes it. `Plux.eventsNamed` filters
  host events by name, and `Plux.flag<T>` reads a feature flag of the active release.

## 0.1.0

The first release: the runtime of Plux Phase 3, rendering.

- `Plux.initialize`, `Plux.sync`, `Plux.open`, `PluxView`, `PluxScope`, `PluxSyncTile`
  and the host setters for locale, theme mode, brand, consent, user and auth.
- Sync of every plugin at app start: deltas, resumable parallel downloads, atomic
  activation under startup and activation policies, last known good, disk quota,
  embedded baselines. An unchanged release costs one manifest request of a few hundred
  bytes: the device sends a digest of its installed bundles.
- Verification before loading: signed manifests, bundle hashes, anti-rollback, a
  generated FlatBuffers verifier and first-use section checks.
- Rendering of the Phase 3 widget set from generated builders, with bindings, overrides,
  semantics, placeholders and error boundaries with themed fallbacks, set per app or per
  plugin; theming, assets, icons and SVG.
- Telemetry by consent, batched and buffered offline.
