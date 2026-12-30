# Findings of the end-to-end audit

Every entry was reproduced and its cause read in the code before it was written down. IDs: `E-A…` canvas and apps, `E-B…` platform; the part in the middle names the agent that found it, and commits refer to these IDs. The text of an entry is as it was written when the finding was made; the Status line is the current one. Security findings that are not fixed yet were given to the maintainer directly.

**201 findings:** 177 fixed, 20 need a decision, 3 open.

| ID | Severity | Finding | Status |
|---|---|---|---|
| E-A-d1-03 | critical | No state entry can be added: "value matches none of the allowed forms (stateEntry)" | fixed 4b8a0e89, f304046c |
| E-A-d1-04 | critical | Numbers, switches, choices and lists cannot be bound to an expression in the inspector | fixed be46e50c |
| E-A-w1-04 | critical | No timeline can be added in Studio: "A change was not saved and has been undone: minItems: got 0, want 1" | fixed 269c8ab3 |
| E-A-L14 | high | The canvas freezes once enough texts were measured, when one weight is written as a word | fixed 8a9dccf1 |
| E-A-L17 | high | A kill switch from the manifest acts only at the app's next start | fixed 96dcbadf |
| E-A-L2 | high | A widget dropped on a page's "App bar" button, or on the floating toolbar, is lost without a word | fixed f6441733 |
| E-A-L21 | high | A page's closing steps (onDispose) always fail | fixed 0375eb4b, 414463bd |
| E-A-L22 | high | A GraphQL source imported from a schema never finds its data on a device | fixed b4e087d2 |
| E-A-L23 | high | A text field bound to state loses its caret, or its text, while it is typed in | fixed a05d0f26 |
| E-A-L6 | high | One property change renders the whole plugin editor eight times | fixed 34c71aa2, 63e1c701 |
| E-A-L7 | high | A list tile's look on the canvas ignores most of its properties | open, mostly fixed: a test lists every property the canvas does not draw yet |
| E-A-L9 | high | A padding on a CupertinoSlidingSegmentedControl stops the whole screen from being laid out | fixed e5f0f39b |
| E-A-d1-02 | high | The data source designer has no fields for a source's configuration | fixed 155ca595, 23fea341 |
| E-A-d1-06 | high | A Match's branches cannot be filled in Studio | fixed ad1747fb |
| E-A-d1-07 | high | "Bind to a field" on a TextField makes a page the compiler refuses | fixed 464e50b6 |
| E-A-d1-08 | high | The last action of an event cannot be removed | fixed 0870c5a7 |
| E-A-d1-09 | high | An empty action input cannot be switched to PXL | fixed a821edc4 |
| E-A-d1-11 | high | A type for a data source's answer can only be declared by importing a source | fixed 5c9e9cd2 |
| E-A-d2-08 | high | The action graph cannot wire the success of submitForm, pickImage, pickFile, capturePhoto and scanCode | fixed 8f0a7737 |
| E-A-f10-01 | high | "Extract component" leaves an instance of a component the app does not hold | needs maintainer |
| E-A-f3-01 | high | Undoing the creation of a document brings it back (fixed) | fixed 67ac11d7 |
| E-A-n1-01 | high | The action graph canvas is zero wide, so no step can be seen or edited | fixed e3441d93 |
| E-A-n1-04 | high | Studio cannot author tabbed shells, deep links or the not-found page | fixed afe1500e |
| E-A-n1-07 | high | Studio cannot create a named flow, so guards and callFlow cannot be authored | fixed 67ac11d7 |
| E-A-p2-04 | high | A value type is written without its required fields | fixed 45845567 |
| E-A-p2-05 | high | Clearing a gradient colour writes null | fixed c4362aff |
| E-A-p2-07 | high | Maps are edited as text | fixed 8470587f |
| E-A-p2-11 | high | "Fixed" size removes the Width and Height controls | fixed f252b4bc |
| E-A-w1-02 | high | A GridView/SliverGrid dropped from the palette cannot be drawn, and nothing says so before publish | fixed 1ff532ac, d0fc7e82 |
| E-A-w1-03 | high | The canvas does not draw a ProductCard's image | fixed 83c3ffa2 |
| E-A-w1-06 | high | A palette click on an IconButton fills selectedIcon, not the required icon | fixed 8c7e9690 |
| E-A-w1-09 | high | An object type for state can only be made by importing a data source | fixed 8f2d138a |
| E-A-w2-02 | high | An action input just switched to PXL loses the focus after its first character | fixed 5b97f186 |
| E-A-w2-03 | high | A link added after other steps is never reached, so the page cannot be published | fixed 97cd6a0d |
| E-A-x1-02 | high | Studio cannot declare a component's events, so emitEvent cannot be authored | fixed 857787b8 |
| E-A-x1-03 | high | A step after forEach or parallel cannot be connected: the graph offers no "next" port | fixed 20337a59, 9ade0e67 |
| E-A-x2-02 | high | Studio cannot list `dynamicAssets`, so no uploaded video, audio, Lottie or Rive file can be played | fixed 5f6fba4d |
| E-A-x4-01 | high | The "App pages" menu on a canvas crashes the whole page | fixed bdadcd9b |
| E-A1-01 | high | Dev app: a screen reader cannot activate the number match or an app row | fixed ba69cb4f |
| E-A1-03 | high | A money property cannot be set in the inspector | fixed f766baa7 |
| E-A2-01 | high | Page lifecycle handlers cannot be edited in Studio | fixed 5a610b1d |
| E-A2-03 | high | Data source / DB schema designer silently drops an unapplied draft on close | fixed a2e33924 |
| E-A2-04 | high | A plugin's capabilities cannot be declared in Studio | fixed 3358652a (same fault as E-B3-08) |
| E-A3-02 | high | A new dialog or bottom-sheet screen of a blank app is born with an error | fixed 6c5204b5 |
| E-B1-01 | high | An account without a security key meets a dead end wherever a step-up is asked | fixed de3931f3 |
| E-B2-03 | high | The colour and text-style pickers write theme roles that the compiler refuses (publish blocked) | fixed 94e8f23b |
| E-B2-04 | high | A widget that has an action cannot be duplicated | fixed e97a2511 |
| E-B2-05 | high | Promote, Roll back and the kill switch act on the channel `production` whatever channel the page shows | fixed e1cd2284 |
| E-B2-12 | high | A production promotion that can never be signed is approved, recorded and shown as "Live" | fixed 06815711, 3b009d77 |
| E-B3-01 | high | Studio cannot create, save, build or deploy a function; its Rust editor shows code that is not the function's | needs maintainer |
| E-B3-03 | high | A function made with `plux fn new` does not build | fixed 48f09c7b |
| E-B3-08 | high | A plugin's capabilities (functions, device APIs, network domains) can be set only in the JSON tab | fixed 3358652a |
| E-B4-02 | high | The rollout plan of the publish flow is stored and ignored: the release goes to every device at once | fixed cf04c0b9 |
| E-B4-03 | high | A rollback during a rollout does not reach the devices inside the rollout | fixed 16ce8850 |
| E-A-L10 | medium | The overview map and the open console cover the timeline strip | fixed 0b51705c |
| E-A-L12 | medium | A step added with an empty required key is called valid and fails on the device | fixed e7bf0f57 |
| E-A-L13 | medium | A release test failed on the branch since 16 December | fixed 1b19ed75 |
| E-A-L15 | medium | Binding a secure text field to a form field drops the field's protection | fixed 27734429 |
| E-A-L16 | medium | Studio's dependencies carry 11 published advisories, one critical | fixed 0adfbe5a |
| E-A-L19 | medium | setLocale with a locale the app does not have compiles and then does nothing on the device | needs maintainer |
| E-A-L20 | medium | A picture, media or map address outside the declared domains compiles and then does nothing on the device | needs maintainer |
| E-A-L25 | medium | Studio cannot put a line break in a text, so Markdown has no headings, lists or paragraphs | fixed abdc5d55, aee24489 |
| E-A-L4 | medium | Two reference bundle goldens were stale since 14 December, so TestReferenceAppsCompileTheirP9Scenarios_DX_004 failed on the branch | fixed e6ff966e |
| E-A-L5 | medium | An untouched canvas asks the browser for frames for ever | fixed 55b1e295 |
| E-A-L8 | medium | A hex colour typed or pasted in a colour picker is lost without a word | fixed 09a890f8 |
| E-A-O1-02 | medium | A change of only a box's corners, opacity, shadow, gradient, arc or clip does not redraw it | fixed a7bfb40c |
| E-A-O1-03 | medium | The lower lines of a text are outside its bounds | fixed d3d8fba1 |
| E-A-a2-F14-03 | medium | A rotated widget is not drawn rotated on the canvas | fixed 4bd63dbb |
| E-A-c3-01 | medium | The canvas drops a SliverAppBar's `bottom` | fixed 9e2761d9 |
| E-A-d1-12 | medium | "Let this plugin reach localhost" writes a domain the schema refuses | fixed 325350d3 |
| E-A-d1-13 | medium | An imported or wrong base URL cannot be corrected from the data source form | fixed 7d948c41 |
| E-A-d2-02 | medium | A form field cannot be marked sensitive in Studio | fixed 49b9b82c |
| E-A-d2-03 | medium | Only seven widgets can be bound to a form field, none of the form-specific ones | fixed daba33fd |
| E-A-d2-06 | medium | Changing a form field's type leaves an initial value the new type refuses | fixed 043dcbb0 |
| E-A-d2-07 | medium | A range or an amount cannot be bound to state in Properties | fixed 2047a632 |
| E-A-f1-01 | medium | A data source of kind `function` compiles but never loads | needs maintainer |
| E-A-f1-02 | medium | The live validator missed the compiler's findings in a data source | fixed 23fea341 |
| E-A-f1-06 | medium | A click on Apply is lost when the previous save lands | fixed 9b7437d9 |
| E-A-f5-01 | medium | Three more inputs whose event is sensitive bind to a field that is not marked | fixed d4247a31 |
| E-A-f7-01 | medium | Assets shows a file named by `asset:<key>` as Unused | fixed ae2a3e4d |
| E-A-f7-02 | medium | The JSON editor drops unapplied text when another document is chosen | fixed b21b53bd |
| E-A-n1-02 | medium | Branch lists of an action graph step have no visible label | fixed 2d6eefca |
| E-A-n1-03 | medium | The labels of a destination list in the inspector are 25 px wide | fixed e2c22161 |
| E-A-n1-05 | medium | "PXL expression" on an empty graph input writes an invalid empty expression | fixed a821edc4 |
| E-A-n1-06 | medium | A link that passes no params at all to a page with a required parameter compiles | fixed ff846bbf |
| E-A-n1-08 | medium | The canvas draws a BottomNavigationBar as an empty box | fixed e71b90e6 |
| E-A-p2-01 | medium | A dimension token is offered on counts and durations | fixed 36e02378, f0fe3450 |
| E-A-p2-02 | medium | Unbinding a token leaves a value outside the property's range | fixed 36e02378 |
| E-A-p2-06 | medium | Add item writes an empty string for an enum or a list of lists | fixed 58f46f86 |
| E-A-p2-09 | medium | A new destination has an icon that does not exist | fixed b28cecc1 |
| E-A-p2-10 | medium | Expression mode is offered on literal-only properties | fixed 3d991cb7 |
| E-A-w1-05 | medium | An action on a freshly dropped DragTarget fails to compile with 'type "T" is not declared' | fixed 28061601 |
| E-A-w1-07 | medium | A new timeline on a widget with a colour turns it opaque cyan | fixed b998c023 |
| E-A-w2-01 | medium | A palette click ignores the slot whose row was chosen in Layers | fixed 395eaf6f |
| E-A-w2-04 | medium | A new icon button starts with the word "Text", and the icon clicked into it lands in `selectedIcon` | fixed 32e9cc49 |
| E-A-w2-09 | medium | A Cupertino navigation bar is drawn under the status bar on the canvas | fixed 44e581b7 |
| E-A-w2-10 | medium | Moving a text to a translation key leaves errors in Problems until the page is loaded again | fixed 0a87a4d1 |
| E-A-w2-12 | medium | No "Move to a translation key" for texts inside list items, nor for the semantics label | fixed db469246 |
| E-A-w2-13 | medium | A money property cannot be bound: Studio offers an expression that the compiler refuses | fixed d33ff5a0 |
| E-A-x1-01 | medium | Quick action "Set state" writes the typed value as a literal string only | fixed ddb9ad82 |
| E-A-x2-01 | medium | A SettingsList's rows are not drawn in the canvas | fixed 8384d5c2, db859c5d |
| E-A-x3-01 | medium | invokeFunction taken from the built-in list cannot be completed, and deployed functions are not offered | fixed b0db2143 |
| E-A-x3-02 | medium | A blank app has no way in Studio to declare native routes, slots, actions or host events | needs maintainer (host events fixed in c4edccfe) |
| E-A-x5-01 | medium | The action graph says "The validator is not available." once an emitEvent step is added on a page | fixed 0e47e940 |
| E-A1-02 | medium | Actions tab names a link target by a button's label | fixed 24c30cf7 |
| E-A2-02 | medium | The action graph editor cannot set retry, timeout, concurrency or detached | needs maintainer |
| E-A3-03 | medium | Link targets and ghost screens are named by the first text on the page | fixed 15d339db |
| E-B-x6-01 | medium | Audit log: date and actor filters, and Export CSV, work only on the 100 loaded rows | fixed 40ffa36c |
| E-B-x6-02 | medium | Audit entries for secrets and variables do not say which one changed | fixed d3f96eb1 |
| E-B-x6-03 | medium | Installation > Job queues calls failing jobs "waiting" and hides discarded jobs | fixed 29bb82be |
| E-B1-02 | medium | Refusals the caller can act on were answered as an internal error | fixed 9cf75d41 |
| E-B1-03 | medium | An invitation is a bare code | fixed c84893da |
| E-B1-04 | medium | Search is refused to Admin and Developer | needs maintainer |
| E-B1-05 | medium | The Admin role does less than its description says | needs maintainer |
| E-B2-06 | medium | A release's content table shows UUIDs and an empty hash column | fixed e1cd2284 |
| E-B2-08 | medium | A roll back gives no result, and reads as a failure when an approval policy holds it | fixed e1cd2284 |
| E-B2-09 | medium | The kill switch page hides switches, checks another permission than the server, and hides refusals | fixed e1cd2284 |
| E-B2-13 | medium | The end of the publish flow is a dead end | fixed d3a9e8e1 |
| E-B2-14 | medium | Approvals > "Requested by me" is always empty | fixed c984da33 |
| E-B2-15 | medium | Approval requests do not say which app they are for, and explain a refusal only after the security key | fixed 1c18821a |
| E-B2-17 | medium | Telemetry limits of the registry are written again in the runtime | needs maintainer |
| E-B3-02 | medium | Devices, Security profile, Signing keys and Functions show one environment without naming it, and cannot change it | fixed a2b55b09 |
| E-B3-05 | medium | The Data area's plugin choice shows UUIDs | fixed 1c0f3caa |
| E-B3-07 | medium | The Gateway's upstream form is closed before the server answers: a refused change loses everything typed | fixed c6fde708 |
| E-B3-09 | medium | Gateway operations (methods, path, assurance, transaction rule, plugins) are typed as a JSON list | fixed 0553e019, 92177742 |
| E-B3-11 | medium | The gateway's streaming route reports a timeout as "was cancelled" | fixed 84eee7eb |
| E-B3-14 | medium | What a function logged before it ended in a system error is lost | fixed 23d53248 |
| E-B4-01 | medium | The hourly maintenance sweep fails for ever, says it signed what it did not, and piles up | fixed 06815711 |
| E-B4-04 | medium | A double click on "Advance to next stage" advances twice or reports a false failure | fixed 354d9891 |
| E-B4-05 | medium | The experiment wizard hides why it is refused, and a double click reports a false failure | fixed ec4f46ca |
| E-B4-09 | medium | Flags and experiments look live in an environment whose control document is never signed (not fixed) | needs maintainer |
| E-A-L1 | low | Counts without a plural form | fixed 9892bd3f |
| E-A-L11 | low | The runtime benchmark's baseline bundle was stale, so TestRuntimeBaseline failed on the branch | fixed 63c5899a |
| E-A-L24 | low | A device cannot reach the development server by its IP address | needs maintainer |
| E-A-L26 | low | The terms viewer's scrollbar throws or never shows in a page that scrolls | fixed df95210b |
| E-A-L3 | low | "Wrap in" offers no scroll view, although Studio marks content that runs past the screen | fixed c6ed451f |
| E-A-O1-01 | low | The transitions a page timeline drives are drawn without the timeline's value | needs maintainer |
| E-A-O1-04 | low | A bar chart of several series has no key on the canvas | fixed d7178f8e |
| E-A-O1-05 | low | A sparkline is scaled from zero on the canvas, and its last value has no dot | fixed 2c6f0e5a |
| E-A-O3-01 | low | A text in a box too low for it runs on past the box on the canvas; the device cuts it | open |
| E-A-O3-02 | low | A click up to 32 beside a plugin box on the app canvas hits the box | open |
| E-A-a2-F14-01 | low | A line or bar chart's value axis is not drawn on the canvas | fixed 8e78ec12 |
| E-A-a2-F14-02 | low | A CountdownTimer shows zero on the canvas | needs maintainer |
| E-A-c2-01 | low | Cupertino button defaults on the canvas differ from Flutter 3.47.5, and tests pin them | fixed ff4ef6e0 |
| E-A-c2-02 | low | a Cupertino label inside a Material screen inherits Material's letterSpacing and line height | fixed 3192f52a |
| E-A-c3-02 | low | An AppBar's `flexibleSpace` is not laid out on the canvas | fixed 44a4f38a |
| E-A-c3-03 | low | Scaffold persistent footer has no top divider on the canvas | fixed 3d84369c |
| E-A-c3-04 | low | Fixed here: SliverAppBar had no surface, ignored toolbarHeight in its header; NavigationDrawer destinations drew no icons or labels. | fixed (same commits as the canvas gaps of E-A-L7) |
| E-A-d1-01 | low | A new data source gets a name the compiler refuses (source-1) | fixed ef4588ab |
| E-A-d1-05 | low | Paste does nothing, silently, when the browser refuses to read the clipboard | fixed db3de647 |
| E-A-d1-10 | low | kvGet of a key no kvSet writes yet reports a missing field "output" | fixed 8277e37d |
| E-A-d1-14 | low | Unapplied data source edits are lost on reload without warning | fixed b71db57d |
| E-A-d2-01 | low | Importing a GraphQL schema without operations blames the query's variables | fixed 2fe58131 |
| E-A-d2-04 | low | Problem codes and data source kinds are cut to two letters | fixed 68d10d8a |
| E-A-d2-05 | low | "Add item" on a table's rows adds a text instead of a row | fixed 5c2a4d71 |
| E-A-d2-09 | low | The canvas draws chart keys and timelines differently from the app | fixed c692d408 |
| E-A-f1-03 | low | A page's own data sources have no form | needs maintainer |
| E-A-f1-04 | low | The Problems test of a finding's link depends on the machine's load (test only) | fixed c4470768 |
| E-A-f1-05 | low | A page file not named after its key loses its error in Studio | fixed f3541615 |
| E-A-f3-02 | low | A tab on a page with required parameters compiles without a finding | fixed ad25cd57 |
| E-A-f4-01 | low | The empty value of a date, colour, asset, route or money field does not compile | fixed b2b4e5d6 |
| E-A-f4-02 | low | A flow can be deleted before Studio knows whether another plugin calls it | fixed 0ec39aa7 |
| E-A-f4-03 | low | A form field and a database column do not offer the declared types | fixed 48231309 |
| E-A-f4-04 | low | The JSON editor and the Rust editor close with unapplied text without asking | fixed 0cfc2dda |
| E-A-f4-05 | low | The wheel zoom test of the plugin canvas fails on a busy machine | fixed 39b8457b |
| E-A-p2-03 | low | A negative duration can be typed | fixed bf2604d2 |
| E-A-p2-08 | low | A closed set of words is a free text field | fixed f2cf335e |
| E-A-w1-01 | low | The image picker offers Studio's screen thumbnails as app images | fixed f43be54a |
| E-A-w1-08 | low | Changing a state entry's type keeps the old default | fixed b2b4e5d6 |
| E-A-w1-10 | low | Writing a checkbox's new value to a bool entry needs "event ?? false" | needs maintainer |
| E-A-w2-05 | low | The example in "Visible when" does not compile | fixed 0864eb11 |
| E-A-w2-06 | low | A text state's default typed as text is refused or becomes a number | fixed f3efb5da |
| E-A-w2-07 | low | "Filter properties" finds no condition or motion field | fixed e13aeb8c |
| E-A-w2-08 | low | A back or close button is reported as unnamed | fixed add99956, df00f2f7 |
| E-A-w2-11 | low | The labels of a CupertinoSlidingSegmentedControl wrap on the canvas | fixed 679f584e, fe0bcdd9 |
| E-A-w2-14 | low | The palette fills the neighbour of a full slot without a word | fixed 92ca50bc |
| E-A-x1-04 | low | The invokeFunction step has no field for its function when the app has none, and says nothing | fixed 492ab685 |
| E-A-x5-02 | low | A page cannot send an event to other pages, and nothing can listen to one (design gap, not a defect) | needs maintainer |
| E-A1-04 | low | The canvas does not draw the buttons of a RatingBar and a QuantityStepper as the device does | fixed e163575a |
| E-A3-01 | low | App canvas dialogs style Cancel as the primary action | fixed 5391848d |
| E-A3-04 | low | `plux codegen` names its component class like the plux_components package's class | needs maintainer |
| E-B-x6-04 | low | Installation > Storage says database and object store, shows only the database | fixed ba7a339a |
| E-B-x6-05 | low | Segments and Feature flags: a refused save says only "The action failed. Nothing was changed." | fixed b0c8d0f2 |
| E-B-x6-06 | low | New experiment: a bad key is reported only on the last of six steps | fixed fcc06319 |
| E-B1-06 | low | Licence and retention pages show stored values instead of words | fixed efff352c |
| E-B1-08 | low | The page that accepts an invitation says little | fixed c4470768 |
| E-B2-01 | low | `plux <command> -h` prints its usage on standard error | fixed 2d55bc29, 6b4a55e4 |
| E-B2-02 | low | `plux version -h` is a usage error | fixed 2d55bc29 |
| E-B2-07 | low | A release's changelog is raw English ("added page main home") in every language | fixed e1cd2284 |
| E-B2-10 | low | `/releases/abc` crashes; a release that does not exist says "The server did not answer as expected" | fixed e1cd2284 |
| E-B2-11 | low | "Filter properties" does not find nested fields | fixed 1f8b1d46 |
| E-B2-16 | low | The CLI reference lacks 22 commands, and two guides use http for the local server | fixed ad525cec |
| E-B2-18 | low | A function call can fail when `gateway.userTokenBytes` is raised | needs maintainer |
| E-B2-19 | low | Small points seen on the way, not fixed (low, each seen once) | fixed c4470768 |
| E-B3-04 | low | Analytics overview lists apps by UUID, and every app of the organisation on one app's page | fixed 1c0f3caa |
| E-B3-06 | low | The device page leaves out the key storage the guide promises | fixed ecf83bb1 |
| E-B3-10 | low | Small wrong or internal texts in Functions and Security | fixed c4470768 |
| E-B3-12 | low | (dropped) A response over the size limit on the streaming route | not confirmed, withdrawn |
| E-B4-06 | low | At the plugin limit Studio does not say why, and limits in time are called a count | fixed 763f4340 |
| E-B4-07 | low | Environments and secrets opens on another app than the one in use (not fixed) | fixed 8dcb2697 |
| E-B4-08 | low | A confidential release cannot be asked for in Studio (not fixed) | needs maintainer |

## E-A-d1-03 No state entry can be added: "value matches none of the allowed forms (stateEntry)"

**Status:** fixed 4b8a0e89, f304046c

Severity: Critical (state cannot be created in Studio at all). Steps: Editors > State designer > Add state entry (or Data tab > Add). Toast: "A change was not saved and has been undone". Reproduced twice.
Expected (STA-002, STU-063): an entry appears. Actual: refused and undone.
Cause: studio/apps/web/src/features/state-designer/state-model.ts:147 `addEntryRecipe` writes no `default`; schema/json/common.schema.json `stateEntry` needs oneOf default|computed. The unit test asserted the invalid shape. Test failed first: `+ Received + 2` at state-designer.test.tsx:97 (`default: ""`). Fix: this branch; running Studio needs a rebuild.

## E-A-d1-04 Numbers, switches, choices and lists cannot be bound to an expression in the inspector

**Status:** fixed be46e50c

Severity: Critical (data-driven UI cannot be built in Studio). Steps: drag If, ForEach, Checkbox or DataScope; Properties > Condition / Items / Value / Is empty: only a fixed value, no "How … is given" button. Text properties have it.
Expected (STU-062): bindings with PXL autocompletion. Actual: literal only; JSON tab is the only way.
Cause: studio/apps/web/src/features/panels/right-dock.tsx ValueEditor — only TextEditor has ModeMenu. Test failed first: `error: expect(received).not.toBeNull()` (properties.test.tsx). Fix: BoundValueEditor wraps the other kinds (this branch).

## E-A-w1-04 No timeline can be added in Studio: "A change was not saved and has been undone: minItems: got 0, want 1"

**Status:** fixed 269c8ab3

- Severity: critical (ANI-002 timelines, the Timeline and *Transition widgets and startAnimation/controlAnimation are unusable from Studio). Steps: Page tab > Timelines > Add a timeline. Reproduced twice.
- Expected (ANI-002, STU): a new timeline appears and the keyframe editor opens. Actual: refused and undone.
- Cause: `studio/apps/web/src/features/plugin-canvas/timelines.ts:216` `addTimelineRecipe` writes `tracks: []`; `schema/json/common.schema.json` timeline.tracks has `minItems: 1` (and track.keyframes 2). `removeKeyframeRecipe` also leaves `tracks: []` when the last keyframe goes. `timelines.test.ts:73,93` assert the invalid shape.
- Proposed fix: A) (recommended) Studio keeps a new timeline as a draft until its first keyframe, or writes it with a first track (selected widget, opacity 0→1); B) drop `minItems` (schema: maintainer).

## E-A-L14 The canvas freezes once enough texts were measured, when one weight is written as a word

**Status:** fixed 8a9dccf1

Severity: high. Steps: on `plux3_cld` with this audit's drawing, an extended FloatingActionButton with `extendedTextStyle.fontWeight` "w700", then about 2,000 different texts. Expected (STU-005, STU-006): the label is measured at its weight and the canvas keeps drawing. Actual: the label had the normal weight's width, and CanvasKit never returned. Cause: `buildFabNode` handed the raw style to the paragraph engine; as a font axis "w700" is not a number, and the full paragraph cache looks for such a text without end. Fix: 8a9dccf1.

## E-A-L17 A kill switch from the manifest acts only at the app's next start

**Status:** fixed 96dcbadf

- Severity: high (an emergency switch-off does not reach an app that is open, unless its environment has a signed control document). Steps: an app on Development without an uploaded root; Releases, Kill switch, switch a plugin off; the app runs and syncs. Expected (RT-022, REL-030, ADR-0021): the sync that brings the switch puts the plugin's fallback on screen; switching on brings the page back. Actual: the sync says "up to date", the page stays; only the next start obeys (seen on two device starts in each direction, 19 s and 27 s).
- Cause: `packages/plux_flutter/lib/src/core/active_release.dart`: `control` was read once, when the release was opened; `runtime.dart` `sync()` stored the new switches and applied them to nothing.
- Failing before the fix: `Expected: exactly one matching candidate, Actual: Found 0 widgets with text "fallback PLX-4020"`. Fixed: the active release takes the stored switches of its own sequence after every sync, and the views ask again.

### E-A-L18 — a page can be blank on the phone while Studio shows it fine and says nothing
- **Severity:** high
- **Where:** app `e2e-a1-habits`, screen "Wins"; Studio canvas and Problems list.
- **Steps:** drag a Stack into a Column inside a SingleChildScrollView, put only an AnimatedPositioned (or Positioned) child into it; publish; open the page on the installed app.
- **Expected (RT-016, STU-005):** what the canvas shows is what the device shows, or Studio names the difference.
- **Actual:** the canvas drew the page and listed no problem. Flutter gives such a Stack an endless height ("A Stack requires bounded constraints from its parent"), so the whole page stayed blank on the device. A sideways list in a scroll view had the same silent result.
- **Evidence:** device 11, release 1: blank page and the Flutter error in the log; release 2 with a SizedBox (height 32) around the Stack shows the page. The new warning was run over all 71 pages of the exported apps and named that page only.
- **Fix:** Problems now lists every widget without a limit on its size (PLX-4001 warning), with what to do. Tests first: `screen.test.ts` ("expected … received undefined").

### E-A-L19 — "Set locale" accepts a locale the app does not have, and says nothing until the button is pressed
- **Severity:** low
- **Where:** app `e2e-l-magazine`, screen "Contents", action `setLocale`; Studio and compiler.
- **Steps:** add a button, Actions, Set locale, type `'de'` (with quotes) as the locale; publish; press the button on the installed app.
- **Expected (I18N-005):** a choice of the app's languages, or a problem for a literal that is none of them.
- **Actual:** no problem is listed; the press does nothing on the device but report PLX-4400 "the release has no locale 'de'".
- **Evidence:** device 14, release 1. The app itself is corrected.
- **Fix:** open. Offer the app's locales as a choice for that input, and warn at compile time about a literal outside `supportedLocales`.

### E-A-L20 — a video, sound, animation or picture from a web address stays empty on the device, and neither Studio nor the compiler says why
- **Severity:** medium
- **Where:** app `e2e-b2-habits`, screen "Meditate"; compiler and Studio's Problems list.
- **Steps:** drag an AudioPlayer, a VideoPlayer and a LottieView, type an https address into each `url`; publish; open the page on the installed app.
- **Expected (SEC-080):** the runtime rightly loads only from the domains the plugin declares; a literal address on another domain is named while editing, as it is for the action "Open a link" and for a data source's base URL.
- **Actual:** Problems lists nothing; on the device all three stay at 0:00 and the log says PLX-6030 "is not on an HTTPS domain the plugin declares".
- **Evidence:** device 15, release 1 of the app.

## E-A-L2 A widget dropped on a page's "App bar" button, or on the floating toolbar, is lost without a word

**Status:** fixed f6441733

Severity: high (the first drop most people make). Steps: new screen (its page parts show as dashed buttons) > Insert > drag AppBar onto the "App bar" button > let go. Expected: the bar lands on the page (STU-067), or a notice says why not (PC-20). Actual: nothing, no notice; the same over "Navigation bar", "Action button", "Drawer" and the selection's toolbar. Twice of twice.
Evidence: events `dragover: SPAN.App bar accepted=false`, `dragend`; only the `<canvas>` element handled drags. Failing before the fix: `expect(received).toBe(expected) Expected: false Received: true`. Fix: f6441733.

## E-A-L21 A page's closing steps (onDispose) always fail

**Status:** fixed 0375eb4b, 414463bd

- Severity: high (every page with an onDispose graph; a page's WebSocket or event stream is never ended by its own step, and the failure is reported as an error)
- Steps: in Studio give a page "On open: subscribe presence" and "On close: unsubscribe presence" (e2e-a2-chat, Conversation), release, open the page on a device, go Back.
- Expected (ACT-002): the closing steps run.
- Actual: PLX-5004 `step unsubscribe1: Bad state: Using "ref" when a widget is about to or has been unmounted is unsafe`; with that repaired, a step that changes the environment failed too ("Tried to modify a provider while the widget tree was building").
- Evidence: device log of e2e-a2-chat release 1; red test in page_lifecycle_test.dart, both messages.
- Fix: 0375eb4b (the steps read the page's last values and start after the frame).

## E-A-L22 A GraphQL source imported from a schema never finds its data on a device

**Status:** fixed b4e087d2

- Severity: high (every GraphQL source and operation made with Studio's import or `plux import graphql`)
- Steps: Studio, Data sources, import a GraphQL schema with a query (e2e-a2-dashboard), release, open the app with a server that answers.
- Expected (DAT-002, DAT-004): the imported source shows its data.
- Actual: PLX-5104 `the response has nothing at data...`: the import writes the response path `data`, and the runtime has already taken `data` out of the response.
- Evidence: device log of e2e-a2-dashboard release 1 against a local GraphQL server; releases 2 and 3 with the path corrected show the figures.
- Fix: b4e087d2 (the import writes no path; the reference says where a GraphQL path starts). A project imported before must remove the leading `data` from "Take the value from" by hand.

## E-A-L23 A text field bound to state loses its caret, or its text, while it is typed in

**Status:** fixed a05d0f26

- Severity: high (every TextField, TextFormField, CupertinoTextField, PhoneInput and IbanInput whose value is bound to the state its onChanged writes, which is how Studio binds a form)
- Steps: open e2e-a2-signup on the desktop test device, step 2 of 3, type test@example.com in Email.
- Expected (WGT-002, STA-010): the field holds test@example.com.
- Actual: it holds "@example.com": each key writes the text back and drops the selection, and the next key replaces everything. On a phone the caret and the keyboard's composing text are lost instead. PhoneInput and IbanInput also empty themselves when a valid number loses a digit.
- Evidence: photo of the device; red tests in bound_text_field_test.dart and bound_input_test.dart.
- Fix: fix/e2e-lead (the field takes a value only when it differs from what is typed).

## E-A-L6 One property change renders the whole plugin editor eight times

**Status:** fixed 34c71aa2, 63e1c701

Severity: high (performance; STU-121 asks for 50 ms p95, spec §30). Steps: plugin with one screen > select a button > flip "Autofocus" in Properties. Expected: the inspector row and the canvas change. Actual: eight commits, each rendering `PluginCanvasView` and about 1,000 components under it (every toolbar button with its tooltip, every closed menu and dialog, both docks), 7,973 component renders in all; in the browser 1.2 s of blocked main thread per flip on the audit machine (load 8 to 10), so typing in the inspector lags on a normal laptop too. Evidence: ` (probe `probe.test.tsx` with `hook.ts`), CPU profile of the live page. Fix: with p1.

## E-A-L7 A list tile's look on the canvas ignores most of its properties

**Status:** open, mostly fixed: a test lists every property the canvas does not draw yet

Severity: high (to be sized by the property probe). STU-005, STU-067.
Steps: insert a SwitchListTile without an action, or a ListTile, and set `enabled` off, `textColor`, `iconColor`, `tileColor`, `contentPadding`, `horizontalTitleGap`, `controlAffinity`, `selected`.
Expected: the canvas shows what the device shows. Actual: the device greys the title of a tile that is disabled (seen in `e2e-l-tea`); the canvas draws it enabled, and `layout/src/paint` and `layout/src/scene/material-scene.ts` read none of those properties.
Evidence: a device screenshot and the code.

## E-A-L9 A padding on a CupertinoSlidingSegmentedControl stops the whole screen from being laid out

**Status:** fixed e5f0f39b

Severity: high (the canvas shows an empty frame until the padding is cleared). STU-005. Steps: insert a CupertinoSlidingSegmentedControl > set any `padding` in Properties.
Expected: the segments move in. Actual: the layout throws `EdgeInsetsDirectional.resolve needs a TextDirection`, and a screen the layout cannot lay out keeps only its frame. Found by the look test.

## E-A-d1-02 The data source designer has no fields for a source's configuration

**Status:** fixed 155ca595, 23fea341

Severity: High (blocker for server-driven data). Steps: Data sources > Add data source > Kind rest, database, sse, websocket, static or function. Only Name, Kind, Value type and Mock exist: no URL, path, method, headers, selector, collection, filter, order, static value, cache, paging or triggers. The inspector and no other panel offers them either.
Expected (STU-063, DAT-001, DAT-004, DB-006): each kind's configuration is editable in the designer. Actual: only an OpenAPI/GraphQL import can produce any configuration; a database, SSE, WebSocket or static source cannot be built without the JSON tab.
Cause: studio/apps/web/src/features/designers/data-source-overlay.tsx `SourceFields` renders four fields and never reads `config`.
Proposed fix: Kind-specific form over `config` (shapes: backend/internal/compiler/data.go:32-130), per kind, with the compiler's problems shown per field.

## E-A-d1-06 A Match's branches cannot be filled in Studio

**Status:** fixed ad1747fb

Severity: High. Steps: drag Match; select it (or its "branches" row) and click Text: it goes to "otherwise", then beside the Match; dragging a layer onto "branches" does nothing; the empty Match has no size to drop on. PLX-1111 'Match needs slot "branches"' stays.
Expected (STU-061, STU-067): branches can be filled. Cause: studio/apps/web/src/features/panels/model.ts freeSlot skips every list slot. Test failed first: `Received "slot": "otherwise"`. Fix: this branch (click); the Layers drag onto a list slot row is still to be checked.

## E-A-d1-07 "Bind to a field" on a TextField makes a page the compiler refuses

**Status:** fixed 464e50b6

Severity: High (every bound text field blocks publishing). Steps: Page tab > Add a form; TextField > Properties > Form field > pick newTask.title. Problems: PLX-1106 "expected string, the expression is string?" at decoration/errorText/$expr.
Expected (STU-063, forms): Studio's own binding compiles. Cause: studio/apps/web/src/features/panels/forms-model.ts:385 writes `errorText: page.<form>.errors.<field>` (string?), and the compiler types InputDecoration.errorText as non-null `string` (schema/widgets/types/InputDecoration.json:120) although the runtime reads it as `string?`. Proposed fix: A: compiler accepts null for an optional object field (recommended, null is what hides the error). B: Studio writes `?? ""`, which leaves Flutter's empty error state showing.

## E-A-d1-08 The last action of an event cannot be removed

**Status:** fixed 0870c5a7

Severity: High. Steps: select a button with one action; Editors > Action graph > Remove step. Toast "A change was not saved and has been undone: minItems: got 0, want 1"; the canvas of the editor shows nothing although the step is still there.
Expected (ACT-001, STU-065): the event has no action. Cause: studio/apps/web/src/features/action-graph/graph-model.ts removeStepRecipe leaves `steps: []`. Test failed first: `Expected to not contain: "\"steps\""`. Fix: this branch.

## E-A-d1-09 An empty action input cannot be switched to PXL

**Status:** fixed a821edc4

Severity: High. Steps: Action graph; add setState; press "PXL expression" under the empty value and type: after a moment the field is a fixed value again (the edit was refused and undone), and what was typed is stored as a literal text or lost.
Expected (SCH-011, STU-065): a PXL field. Cause: studio/apps/web/src/features/action-graph/step-node.tsx toggle writes {"$expr": ""} (minLength 1). Test failed first: received `"$expr": ""`. Fix: this branch.

## E-A-d1-11 A type for a data source's answer can only be declared by importing a source

**Status:** fixed 5c9e9cd2

Severity: High
Steps: Data sources > Add data source > Value type. Only base types are listed; the hint says "Declare your own types in the plugin or the app" but no form does.
Expected (SCH-010, DAT-001): an object type can be declared in Studio. Actual: only "Import a data source" adds `types`; otherwise the JSON editor.
Cause: features/designers/use-source-draft.ts:51 is the only writer of `types`. Fix: not fixed (new designer); add a type editor, or (smaller) reword the hint.

## E-A-d2-08 The action graph cannot wire the success of submitForm, pickImage, pickFile, capturePhoto and scanCode

**Status:** fixed 8f0a7737

Severity: high (the flow runs the wrong way round: a step added after "Submit a form" is linked to `invalid`). Steps: button, Editors, Action graph, add submitForm, then navigate. Expected (STU-065, ACT-060; spec 9.4 "edges are next, onSuccess, onError and named branches"): "onSuccess goes to" beside "invalid goes to". Actual: only "invalid goes to" and "onError goes to"; navigate hangs on `invalid`. "For each" and "Parallel" cannot continue after their branches either.
Cause: `studio/apps/web/src/features/action-graph/graph-model.ts` `portsOf` gave named branches *instead of* the success port. Fix: both, unless the step always takes a branch (condition, switch, validateForm, requestPermission, biometricAuth). Failing before the fix: `-   "onSuccess", / "invalid",`.

## E-A-f10-01 "Extract component" leaves an instance of a component the app does not hold

**Status:** needs maintainer

- Severity: high (read from the code, not run in Studio).
- Steps: plugin canvas, select a widget, Extract selection to component.
- Expected (STU-084): the selection becomes an instance of a component that the app compiles.
- Actual: the document goes only to the library (createComponent); no document of the app holds it, so the compiler reports `no component <id>` and the Editors pane's Components list does not show it. The new events form therefore works only for components whose document is in the plugin (imported or pushed).
- Cause: studio/apps/web/src/features/library/canvas/use-library-actions.tsx `extract`; backend/internal/compiler/resolve.go `componentRef`; only backend/internal/library reads library versions, and Adopt changes no document.
- Option A: Extract (and adopting a version) also writes components/<key>.component.json into the plugin through the edit session. Small; the copy and the library's version can drift apart.
- Option B: the server adds the adopted library versions to the project it compiles. Keeps one store (ADR-0098); backend work, and events are then edited as a new library version.
- Recommendation: A for now, with adoption rewriting the copy; needs the maintainer's decision, since ADR-0098 says nothing about it.

## E-A-f3-01 Undoing the creation of a document brings it back (fixed)

**Status:** fixed 67ac11d7

- **Severity**: major. **Fixed** in 67ac11d7 (`features/editor/editor-provider.tsx`, `edit-session.ts`).
- **Steps**: plugin canvas, make a new document (here: Page > Route > New flow…), choose Undo.
- **Expected**: the document is gone.
- **Actual**: it is deleted on the server, then the next save opens it again from the cached document list.
- **Cause**: the transport's `remove` did not take the document out of the `["plugin-documents", app, plugin]` cache.

## E-A-n1-01 The action graph canvas is zero wide, so no step can be seen or edited

**Status:** fixed e3441d93

- Severity: high (the graph editor is unusable).
- Steps: select a widget, Editors › Action graph, add any action (seen twice, NavigationBar › onDestinationSelected; rebuilt Studio 22:24).
- Expected: STU-065, the step appears on the canvas.
- Actual: blank canvas; `.react-flow` is 0 x 614 px inside a 1290 px surface.
- Cause: `studio/apps/web/src/features/action-graph/graph-canvas.tsx:174` wrapper has no width in the flex row `.graph-surface` (`components/editor-sheet.css:441`).
- Fix: `flex-1 min-w-0` on the wrapper. Failing before the fix: `Expected to contain: "flex-1" / Received: "flex h-full min-h-0 flex-col gap-2"`. Green: 20 tests in features/action-graph.

## E-A-n1-04 Studio cannot author tabbed shells, deep links or the not-found page

**Status:** fixed afe1500e

- Severity: high (NAV-005, NAV-006, NAV-008, NAV-011 cannot be used from Studio; `switchTab` cannot be used at all: compile error without a shell).
- Steps: look for app navigation settings on the app canvas or in the plugin editor; `rg -n "shells|deepLinks|notFound" studio/apps/web/src` finds nothing.
- Expected: `app.json` `navigation` (schema/json/app.schema.json) editable in Studio.
- Actual: only the generated type exists (packages/schema/src/document.gen.ts).
- Cause: no editor. Compiler side: backend/internal/compiler/navigation.go.
- Proposed fix: an "App navigation" panel on the app canvas (not-found page, deep link routes, shells with tabs).

## E-A-n1-07 Studio cannot create a named flow, so guards and callFlow cannot be authored

**Status:** fixed 67ac11d7

- Severity: high (NAV-009 guards, NAV-013; `callFlow`).
- Steps: Page › Route on any page: "No guards", no way to add one; no editor creates a plugin flow.
- Expected: NAV-009, STU action-graph authoring of guards.
- Actual: the guard select offers only existing `actionGraph` documents without a page.
- Cause: `studio/apps/web/src/features/panels/page-settings.tsx:406` lists graphs; nothing creates one.
- Proposed fix: "New flow" in the Editors pane.

## E-A-p2-04 A value type is written without its required fields

**Status:** fixed 45845567

Severity: high. Steps: PriceTag > price > type an amount; MapView > center > lat; polylines > Add item. Expected (SCH-010): a valid value. Actual: "want {amount, currency}", "LatLng needs field lng". Cause: the editor wrote only what was typed. Fix: required fields filled (0, "", EUR).

## E-A-p2-05 Clearing a gradient colour writes null

**Status:** fixed c4362aff

Severity: high. Steps: Container > decoration > gradient linear > From > Clear. Expected (THM-001): a valid gradient. Actual: "colors/0 null is not a color". Cause: the list kept a hole. Fix: the theme colour returns.

## E-A-p2-07 Maps are edited as text

**Status:** fixed 8470587f

Severity: high. Steps: RiveView > inputs > type. Expected (STU-062): name and value rows. Actual: a string; "expected an object". Fix: map editor.

## E-A-p2-11 "Fixed" size removes the Width and Height controls

**Status:** fixed f252b4bc

Severity: high. Steps: select a Text in a Column > Layout > Width: Fixed. Expected (WGT-010): the controls stay. Actual: the Text is wrapped in a SizedBox and the panel shows nothing for it. Fix: the SizedBox stands for the widget's size.

## E-A-w1-02 A GridView/SliverGrid dropped from the palette cannot be drawn, and nothing says so before publish

**Status:** fixed 1ff532ac, d0fc7e82

- Severity: major. Steps: drag GridView onto a screen. Expected (WGT-002, STU-061): a grid that draws. Actual: stand-in "crossAxisCount: expected a number or infinity"; no compile error; the device fails the same way (`packages/plux_flutter/lib/src/render/builders/builders.dart:255` `c.missing('crossAxisCount')`).
- Cause: `studio/apps/web/src/features/panels/catalogue.ts` startProps sets no column count. Test failed first: Expected 2, Received undefined. Fix: committed (palette). Still open: the compiler still accepts a grid with neither prop (e.g. after clearing the field); it needs a new diagnostic (error registry).

## E-A-w1-03 The canvas does not draw a ProductCard's image

**Status:** fixed 83c3ffa2

- Severity: major (design surface differs from the device). Steps: set ProductCard > Image to an app image. Expected (STU-005): the picture on the card's 4:3 top, as `plux_flutter` draws it. Actual: empty card.
- Cause: `studio/packages/layout/src/paint/layer2.ts:62` paints only the card box; no painter reads `props.image`. Test failed first in paint.test.ts. Fix: committed. PromoBanner's `image` should be checked the same way.

## E-A-w1-06 A palette click on an IconButton fills selectedIcon, not the required icon

**Status:** fixed 8c7e9690

- Severity: major. Steps: select an IconButton whose icon slot is empty, click Icon in Insert (done twice). Expected (STU-061): the icon goes into `icon`. Actual: it goes into `selectedIcon`; the page then fails with a missing required slot (2 errors).
- Cause: `studio/apps/web/src/features/panels/model.ts` `freeSlot` takes the descriptor's first free slot and ignores `required`. Test failed first (insert-slot.test.ts). Fix: committed.

## E-A-w1-09 An object type for state can only be made by importing a data source

**Status:** fixed 8f2d138a

Severity: major. Steps: add a state entry to use with patchState; look for a way to declare an object type. Expected: a type can be declared in Studio (patchState needs an object entry). Actual: map and money are refused (PLX-1141); the only route found was Data sources > Import of an OpenAPI document with the schema, then removing the source (the type stays). Cause: not traced. Proposed fix: (options: A type editor in the State designer; B "object" type with inline fields; recommend A).

## E-A-w2-02 An action input just switched to PXL loses the focus after its first character

**Status:** fixed 5b97f186

Severity: high (every expression typed in a new step is cut to one letter, and the page then fails to compile). Steps: Action graph, add showToast, "PXL expression" on `message`, click the field, type `plugin.name`. Expected (STU-065, PXL-007): the whole expression, with completion. Actual: the document gets `p`; the focus is on the dialog; "p is not available here PLX-2003". Reproduced 3 times (setState value twice, showToast once). Cause: `studio/apps/web/src/features/action-graph/step-node.tsx` `InputRow` showed a plain input while there was no expression and the CodeMirror editor once there was one, so the first character swapped the element. Fix: the editor from the start (its scope request already puts a stand-in expression at the input). Failing before the fix: `Unable to find a label with the text of: message: PXL expression` (selector .cm-content).

## E-A-w2-03 A link added after other steps is never reached, so the page cannot be published

**Status:** fixed 97cd6a0d

Severity: high. Steps: a ListTile with "Set state" on onTap; Actions, Target screen, "Add after", "Add link". Expected (STU-040, STU-047): the tile sets the state, then opens the screen. Actual: `PLX-1113 step "navigate" cannot be reached from the first step`. Reproduced on 3 tiles. Cause: `studio/apps/web/src/features/plugin-canvas/links.ts` `linkRecipe` pushed the step without pointing the last one at it (quick actions do), and `removeLinkRecipe` left the `next` of the step before a removed link. Fix: both use `chain` and `bridge`, now shared with quick-actions.ts. Failing before the fix: `- "next": "n1",` (Expected -1).

## E-A-x1-02 Studio cannot declare a component's events, so emitEvent cannot be authored

**Status:** fixed 857787b8

- Failing before the fix: `Unable to find role="region" and name "Components"` (4 fail); green: 4 pass (action-graph/component-events.test.tsx).

- Severity: high for that action (no way in the UI; `emitEvent` is refused outside a component).
- Steps: look for a component editor or an events declaration: "Extract component" writes props `[]`, slots `[]` and no events; no route or panel edits a library component's events or handlers (`rg -n "events" studio/apps/web/src/features/library` finds nothing).
- Expected: ACT-001 / component events authorable in Studio (STU-065).
- Actual: only JSON outside Studio can declare them.
- Cause: studio/apps/web/src/features/library/canvas/template-doc.ts:325 `buildComponentDoc`; compiler: backend/internal/compiler/flows.go:105.
- Proposed fix: a component editor (events, props, slots, handlers).

## E-A-x1-03 A step after forEach or parallel cannot be connected: the graph offers no "next" port

**Status:** fixed 20337a59, 9ade0e67

- Severity: high (nothing can follow a loop or a parallel group in Studio).
- Steps: action graph, add forEach or parallel: only "body/lane goes to" and "onError goes to" (seen on both, two sessions).
- Expected: ACT-005: the step continues on `next` when its branches end (runtime: run.dart `_forEach`/`_parallel` return StepDone, then `step.next`).
- Actual: no port, so no way to set `next`.
- Cause: studio/apps/web/src/features/action-graph/graph-model.ts `portsOf` gives a branching step only branch ports.
- Also showSnackbar, capturePhoto, pickFile, submitForm and the other steps with optional branches had no port to what follows.
- Fix: this branch. Failing before the fix: `Expected - 1 … - "next"` in graph-model.test.ts; 36 pass after. Running Studio needs a rebuild.

## E-A-x2-02 Studio cannot list `dynamicAssets`, so no uploaded video, audio, Lottie or Rive file can be played

**Status:** fixed 5f6fba4d

Severity: high. Open.
Steps: e2e-b2-habits › Meditate: upload an MP3 in Assets (it lands as `media/breathing-tone.mp3`), set AudioPlayer url to `asset:media/breathing-tone.mp3`.
Expected (AST-004, AST-005): the plugin declares the asset in `dynamicAssets` and the player plays it.
Actual: PLX-1131 "names no asset the plugin lists in dynamicAssets; list its key there", and Studio has no control that lists a key; the media `url` property takes only https or `asset:` text and no asset picker. Only the JSON tab can do it.
Cause: no writer of `dynamicAssets` in `studio/apps/web/src` (only the reader `features/plugin-canvas/dynamic-assets.ts`); check `backend/internal/compiler/dynamicassets.go:162`. `dynamicIcons` has no control either.
Proposed fix: A = an asset picker on the media widgets' `url` that writes `asset:<key>` and adds `{key}` to the plugin's `dynamicAssets` in one edit (recommended); B = a list of declared assets in the plugin's settings.

## E-A-x4-01 The "App pages" menu on a canvas crashes the whole page

**Status:** fixed bdadcd9b

Severity: high (the menu is the only way from a canvas to the app's pages). Steps: open an app (app canvas), click "App pages" (twice reproduced, e2e-b2-habits). Expected: STU-001 (the app's areas are reachable): a menu of the app's pages. Actual: "This page could not be loaded"; console: `Base UI error #31`. Cause: `studio/apps/web/src/features/shell/app-pages-menu.tsx` renders `DropdownMenuLabel` (Menu.GroupLabel) outside a `DropdownMenuGroup`. Fix: wrap label and items in `DropdownMenuGroup`; proposed:

## E-A1-01 Dev app: a screen reader cannot activate the number match or an app row

**Status:** fixed ba69cb4f

- Severity: high (sign-in impossible with TalkBack). Spec A11Y-001.
- Actual: `Semantics(excludeSemantics: true)` without `onTap` in `apps/plux_dev/lib/src/ui/number_picker.dart` and `apps_screen.dart`.
- Failing before the fix: "Bad state: The given node does not support SemanticsAction.tap ... label: \"Shop, Open in Studio\"" (test/semantics_test.dart).
- Fix: commit "fix(dev-app): let a screen reader pick a number and open an app".

## E-A1-03 A money property cannot be set in the inspector

**Status:** fixed f766baa7

- Severity: high (PriceTag, CartSummary, MoneyText, AccountCard, AmountInput, TransactionListItem, cart lines cannot be made valid by UI).
- Steps: drag a PriceTag, Properties › Price, type 12.50. Problems: `not a money: want {"amount","currency"}` PLX-1106.
- Expected (STU-121, SCH-010): an amount and a currency. Actual: one text field writing `"price":"12.50"`.
- Cause: `panels/properties-model.ts` editorKind had no "money" case (fell back to text).
- Failing before the fix: `Unable to find role="textbox" and name "price.amount"`. Fix: commit "fix(studio): edit a money property as an amount and a currency".

## E-A2-01 Page lifecycle handlers cannot be edited in Studio

**Status:** fixed 5a610b1d

Severity: high
Steps: select a screen (its title) > Page > Lifecycle > "Edit in action graph".
Expected (ACT-002, STU-065): the page's onInit/onEnter/... graphs.
Actual: the editor lists only the Scaffold's events (onDrawerChanged, onEndDrawerChanged); nothing creates a lifecycle handler except JSON.
Evidence: action-graph-overlay.tsx nodeTarget used eventsOf(node.type) only; reproduced in e2e-actions twice (UI and failing test `Expected to contain: "onInit" Received: "onDrawerChanged"`).
Fix: Commit "fix(studio): edit a page's lifecycle handlers in the action graph".

## E-A2-03 Data source / DB schema designer silently drops an unapplied draft on close

**Status:** fixed a2e33924

Severity: high (lost work). Steps: Editors > DB schema > Add collection > Escape > reopen. Expected: asked before losing it. Actual: 0 collections, no question (reproduced twice, e2e-a2-todo).
Evidence: db-schema-overlay.tsx / data-source-overlay.tsx seed local state on open; onOpenChange(false) called onClose directly.
Fix: commit "fix(studio): ask before a designer drops an unapplied draft".

## E-A2-04 A plugin's capabilities cannot be declared in Studio

**Status:** fixed 3358652a (same fault as E-B3-08)

Severity: high (needs maintainer). Steps: add copyToClipboard, share or openUrl to a button (e2e-a2-weather, -booking, -invoices); Problems: PLX-1231/1232 "the plugin does not declare ... capabilities.deviceApis/networkDomains".
Expected (SEC-080, STU): a developer declares the plugin's capabilities in Studio (row 285 says capabilities are edited in Security).
Actual: Security > Capability grants writes only the app's approved set; nothing in Studio writes plugin.json `capabilities`. Only the JSON editor can. So camera, location, clipboard, network data sources and functions cannot be used without JSON.
Evidence: compiler/device.go:209,304; no writer of plugin capabilities in studio/apps/web/src/features (security/capabilities-page.tsx writes app grants; shell-form deviceApis is the native shell).
Needs maintainer: A (recommended): a "Capabilities" section in the plugin overview (lists of device APIs, network domains, functions), showing which the app has approved; deny-by-default stays. B: document JSON as the way.

## E-A3-02 A new dialog or bottom-sheet screen of a blank app is born with an error

**Status:** fixed 6c5204b5

Severity: high (publish blocked). Steps: wizard > Blank app; plugin canvas > New screen > Kind Dialog (or Bottom sheet) > Create. Problems: `the theme has no token "typography.headlineSmall"` (PLX-1102) / `typography.titleLarge`.
Expected: a new screen is valid (STU-050). Actual: 1 error per such screen.
Evidence: plugin-canvas/screens.ts rootOf styled the title with a typography token; new-app/blank-project.ts writes a theme with color tokens only.
Fix: 6c5204b5.

## E-B1-01 An account without a security key meets a dead end wherever a step-up is asked

**Status:** fixed de3931f3

- Severity: high (every person who has not added a key yet). Fixed in de3931f3.
- Failing before the fix: `Unable to find role="dialog" and name "Add a security key first"` (`phones.test.tsx`), `Unable to find an element with the text: Add a security key to open this page` (`admin.test.tsx`). Green with it: 175 tests in 14 files after the merge. Not looked at again in the running Studio, which was not rebuilt.
- Steps: sign in with a password only; Profile › Phones › Connect a phone. Also Administration › Restrictions as Admin, and the audit log's export destinations as Auditor.
- Expected: the person learns what to do (SEC-103, STU error rules).
- Actual: "The phone could not be connected. Confirm with your security key and try again." (`400 IdentityService/BeginStepUp`).

## E-B2-03 The colour and text-style pickers write theme roles that the compiler refuses (publish blocked)

**Status:** fixed 94e8f23b

Severity: high. Steps: wizard > Blank app; select a Text > Properties > Style > "Headline small" (or Choose colour > onSurface; an AppBar > backgroundColor > primaryContainer). Expected: a role is valid whatever the theme sets, because the device takes it from the scheme seeded from `color.primary` (docs/reference/theming.md 1-2, THM-001). Actual: error per pick, `the theme has no token "typography.headlineSmall"` / `"color.onSurface"` (PLX-1102); the app cannot be published. 19 of the 20 swatches and all 15 styles do this in every blank app. Seen in e2e-b2-habits (8 errors after ordinary styling), twice.
Cause: `backend/internal/compiler/resolve.go:836` and `values.go:317` knew only the theme's own tokens, while the runtime (`renderer.dart:2155 theme.role(path) ?? tokens.read`), Studio's canvas and the contrast check ("it may come from the host") have the roles. E-A3-02 worked round it for the new-screen title only.
Fix: compiler accepts the 46 colour and 15 text roles, still checks their type; a test keeps the lists equal to the runtime's. Failing before the fix: `theme_roles_test.go:47: errors [PLX-1102], want []`. No bundle format change.

## E-B2-04 A widget that has an action cannot be duplicated

**Status:** fixed e97a2511

Severity: high. Steps: a card with a tap action (Actions > Show a message) > Duplicate (toolbar, Ctrl+Alt+J). Expected: a copy (STU-050). Actual: no copy, and a short message that the change was refused. The server refuses the patch: `PLX-1005: "01a29da0-…" is not a valid name (lowerCamelCase identifier)`.
Evidence: `plugin-canvas/select/edits.ts` cloneWithFreshIds gives every `id` a UUID, also the step ids inside an inline action graph, which are identifiers; also the `id` of a component reference and of literal data. Failing before the fix: `- "id": "tell", + "id": "tell-copy"`. Fix: e97a2511.

## E-B2-05 Promote, Roll back and the kill switch act on the channel `production` whatever channel the page shows

**Status:** fixed e1cd2284

Severity: high (wrong channel changed in production). Steps: Releases > Channel `beta` > open a release > Roll back to this release; or Kill switch. Expected: the channel shown (REL-005, REL-060). Actual: the release page's address had no channel, so both wrote to `production`; Kill switch always did, under the caption "every device of this environment". Nothing on the release page names an environment or channel.
- Failing before the fix: `(fail) rolls back on the channel of its address …`, `(fail) acts on the channel of its address`. Fix: e1cd2284 (channel picker, channel kept in the address, caption).

## E-B2-12 A production promotion that can never be signed is approved, recorded and shown as "Live"

**Status:** fixed 06815711, 3b009d77

Severity: high. Steps: stack with the `file` signing backend (compose default); promote e2e-release release 1 to Production; approve as a second person; open Releases > Production. Expected: a promotion that cannot be served is refused at once, as a publish straight to production is (`release/publish.go:371`, PLX-8030), or shown as not delivered (REL-031, SEC-056). Actual: promotion accepted, request, approval and audit record written, `channels.release_sequence = 1`, Studio says "Live". The worker's `manifest.sign` job fails five times and is discarded ("the signing backend keeps keys on disk and cannot sign for production environment production"), no manifest exists, devices get nothing; `plux keys --env production` is the only place that says so.
Side effect: `RefreshManifests` retries that channel on every hourly `maintenance.sweep`, so the whole sweep job fails and its retries pile up (3 in `retryable` at 12:47, up to 25 attempts each), hiding any other failure of the sweep.
Evidence: `river_job` 204 (discarded), 400, 463, 800; `release/manifest.go:189,331,437`; `signed_release_sequence` was in the API (`app.proto:114`) but no page read it.
Fixed in part (Studio): the release is marked "Not signed yet" until the newest signed manifest names it. Needs maintainer (signing): A: document that promotion is allowed and never served on such an installation (guide text is in the fix). B: `Promote`, `Rollback` and a rollout's start refuse with PLX-8030 up front when `env.Production && !ProductionSigning`, and the sweep skips such channels with one warning. Recommendation: B; it only adds a refusal earlier, nothing becomes signable.

## E-B3-01 Studio cannot create, save, build or deploy a function; its Rust editor shows code that is not the function's

**Status:** needs maintainer

Severity: high (dead end; misleading test results)
Steps: open an app › Functions. The page says "No function is deployed in this environment." and offers nothing. (With a function deployed:) open it › "Edit in the Rust editor".
Actual: `features/rust-editor/rust-editor-overlay.tsx`: `useRustEditor` starts with `starterTemplates[0].source`, whatever function it was opened for; "source" is a text field for the ID of an uploaded source, typed by hand; there is no save, upload, build or deploy; "Run the tests" runs the stored cases of the *uploaded* source, not of the text on screen, so an edit never changes a result.
Expected: FN-033 and STU-110 (both marked DONE), and `docs/guides/studio/functions.md`: "opens the uploaded source".
Needs maintainer: A: the documents say Studio only inspects functions, and the editor loads the function's real source read-only; B: the editor loads, saves (upload), builds and deploys. Recommendation: B for loading the source and testing the text on screen, A until then for the deploy.

## E-B3-03 A function made with `plux fn new` does not build

**Status:** fixed 48f09c7b

Severity: high (first step of the functions guide fails). Steps: `plux fn new e2e.probe`, `plux fn build e2e.probe`. Expected: FN-030. Actual: `PLX-7202 ... crate serde 1.0.230 ... not on the allowlist`: the scaffold asks for `serde = "1"` and writes no `Cargo.lock`, so Cargo takes the newest 1.x while the allowlist pins 1.0.229 by hash. Reproduced with two functions. Evidence: `backend/cmd/plux/fn_scaffold.go` (`cargoToml`), `backend/internal/builder/allowlist.json`. Fix: `48f09c7b`.

## E-B3-08 A plugin's capabilities (functions, device APIs, network domains) can be set only in the JSON tab

**Status:** fixed 3358652a

Severity: high (dead end: an app made in Studio cannot call its own function). Steps: blank app, function deployed, try to call it from a button. Expected: STU-110, STU-115 ("manage capability grants"), FN-012, SEC-080. Actual: Security > Capability grants edits only the app's approval (`app.json`); no screen edits the plugin's own `capabilities`, without which the action list offers no function (`graph-model.ts` `grantedFunctions`) and the compiler refuses the call. Evidence: no file under `studio/apps/web/src` writes a plugin's `capabilities`. Needs maintainer: A: document it as JSON-only; B: a "Capabilities" section on the plugin (functions from the deployed list, device APIs, domains). Recommendation: B.
Fix: `3358652a` (page Security > Plugin requests). Red run: none (the test covers a new file, so there was no old behaviour to run it on). Green: 4 of 4; security 16, shell settings 20, data 6.

## E-B4-02 The rollout plan of the publish flow is stored and ignored: the release goes to every device at once

**Status:** fixed cf04c0b9

Severity: high. Steps: an app with release 1 on Development; change a text; Publish; at "Rollout plan" enter 10% for 600 minutes, 50% for 600 minutes, 100%; Continue; Release. Expected: a rollout that starts at 10% while the others keep release 1 (STU-100, REL-050, REL-052; functional decisions F11 step 9 "promote and start rollout"). Actual: "Released to Development, channel production, as release 2"; Releases shows it Live with "No rollout". Reproduced twice in Studio: e2e-b4-harbour releases 2 (Development, with an end date in the past, accepted too) and 3 (Staging).
Cause: `releasereq/steps.go` plan() kept the JSON in `release_requests.rollout_plan`, and `releasereq/approve.go` Complete() called only `Releaser.Promote`. Nothing read the plan. The health gate and the schedule were dropped the same way. No test covered it: the form's tests stop at the request, the flow's tests used a fake releaser.
Fix: cf04c0b9. The release step starts the planned rollout; one stage of 100% without times is still a promotion. The plan step refuses what the rollout service would refuse (falling shares, an end in the past, unknown fields, a staged first release). Studio says "Rolls out to …, starting with 10% of its devices".
Red (with the old behaviour put back): `releasereq_rollout_integration_test.go:124: rollouts = [], <nil>; want the planned one`; `:234: want PLX-8001 with a request, got <nil>` (the staged plan was promoted on the request's approval without a rollout).
Approvals are exactly as strict as before; tested in TestStagedReleaseRequestStillNeedsApproval_GOV_020: a staged plan waits for the rollout's own approval, and the approval of one request's rollout starts no rollout of another request.
Needs maintainer: in an environment with an approval policy a staged release therefore needs two approvals (the request, then the rollout), while a release to everyone at once needs one (build log row 331). A: keep it, documented now in publishing.md. B: let the request's approval stand for its own rollout as it does for its promotion (`release.CoveredBy` in PrepareRollout, about 6 lines; I wrote it and took it out). Recommendation: B, because the safer way to release should not cost more than the riskier one; but it widens what one approval allows, so it is your decision.

## E-B4-03 A rollback during a rollout does not reach the devices inside the rollout

**Status:** fixed 16ce8850

Severity: high. Steps: Development serves release 3; roll out release 4 to 10%/20%; Releases, roll back to release 1. Expected: every device gets the rollback, release 5 (REL-006). Actual: Studio says "Rolled back to release 1 … Devices now get: Release 5", the rollout stays Active at 20%, and by the selection code its share keeps getting release 4, the one rolled back. The same holds for a promotion of a newer release. Seen once live (the state in Studio) and shown for the devices by the test.
Cause: `ListServingRollouts` chose by state only and never compared the candidate with the channel's release; only the start of a scheduled rollout did.
Fix: 16ce8850. A rollout serves only while its candidate is newer than the channel's release; the scheduler ends an overtaken one as Aborted with the reason and leaves the channel alone. Guide updated.
- Failing before the fix: `rollout_integration_test.go:686: device 0 (in the rollout: true) is served release 2 after the rollback, want 3` (all devices of the share).

## E-A-L10 The overview map and the open console cover the timeline strip

**Status:** fixed 0b51705c

Severity: medium (the timeline's name and play button cannot be reached). Steps: select a widget > Page > Timelines > Add a timeline, in a window of 1600 px or less; then open the Developer console. Expected (STU-050): the strip stays usable beside the other panels. Actual: the map lies over its start, at 1280 px the docks lie over both ends, and the open console hides it whole. Evidence: positions measured in the browser at 1280, 1440 and 1600 px, console shut and open: 6 of 6 cases overlap before, 0 of 6 after. Fix: "keep the timeline strip clear of the map and the console".

## E-A-L12 A step added with an empty required key is called valid and fails on the device

**Status:** fixed e7bf0f57

Severity: medium. Steps: action graph > add "dbUpsert" (or dbUpdate, dbDelete, kvSet) > choose the collection and the record, forget Key > Problems shows 0 > send to a device > tap. Expected (STU-065 "validation of every path"): Studio marks the required key as missing. Actual: 0 problems; the device answers "Something went wrong. Please try again." and stores nothing. Cause: studio/apps/web/src/features/action-graph/graph-model.ts `defaultFor` writes "" for every required text, so the compiler's "required input" check never fires. Seen in e2e-a2-todo ("Add a sample task"). Fix: open: leave required texts out of a new step, so that the existing check reports them.

## E-A-L13 A release test failed on the branch since 16 December

**Status:** fixed 1b19ed75

Severity: medium (a red gate hides new breaks: the whole internal/release package was red). Steps: `go test ./internal/release -run TestHostBuildCompatibility`. Expected: green. Actual: the publish is refused, PLX-8051. Cause: 38aa4344 added warning PLX-1132, which a page of the test project triggers on purpose. Fix: "keep the host build test free of other warnings".

## E-A-L15 Binding a secure text field to a form field drops the field's protection

**Status:** fixed 27734429

Severity: medium. Steps: a page with a form; SecureTextField > Form field > pick a field. Expected (SCH-012, SEC-092): the event's text is "never logged, traced or persisted", so the field it is written to is marked sensitive. Actual: the field stays unmarked and nothing says so, so its value may be traced and may be read by trackEvent. Cause: `bindFieldRecipe` (studio/apps/web/src/features/panels/forms-model.ts) edits the widget only; the binding is new (daba33fd), not released. Proposed fix: (F5).

## E-A-L16 Studio's dependencies carry 11 published advisories, one critical

**Status:** fixed 0adfbe5a

Severity: medium (the critical one is in Vite's development server, which is not shipped). Steps: `bun audit` in studio/; GitHub shows the same count on `main`. Expected (docs/engineering/dependencies.md rule 4; AUD-SEC-02): patch releases are taken. Actual: vite 8.3.5, hono 4.13.16, semver 6.3.1 were behind. Fix: `build(studio): take the patch releases that close three advisories`. Needs maintainer: `dompurify` 3.4.15 inside monaco-editor (the maintainer chose on 2026-11-29 to wait for Monaco; since then a high and a moderate one were published, both about SAFE_FOR_TEMPLATES) and `ws` 8.22 to 8.23 (a minor release; only the tests' browser uses it). A: override both now (dompurify 3.5.x, ws 8.23.x). B: wait for Monaco and happy-dom. Recommendation: A for ws; A for dompurify too if Monaco does not use SAFE_FOR_TEMPLATES (then the risk is nil either way and the alert goes away).

## E-A-L19 setLocale with a locale the app does not have compiles and then does nothing on the device

**Status:** needs maintainer

Same decision as E-A-L20, where the options are described.

## E-A-L20 A picture, media or map address outside the declared domains compiles and then does nothing on the device

**Status:** needs maintainer

Checked in the code at db859c5d; both gaps still exist (no check of these properties or of setLocale's input in backend/internal/compiler).
- Both need a new error code, and every code is written to schema/errors.json.
- No registered code fits as a warning. PLX-1232 (openUrl) and PLX-1171 (data source base URL) are errors, not warnings, and their causes name only their own case. PLX-4400's cause fits setLocale, but it is an error; plxerr/diagnostic.go lets policy raise a severity, never lower it. Rewording an entry changes schema/errors.json too.
- Option A (recommended): two new warnings, e.g. PLX-1234 REMOTE_MEDIA_DOMAIN_UNDECLARED and PLX-1616 LOCALE_NOT_SUPPORTED_BY_APP (both numbers free). Additive, generated: schema/errors.json, docs/reference/errors.md, codes.g.dart, as 38aa4344 did for PLX-1132. No hand-written contract and no spec text needs a change (Appendix F gives ranges with examples).
- Option B: reuse PLX-1232 and PLX-4400 at their error severity. No generated file changes, but projects that publish today would be refused, and PLX-1232's documentation page would talk about openUrl.
- E-A-L20, what goes through the runtime's domain check (renderer.dart `_allowed`): AudioPlayer.url, VideoPlayer.url (mediaSource); LottieView.url, RiveView.url (remoteBytes); every ImageSource.url (Image, CircleAvatar, Switch, SwitchListTile, CupertinoSwitch, ProfileHeader, PromoBanner, ImageGallery, ProductCard); MapView and OrderTrackerMap tileUrlTemplate; images inside Markdown text (not a property of their own). `asset:` goes another way.
- E-A-L19: the runtime asks `resolve(tag, supported, '')` (locale_controller.dart `request`); Go has the same rule as l10n.Resolve(tag, supported, ""), which returns ErrNoLocale.

## E-A-L25 Studio cannot put a line break in a text, so Markdown has no headings, lists or paragraphs

**Status:** fixed abdc5d55, aee24489

- Severity: medium (MarkdownView and TermsViewer are of no use when authored in the properties panel)
- Steps: insert a MarkdownView or TermsViewer; paste or type a text of several lines in `source`.
- Expected (STU-121, WGT-020): the lines stay, and the device shows headings, lists and paragraphs.
- Actual: the field has one line and drops the breaks. On the device e2e-a2-signup's terms are one large heading with "## Your card" in the middle; the magazine's contents show "[the editor's blog](…)" the same way.
- Evidence: device photo; exports hold "## Account terms  The account is free …"; red test in properties.test.tsx.
-

## E-A-L4 Two reference bundle goldens were stale since 14 December, so TestReferenceAppsCompileTheirP9Scenarios_DX_004 failed on the branch

**Status:** fixed e6ff966e

Severity: medium (a red gate hides new breaks). Cause: 82a24a2f, 47d2364c and b631d9d4 regenerated every golden but plux_bank/bank.pxb and plux_express/express.pxb. Fix: e6ff966e; with the old locale files only the pattern "d" differs.

## E-A-L5 An untouched canvas asks the browser for frames for ever

**Status:** fixed 55b1e295

Severity: medium (performance: battery and heat for every developer; STU-120, §30). Steps: open any plugin canvas, touch nothing, record 8 s. Expected: no work while nothing changes. Actual: three `requestAnimationFrame` loops (overlay marks, zoom percentage, view map) ran on every refresh, 361 calls each in 8 s, to ask whether the view had moved. Seven idle pages used about 2.5 of 4 cores. Fix: the canvas surface says when its view or size changes (`onView`), and one shared reader (`use-follow-view.ts`) asks for a frame only then. Test: `use-follow-view.test.tsx` failed with 2 frames pending on an untouched canvas, then passed.

## E-A-L8 A hex colour typed or pasted in a colour picker is lost without a word

**Status:** fixed 09a890f8

Severity: medium (every colour property of every widget). STU-062. Steps: select a widget > a colour property > type CC0000 in Hex > Enter; or paste #CC0000 > click elsewhere.
Expected: the colour is set. Actual: Enter does nothing and Escape then drops the text; the field keeps six characters, so a pasted #CC0000 becomes #CC000 and is dropped in silence; three-digit and eight-digit codes are dropped too; leaving the untouched field of a property without a colour sets black.
Evidence: (`typed: CC0000 … row: error`). Failing before the fix: `Expected: [ "#CC0000" ]`, not called.

## E-A-O1-02 A change of only a box's corners, opacity, shadow, gradient, arc or clip does not redraw it

**Status:** fixed a7bfb40c

Severity: medium (canvas, not verified in the browser). Steps (scene model): replace a painted rect by one that differs only in `radii` (also `opacity`, `shadows`, `arc`, `clips`). Expected: its bounds are damaged. Actual: 0 damaged rectangles, so its tiles stay as they were until something else touches them. Cause: `damageOf` in studio/packages/canvas/src/scene.ts: `sameBoxStyle` compares fill, stroke and radius only, then damages the edges that moved, which are none. Fix: `sameBoxStyle` false when either box `isPainted` and the painted fields differ.
Fixed (O3, a7bfb40c). Failing before the fix: "(fail) [STU-121] an item that changed in how it is painted is redrawn where it was and is > the scene redraws a box whose corners, opacity, shadow, gradient, arc or clip alone changed". A widget's own box shadows were outside its bounds too; they are inside now, not part of the hit shape.

## E-A-O1-03 The lower lines of a text are outside its bounds

**Status:** fixed d3d8fba1

Severity: medium (canvas, not verified in the browser). Steps (scene model): a text item of six lines at size 14; query the tile 64 to 128 below its top. Expected: the text. Actual: none; its bounds are 19.6 high, one line (`uprightBoundsOf`, `size * TEXT_HEIGHT_FACTOR`). So a tile that holds only the lower lines does not draw them, and a click on them misses the text. Fix: give the text's item the height its layout measured (`Placed.h`).
Fixed (O3, d3d8fba1). Failing before the fix: "(fail) [STU-003] a text of several lines is as high as its lines > a change of it redraws every line, also those it no longer has. Expected: 220, Received: 119.6". Left: E-A-O3-01.

## E-A-a2-F14-03 A rotated widget is not drawn rotated on the canvas

**Status:** fixed 4bd63dbb

Severity: medium (canvas only). Steps: put a Transform with `angle` 0.5 around a Container of 100 by 40. Expected (STU-005): the box turned, as Flutter paints it. Actual: an upright box between the two turned corners, its text upright; AnimatedRotation and RotationTransition are drawn unturned. Cause: `globalRects` (studio/packages/layout/src/node-rects.ts) keeps upright rects, and the canvas' items have no rotation. `Transform.flipX`/`flipY` likewise mirror nothing. Fix: open; it needs a transform on `Placed` and on the canvas' items.
FIXED (O1, 24 Dec, fix/e2e-o1): `Placed.turn`, `turn` on the canvas' boxes, texts and clips; `flipX`/`flipY` and `AnimatedRotation` too. Failing before the fix: 13 fail of 19 in turned.test.ts and transform-look.test.ts ("(fail) its box is drawn turned about its middle, in and out of tiles"); green: 19 pass. Left: RotationTransition, see E-A-O1-01 (needs a decision).

## E-A-c3-01 The canvas drops a SliverAppBar's `bottom`

**Status:** fixed 9e2761d9

Severity: medium. Steps: add a SliverAppBar with a TabBar in its `bottom` slot in Studio. Expected (STU-005): the tabs under the toolbar, the header that much taller, as on the device. Actual: nothing is drawn. Cause: `sliverAppBarScene` (studio/packages/layout/src/widgets/scene-widgets.ts) forwards only leading/title/actions and the header extents ignore the bottom. Not fixed.

## E-A-d1-12 "Let this plugin reach localhost" writes a domain the schema refuses

**Status:** fixed 325350d3

Severity: Medium (seen twice)
Steps: REST source > New base URL https://localhost:9517 > "Let this plugin reach localhost".
Expected (SEC-080): the button is not offered, or the refusal is explained. Actual: PLX-1005 "localhost" is not a valid value at /capabilities/networkDomains/0; the draft cannot be applied.
Cause: features/designers/source-base-url.tsx:132 offers every host; use-source-editor.ts:45-55 writes it unchecked against schema/json plugin pattern (needs a dot). Fix: not fixed; filter hosts by the pattern and say why.

## E-A-d1-13 An imported or wrong base URL cannot be corrected from the data source form

**Status:** fixed 7d948c41

Severity: Medium (seen once)
Steps: import OpenAPI with server http://localhost:9517, set http addresses, then pick a new variable.
Actual: the old variable keeps its addresses; PLX-1502 x3 stay until edited in app canvas > Environment variables; the form offers no edit or remove once set.
Cause: features/designers/source-base-url.tsx (address fields only for missing values). Fix: not fixed; show the addresses as editable fields.

## E-A-d2-02 A form field cannot be marked sensitive in Studio

**Status:** fixed 49b9b82c

Severity: medium (a developer who builds a password, IBAN or code field by hand cannot turn on the protection; only the JSON tab can)
Steps: select a page, Page, Forms, Add a form; look at a field. Reproduced on two pages.
Expected (SCH-012, SEC-092, STA-020): a control for the field's `sensitive` flag, as the state designer has for a state entry.
Actual: name, type, initial value and checks only; `docs/reference/forms.md` describes the flag.
Cause: `studio/apps/web/src/features/panels/forms-section.tsx` `FieldRow` never read or wrote it; `forms-model.ts` `FormField` dropped it.
Fix: a "Sensitive" check box in the field. Failing before the fix: `Unable to find role="checkbox" and name "Sensitive"`.

## E-A-d2-03 Only seven widgets can be bound to a form field, none of the form-specific ones

**Status:** fixed daba33fd

Severity: medium
Steps: page with a form; select a PhoneInput (or IbanInput, AmountInput, SecureTextField, CheckboxListTile, SwitchListTile, Radio, RadioListTile, ConsentCheckbox, CountryPicker, CurrencyPicker, DualCalendarDatePicker); Properties. Expected (STU-065, STA-020): "Form field, Bind to a field", as for a TextField. Actual: no such card; each field needs an expression and an action graph by hand. A bound Checkbox also writes `event`, a `bool?`, into a `bool` field, which does not compile; and an amount has no field type (`money?` is not in the list).
Cause: `studio/apps/web/src/features/panels/forms-model.ts` `INPUT_TYPES` lists seven types and always binds `value` and `onChanged`.
Fix: the table names each widget's property, event and written value. Failing before the fix: `- "groupValue": { / + "value": {`.

## E-A-d2-06 Changing a form field's type leaves an initial value the new type refuses

**Status:** fixed 043dcbb0

Severity: medium (every date, number or yes/no field starts with an error the person cannot see). Steps: Page, Forms, Add a field, Type `date?`. Expected (STA-020): no error. Actual: `PLX-1117 not a date?: "" is not a date /forms/0/fields/1/initial`; the "Initial value" box looks empty, so nothing shows what to clear. Reproduced twice (type a date, then clear it, is the way round).
Cause: `studio/apps/web/src/features/panels/forms-section.tsx` changes `type` alone; a new field starts as a string with `""`. Fix: `setFieldTypeRecipe` also gives the type's empty value. Failing before the fix: `+   "initial": "",`.

## E-A-d2-07 A range or an amount cannot be bound to state in Properties

**Status:** fixed 2047a632

Severity: medium (a RangeSlider or AmountInput stays at its fixed value; only the JSON tab can bind it). Steps: RangeSlider, Properties, Values; or AmountInput, Properties, Value. Expected (STU-062): "How values is given" with "PXL expression", as other properties have. Actual: only boxes for `start` and `end` (or `amount` and `currency`), and those have no such menu for the range.
Cause: `studio/apps/web/src/features/panels/right-dock.tsx` `BoundValueEditor` offers the menu only for number, int, bool, enum and list; kind `object` goes straight to the field editor. Fix: the same menu for RangeValues, RangeLabels, LatLng and money; the field boxes stay for the fixed value. Failing before the fix: `Unable to find a label with the text of: values: PXL expression`.

## E-A-f1-01 A data source of kind `function` compiles but never loads

**Status:** needs maintainer

Severity: Medium. Steps: Data sources > Add data source > Kind: Plux Function, any config; compile; open the page. (Read in the code, not run on a device.)
Expected (DAT-001, status WIP): a Plux Function works as a source, or the compiler refuses it. Actual: the compiler accepts any `config`; the runtime fails the source with "source <name> is of a kind this runtime does not load".
Cause: no document defines the config of a function source; packages/plux_flutter/lib/src/data/source.dart:240 throws for `DataKind.other`.
Fix: open, needs the maintainer. Option A: define the shape (function, input) in the spec, compiler and runtime; complete, but a contract change. Option B: the compiler refuses the kind until A exists; small and honest, but documents that compile today stop compiling. Recommendation: B now, A as its own slice. Studio's form shows a note for this kind and keeps the JSON tab.

## E-A-f1-02 The live validator missed the compiler's findings in a data source

**Status:** fixed 23fea341

Severity: Medium. Steps: data source designer > a config the schema allows and the compiler refuses (such as PLX-1174 for a header value).
Expected (SCH-040, STU-063): shown while editing. Actual: the designer said valid; the error came at compile time.
Cause: `ValidateDocument` checked plugin.json against its schema only.
Fix: 23fea341 (`ValidatePlugin`, `pluxCheckPlugin`; findings shown at their field).

## E-A-f1-06 A click on Apply is lost when the previous save lands

**Status:** fixed 9b7437d9

Severity: Medium. Steps: any designer that checks its draft with `useCheck` (data sources, theme, database schema, app variables): apply, change something else, press Apply as the first save's answer arrives. (Seen in a component test, 3 of 16 runs; not tried in a browser.)
Expected (STU-063): Apply stays usable while the draft is valid and unchanged. Actual: it is disabled for at least 300 ms and the click does nothing, without a message.
Cause: a save loads the project into the validator again, which brings a new `validatePage`; `useCheck` (studio/apps/web/src/features/designers/use-document.ts) then went back to "checking" for the same draft. Older than the data source forms.
Fix: the last commit for this finding; the last answer stays until the new one. Test: use-document.test.ts.

## E-A-f5-01 Three more inputs whose event is sensitive bind to a field that is not marked

**Status:** fixed d4247a31

- **Severity**: medium. Fixed (option A, decided by the coordinator). Test first: `Expected - AmountInput, IbanInput, PhoneInput` (forms-model.test.ts:178).
- **Steps**: a page with a form; IbanInput, AmountInput or PhoneInput > Form field > pick a field.
- **Expected** (SCH-012, SEC-092): the registry says of their `onChanged` payload `"sensitive": true` ("carries a personal or secret value; traces and telemetry never record it"), so the field that takes it is sensitive too.
- **Actual**: the event's own trace is redacted, the field is not marked: a step that reads `page.<form>.values.<field>` is traced and `trackEvent` may read it.
- **Cause**: `INPUT_TYPES` in studio/apps/web/src/features/panels/forms-model.ts has `sensitive` for SecureTextField only.
- **Options**: A (recommended): `sensitive: true` for the three as well, one word each; a developer who wants the amount in analytics takes the mark away in Page > Forms. B: leave it, and say so in the guide.

## E-A-f7-01 Assets shows a file named by `asset:<key>` as Unused

**Status:** fixed ae2a3e4d

Severity: medium. Open. Read in the code, not reproduced in the browser.
Steps: choose a file for an AudioPlayer's url, open Assets.
Expected: the file counts the widget as a use; deleting it warns; Replace… moves the use.
Actual: it counts none, so delete does not warn (publishing then fails, the listed key names no asset) and Replace… leaves the url on the old file. The size meter leaves out bundled Lottie and Rive files used this way.
Cause: `plugin-canvas/asset-uses.ts` (`namesAsset`, `replaceAssetRecipe`) knows `{"$asset": id}` only, and `useAssetElsewhere` searches other documents for the ID, not the key.

## E-A-f7-02 The JSON editor drops unapplied text when another document is chosen

**Status:** fixed b21b53bd

Severity: medium. Open. Read in the code, not reproduced in the browser.
Steps: JSON editor, change the text, choose another document in the list, go back.
Expected: it asks, as closing now does.
Actual: the text is replaced by the other document's, without a question.
Cause: `useBuffer` in json-editor-overlay.tsx seeds the text again when `path` changes.

## E-A-n1-02 Branch lists of an action graph step have no visible label

**Status:** fixed 2d6eefca

- Severity: medium.
- Steps: Action graph, add condition: three lists all reading "Nowhere" (seen on NavigationBar and FilledButton).
- Expected: STU-065, a person sees which list is then, else, onError.
- Actual: names only in aria-label.
- Cause: `studio/apps/web/src/features/action-graph/step-node.tsx` PortRow passes `label` to `Select`, which only sets aria-label.
- Fix: visible caption. Failing before the fix: `getByText("onSuccess goes to")` not found. Green: 20 tests in features/action-graph.

## E-A-n1-03 The labels of a destination list in the inspector are 25 px wide

**Status:** fixed e2c22161

- Severity: medium (every NavigationBar, BottomNavigationBar, rail, drawer).
- Steps: select a NavigationBar, Properties, Destinations: the Label box shows one letter.
- Expected: STU inspector, the text being edited is readable.
- Actual: textbox "destinations 1.label" is 25 px wide in a 250 px panel.
- Cause: nested list rows keep the label column and the two side buttons (features/panels property rows).
- Proposed fix: stack label above control for nested list items.

## E-A-n1-05 "PXL expression" on an empty graph input writes an invalid empty expression

**Status:** fixed a821edc4

- Severity: medium (every empty input of every step).
- Steps: Action graph, navigate step, params empty, press "PXL expression" (seen twice, clinic home tiles).
- Expected: STU-065, the expression editor opens.
- Actual: toast "A change was not saved and has been undone: minLength: got 0, want 1".
- Cause: `studio/apps/web/src/features/action-graph/step-node.tsx` InputRow toggle sets `{ $expr: literalText(value) }` even when it is "".
- Fix: the empty editor is local row state until text is typed. Failing before the fix: `toEqual({})` received `{key:{$expr:""}}`. Green: 21 tests in features/action-graph.

## E-A-n1-06 A link that passes no params at all to a page with a required parameter compiles

**Status:** fixed ff846bbf

- Severity: medium (compiles, then PLX-4101 fallback on the device).
- Steps: Page › Parameters, add `doctor` required with a mock; leave the existing tile links without params: 0 errors (clinic).
- Expected: NAV-001, typed parameters checked at compile time (PLX-1203).
- Actual: no diagnostic.
- Cause: `backend/internal/compiler/graphs.go` checkInputs skips absent inputs, so routeParams never ran.
- Fix: check `{}` when params is absent. Failing before the fix: `no PLX-1203 at .../steps/2/input/params`. Green: compiler package.

## E-A-n1-08 The canvas draws a BottomNavigationBar as an empty box

**Status:** fixed e71b90e6

- Severity: medium.
- Steps: add BottomNavigationBar with two items (routine, Progress): the canvas shows a blank bar.
- Expected: canvas equals the device (STU canvas fidelity).
- Actual: no icons or labels.
- Cause: `studio/packages/layout/src/scene/material-leaves.ts:78` is a sized leaf with no children drawn.
- Fix: not made when written.

## E-A-p2-01 A dimension token is offered on counts and durations

**Status:** fixed 36e02378, f0fe3450

Severity: medium. Steps: Carousel > Properties > intervalMs > bind a token > space.md. Expected (STU-062): only values the compiler takes. Actual: 'token "space.md" is a dimension token, which cannot be a int'. Cause: every number field offered every dimension token. Fix: lengths only.

## E-A-p2-02 Unbinding a token leaves a value outside the property's range

**Status:** fixed 36e02378

Severity: medium. Steps: Icon > fill > bind space.md > unbind. Expected (STU-062): a value in range. Actual: 12, "outside [0, 1]". Cause: as 01. Fix: tokens only within bounds.

## E-A-p2-06 Add item writes an empty string for an enum or a list of lists

**Status:** fixed 58f46f86

Severity: medium. Steps: BarcodeScanner > formats > Add item; DataTable > rows > Add item. Expected (STU-062): a valid entry. Actual: '"" is not a value of BarcodeFormat', "expected a list". Fix: the first enum value, an empty list.

## E-A-p2-09 A new destination has an icon that does not exist

**Status:** fixed b28cecc1

Severity: medium. Steps: NavigationBar > destinations > Add item. Expected: a valid entry. Actual: 'no icon ""'; a new cart line had no money. Cause: regression of the first 04 fix, caught by a check of every property. Fix: a circle icon, 0 EUR.

## E-A-p2-10 Expression mode is offered on literal-only properties

**Status:** fixed 3d991cb7

Severity: medium. Steps: Switch > adaptive > PXL expression. Expected (STU-062): not offered. Actual: "accepts literals only". Fix: no mode button where bindable is false.

## E-A-w1-05 An action on a freshly dropped DragTarget fails to compile with 'type "T" is not declared'

**Status:** fixed 28061601

- Severity: moderate. Steps: drag DragTarget onto a screen, Actions > Show a message > Add action. Expected (ACT-001, STU-061): it compiles, or the problem names what to set. Actual: PLX-1115 'type "T" is not declared' on events/onAccept; setting dataType "string" clears it (checked).
- Cause: the palette sets neither `dataType` nor `accepts`; `backend/internal/compiler/typecheck.go:455` hands the unbound parameter `T` to the event's environment. Proposed fix: A) type an unbound event payload as dynamic; B) report "set Data type or Accepts" instead.

## E-A-w1-07 A new timeline on a widget with a colour turns it opaque cyan

**Status:** fixed b998c023

- Severity: moderate. Steps: Page tab > Timelines > Add a timeline on a screen with nothing selected (habits Wins, done once in Studio; the unit test reproduces it). Expected (ANI-002): the first keyframe is transparent. Actual: the screen fills with cyan.
- Cause: `studio/apps/web/src/features/plugin-canvas/timelines.ts` `startValues` returns "#00FFFFFF" (ARGB order); documents use RRGGBBAA. Test failed first. Fix: committed.

## E-A-w2-01 A palette click ignores the slot whose row was chosen in Layers

**Status:** fixed 395eaf6f

Severity: medium. Steps: Layers, click the row "actions (empty)" of an app bar; Insert, click PopupMenuButton. Expected (STU-061): the menu goes in `actions`. Actual: it goes in `leading` (the first free single slot); list slots such as `actions` can never be filled by a click or from the keyboard. Cause: `studio/apps/web/src/features/panels/left-dock.tsx` `select()` turned a slot's row into its widget and dropped the slot; `insertionPoint` then guesses. Fix: `slotPlace` (panels/model.ts) and `aimed` in left-dock.tsx. Failing before the fix: `- "actions" / + "leading"`.

## E-A-w2-04 A new icon button starts with the word "Text", and the icon clicked into it lands in `selectedIcon`

**Status:** fixed 32e9cc49

Severity: medium. Steps: Insert, IconButton; Insert, Icon. Expected (STU-061): an icon button with an icon. Actual: the button shows "Text"; the clicked icon goes in the unseen `selectedIcon`, as `icon` is taken. The fix of E-A-w1-06 covers only a button without slots, which the palette never makes. Cause: `studio/apps/web/src/features/panels/catalogue.ts` `requiredSlots` fills every required slot with a Text; IconButton had no starter. Fix: IconButton starts with the `add` icon, as the floating action button does. Red line: `- "type": "Icon", / + "type": "Text"`.

## E-A-w2-09 A Cupertino navigation bar is drawn under the status bar on the canvas

**Status:** fixed 44e581b7

Severity: medium. Steps: put a CupertinoNavigationBar in a page's app bar. Expected (STU-005): 44 px of content under the status bar, as on the device. Actual: the clock, the camera and the battery cover the title and the buttons. Cause: `studio/packages/layout/src/scene/cupertino.ts` `buildNavigationBar` took `safeTop` only from a prop that no page has. Fix: the view padding's top. Failing before the fix: `Expected: 68 / Received: 44`.

## E-A-w2-10 Moving a text to a translation key leaves errors in Problems until the page is loaded again

**Status:** fixed 0a87a4d1

Severity: medium (the app looks broken: 45 texts gave 46 errors). Steps: select a Text, "Move to a translation key", confirm; repeat; wait for "All changes saved"; open Problems. Expected (I18N-007): no error, the key exists. Actual: `no translation key <id> in translations/keys.json PLX-1102` for each moved text; the errors stay after the save and after the next edits, and are gone after a reload (seen twice, 45 and 7 texts). Cause: not found; the check seems to run on the app's documents as they were when the page opened. Fix: not made when written.

## E-A-w2-12 No "Move to a translation key" for texts inside list items, nor for the semantics label

**Status:** fixed db469246

Severity: medium. Steps: select a CupertinoTabBar (items 1.label), a CupertinoContextMenu (actions 1.label) or any widget's Accessibility › Semantics label. Expected (I18N-007): the globe button that every other text property has. Actual: no button; an Arabic app keeps "Services" and "Shop" in its tab bar and an English name for screen readers. Cause: `studio/apps/web/src/features/panels/right-dock.tsx:905` offers the button only for a top-level string property (`isTranslatable(prop)`); list fields and the accessibility tab have none. Proposed fix:
More on E-A-w2-10: the same happens with an address. Data sources > Import > "Set the addresses" for a new base URL, Apply: Problems keeps `no string variable "cornerCoffeeBaseUrl" is declared in app.json PLX-1170` although the variable was just stored. So the check of a plugin page does not see changes made to app-level documents (`app.json`, `translations/keys.json`) in the same visit.

## E-A-w2-13 A money property cannot be bound: Studio offers an expression that the compiler refuses

**Status:** fixed d33ff5a0

Severity: medium. Steps: select a CartSummary; Subtotal > Amount > "PXL expression", type `amount(money(plugin.price, "EUR") * plugin.cups)`; Currency `EUR`. Expected: the property accepts an expression of type money, as `lines` on the same widget accepts a list, and Studio offers nothing the compiler refuses (requirement ID not looked up). Actual: the canvas draws the right sum, Problems says `not a money: want {"amount", "currency"} for money PLX-1106`; the property itself has no expression button, so a basket with a total that changes cannot be built with CartSummary by hand. Worked around with a ListTile and `format.money(...)`. Cause: `studio/apps/web/src/features/panels/right-dock.tsx:550` `ObjectEditor` edits money as two string fields (`moneyFields`, line 545), each with its own mode menu, and the property gets none. Fix: a mode menu on the money property and literal-only fields; not short, proposed: Open.

## E-A-x1-01 Quick action "Set state" writes the typed value as a literal string only

**Status:** fixed ddb9ad82

- Severity: medium (unusable for bool/number entries and for expressions; the action graph editor is the way round).
- Steps: select a Switch bound to a bool entry › Actions › Set state: State path `plugin.lightsOn`, Value `event ?? false` (or `true`) › Add action (seen on SwitchListTile, Slider, Switch).
- Expected: ACT-001, STU-065: the value takes the entry's type or an expression.
- Actual: compile error PLX-1106 "not a bool: event ?? false is not a bool".
- Cause: studio/apps/web/src/features/plugin-canvas/quick-actions.ts:96 writes `args["value"] = input.value` as a string.
- Fix: open: convert by the entry's declared type, else write `{ "$expr": … }`; offer the literal/PXL toggle the graph has.

## E-A-x2-01 A SettingsList's rows are not drawn in the canvas

**Status:** fixed 8384d5c2, db859c5d

Severity: medium. Fixed: 8384d5c2.
Steps: drag SettingsList, add a section (title, count 2), click SwitchListTile and ListTile into it.
Expected (STU-006, STU-005; runtime `buildSettingsList`): header, then the rows.
Actual: only the header; the rows are in Layers and in the export but not on the screen, so they cannot be seen or clicked.
Cause: `studio/packages/layout/src/widgets/layer2-c.ts` `settingsList` laid out the headers only.
Fix: done; test in `widgets/screen.test.ts` failed first (`Expected: > 0, Received: NaN`).

## E-A-x3-01 invokeFunction taken from the built-in list cannot be completed, and deployed functions are not offered

**Status:** fixed b0db2143

Severity: medium. Steps: e2e-functions (functions e2e.probe and e2e.bare deployed with `plux fn deploy`), button, Editors, Action graph. There is no "Functions" section; add the built-in "invokeFunction". Twice (both screens). Expected (ACT-060, STU-065): the step offers the function to call. Actual: only `input` and the branches; the Problems list says `action invokeFunction needs input "function"` (PLX-1107) and nothing on screen can set it.
Cause: `studio/apps/web/src/features/action-graph/graph-model.ts:145` hides the `function` input of the wrapper; `:198` lists only the project's function documents, which Studio cannot create (E-B3-01). Proposed fix: either do not offer the bare wrapper actions, or show a choice of the deployed functions (needs the function contract).

## E-A-x3-02 A blank app has no way in Studio to declare native routes, slots, actions or host events

**Status:** needs maintainer (host events fixed in c4edccfe)

- Failing before the fix: `Unable to find role="button" and name "Host events…"` (3 fail); green: 3 pass (app-canvas/host-events.test.tsx).
- Open: native routes, slots and actions, as planned.

Severity: medium. Steps: blank app, add emitHostEvent (event "jobStarted") and callNative. Expected (SCH-032, ACT-060): declare them, or pick from the host's catalogue. Actual: `no hostEvent is named "jobStarted"` (PLX-1102) and `action callNative needs input "action"` (PLX-1107); no form declares either (`app-canvas/app-logic.tsx:27` only reads `hostEvents`; `action-graph/use-native-actions.ts` only reads the host build's catalogue). Fix: open (upload of the host catalogue, or a form).

## E-A-x5-01 The action graph says "The validator is not available." once an emitEvent step is added on a page

**Status:** fixed 0e47e940

Severity: medium. Reproduced twice.
Steps: e2e-a2-flows > Settings; add a button; Editors > Action graph (header: "No problems found."); add the step `emitEvent`.
Expected (STU-065): the graph shows the step's finding, as the canvas Problems panel does (PLX-1107 `action emitEvent needs input "event"`).
Actual: the header changes to "The validator is not available." and stays so after "Remove step", while the dialog is open. The canvas Problems count stays right.
Cause: the canvas and the open graph check the same edit of the page at the same time, and the second request for a file cancelled the first (`ValidatorHost`); the graph shows a cancelled check as "not available".
Fix: fix/e2e-lead (a check of the same content still under way answers both), red then green in validator.test.ts.

## E-A1-02 Actions tab names a link target by a button's label

**Status:** fixed 24c30cf7

- Severity: medium (wrong screen name; with two such screens the list cannot be told apart).
- Steps: new blank app, drag a FilledButton onto the entry screen, select it, Actions › Navigate target list.
- Expected (STU-046): the screen's title as the canvas shows it. Actual: "Button (This plugin)".
- Cause: `panels/right-dock.tsx` ActionsPanel used `readPlugin(documents)` titles; a `{"$t":…}` title falls back to the first text (`plugin-model.ts` screenTitle). The canvas uses `titledScreens`.
- Fix: commit "fix(studio): name link targets by their translated screen title". Other plugins' screens in the same list still use the fallback (not fixed: needs per-plugin translations).

## E-A2-02 The action graph editor cannot set retry, timeout, concurrency or detached

**Status:** needs maintainer

Severity: medium (needs maintainer). Steps: Editors > Action graph: a step offers only its inputs, its ports, Make entry, Remove.
Expected: ACT-003 (concurrency per trigger), ACT-004 (detached), ACT-005/006 (per-step timeout and retry) can be set by a developer in Studio.
Actual: no control; only the JSON editor. Evidence: action-graph/step-node.tsx StepNode, common.schema.json $defs step.retry/timeoutMs, eventHandler.concurrency/detached.
Needs maintainer: A: add "Run policy" fields to the step card and the event bar (recommended; a feature, not a fix). B: document them as JSON-only.

## E-A3-03 Link targets and ghost screens are named by the first text on the page

**Status:** fixed 15d339db

Severity: medium. Steps: put a Text "Text" on the home screen; select a button > Actions > Target screen: home is listed as "Text"; same for ghost screens of other plugins.
Expected: the screen's title (STU-047, STU-052), as the canvas header shows. Actual: first Text content.
Evidence: plugin-canvas/ghosts.ts readAppScreens used `firstText(p.root) ?? p.title`.
Fix: fix(studio) "name link targets and ghost screens by their title" (ghosts.test.ts failed first: Expected "Detail" Received "Hello").

## E-B-x6-01 Audit log: date and actor filters, and Export CSV, work only on the 100 loaded rows

**Status:** fixed 40ffa36c

Severity: medium (an auditor gets "Nothing to show" for days that have thousands of entries, and an export that looks complete but is not).
Steps: Administration > Audit log. (a) Set From and To to 2026-12-22 (or only To), Apply. (b) Clear the filters, press Export CSV.
Expected: SEC-140 / STU-116 "audit log search and export": every matching entry, or a clear statement that only the loaded rows are covered.
Actual: (a) no rows, "Nothing to show", although the database holds 10,035 entries of 22 Dec for this organisation (only a "Load more" button remains, 100 rows per press, newest first). (b) audit.csv has 100 rows; the organisation has 17,691 entries; nothing says so.
Evidence: ?from=2026-12-22&to=2026-12-22 and ?to=2026-12-22 (both empty);  (100 rows). The action=secret.set filter (server side) exported exactly the 1 row the page showed.
Cause: studio/apps/web/src/features/admin/audit-page.tsx:50-52 filters the loaded pages in the browser (keepEntry: from, to, actor); line 106 exports that same `shown` list. Only action and resource go to the server.
Note: the Actor filter matches the display name; typing the account's e-mail address gives no rows.

## E-B-x6-02 Audit entries for secrets and variables do not say which one changed

**Status:** fixed d3f96eb1

Severity: medium.
Steps: Administration > Environments and secrets, set then delete a secret; open Audit log.
Expected: SEC-140: actor, action, target. The target identifies what was changed.
Actual: "secret.set  environment <uuid>" and "secret.deleted  environment <uuid>"; the key name is nowhere (detail empty), so two secrets of one environment cannot be told apart.
Evidence: audit_log rows of 23 Dec 16:12 and 16:14 (detail length 0).
Cause: backend/internal/tenancy/apps.go:763 and :855 (and :698 for variable.set) call s.record(..., "environment", envID) without the key.

## E-B-x6-03 Installation > Job queues calls failing jobs "waiting" and hides discarded jobs

**Status:** fixed 29bb82be

Severity: medium (an operator cannot see that work is failing).
Steps: as installation administrator open /installation/jobs.
Expected: STU-116: installation health and jobs.
Actual: one row "maintenance waiting 111". In river_job all 111 are `retryable` (99 attestation.status_list, 14 attempts, TLS error fetching the list; 12 maintenance.sweep), and 10 `discarded` jobs (9 maintenance.sweep, 1 publish manifest.sign) are not shown at all.
Evidence: select queue,state,kind,count(*) from river_job where state<>'completed'.
Cause: backend/internal/jobs/jobs.go:201 counts state IN ('available','retryable') only; backend/internal/api/installation.go (ListInstallationJobs) labels every count "waiting".
Note: the underlying TLS failures are probably this sandbox's network proxy, not a product fault.
Fixed (29bb82be, fix/e2e-o2; server and Studio, no proto change). Failing before the fix: "c.StateCounts undefined"; "Unable to find an element with the text: Retrying after a failure". The queue depth metric is unchanged.

## E-B1-02 Refusals the caller can act on were answered as an internal error

**Status:** fixed 9cf75d41

- Severity: medium. Fixed in 9cf75d41.
- Failing before the fix: `PLX-1101 is reported as internal, want already_exists` and 13 more. Green: the whole `internal/api` and `internal/server` packages after the merge.
- Steps: `analytics` create an alert rule with a name the app already has; found while testing every RPC. The same table entry was missing for 14 codes, among them a duplicate flag or experiment key, warnings not acknowledged in a release request, a plugin not published, and a wrong number, closed request or missing Studio session when a phone joins.
- Expected: the reason and what to do (SRV-006). Actual: `PLX-8090: internal error, incident …`.
- Only the translation at the edge is tested; the 14 situations were not each repeated in Studio.

## E-B1-03 An invitation is a bare code

**Status:** fixed c84893da

- Severity: medium. Not fixed. Seen for every invitation.
- Administration › Members › invite shows only the token, with no copy button and no word on what to do with it, while the page to open is `/invite/<token>` (`features/admin/members-pages.tsx`).

## E-B1-04 Search is refused to Admin and Developer

**Status:** needs maintainer

- Severity: medium. "Organisation search is unavailable." (`403 SearchService/Search`). `auth/roles.json` gives `search.read` to neither of them, nor to Viewer and Translator; `docs/plans/p9.md:199` says it is implicit with read (SRV-061, STU-013).
- A: change the plan. B: add `search.read` to every role that reads (results are scoped by permission). Recommendation: B; it changes role definitions, so it was not done.

## E-B1-05 The Admin role does less than its description says

**Status:** needs maintainer

- Severity: medium. "May do everything except manage members and keys", but 27 permissions are missing, among them `sessions.manage` (GOV-005 names administrators) and `analytics.read`, while it holds `analytics.manage`.
- A: list in the description what is missing. B: add the missing permissions. Recommendation: B for `sessions.manage` and `analytics.read`, A for the rest.

## E-B2-06 A release's content table shows UUIDs and an empty hash column

**Status:** fixed e1cd2284

Severity: medium. Steps: Releases > 1. Actual: plugin UUIDs, a blank name for the app bundle, nothing under "Bundle SHA-256". Cause: `release-page.tsx` used `pluginId` and `""`. Fix: e1cd2284.

## E-B2-08 A roll back gives no result, and reads as a failure when an approval policy holds it

**Status:** fixed e1cd2284

Severity: medium (REL-006, GOV-020). Steps: Roll back to this release. Actual: nothing after success, no link to the new release; PLX-8001 shown as "The action failed". Fix: e1cd2284.

## E-B2-09 The kill switch page hides switches, checks another permission than the server, and hides refusals

**Status:** fixed e1cd2284

Severity: medium. Pages, action graphs, data sources and functions switched off with the CLI are not listed (GetControl has only plugins); the page asks for `release.promote`, the server for `killswitch.manage` (`control_doc.go:397`), so an operator with only the second cannot use it; a mistyped plugin key is accepted without a word; a refusal has no reason (SRV-006). Fix: e1cd2284.

## E-B2-13 The end of the publish flow is a dead end

**Status:** fixed d3a9e8e1

Severity: medium. Steps: publish e2e-release to Development. Actual: step 9 shows only "Release"; afterwards "Released as release 1." with no environment, channel or link; step 7 shows a lone "Request approval" button even when no policy applies; Publish with nothing changed says "No plugin has unpublished changes." and stops. Expected: the flow leads on (STU-100, F11). Fixed: names environment and channel before and after, links to Releases, explains the approval step, and the empty state points to promotion.

## E-B2-14 Approvals > "Requested by me" is always empty

**Status:** fixed c984da33

Severity: medium. Steps: as the Developer promote to Production (held); Approvals > tick "Requested by me". Expected: my request. Actual: "No approval requests match.". The server sends the requester's name (`approval/require.go:440` Display), the page compared it with the user's ID (`inbox-page.tsx:24`); the test's stub sent an ID, so it passed. Fixed (compares names). Follow-up needing `proto/`: add `requested_by_id` so that two people of the same name are told apart. A: keep names; B: additive field. Recommendation: B with the next proto change.

## E-B2-15 Approval requests do not say which app they are for, and explain a refusal only after the security key

**Status:** fixed 1c18821a

Severity: medium. Steps: Approvals with several apps; open a request as its author; open a decided request. Actual: "release 1 is promoted to production/production" for every app; the author sees enabled Approve and Reject and learns PLX-8003 only after the comment and the key; a decided request shows disabled buttons and "You need the permission to decide approvals." to a person who has it. Fixed: App column and name, a note on one's own request, no decision form on a decided one. The guide said a policy "can" exclude the author; the server always does (GOV-021): corrected.


### Verification of E-B2-03 and 12 to 15 (22 Dec, after the restart)
- E-B2-03: `internal/compiler/...` passes. `cmd/plux` had 3 failures, none from this change: 2 help tests (fixed in 6b4a55e4) and the bank/express goldens (stale before my change: the compiler built with and without it writes the same bytes, and those differ from the golden; fixed in e6ff966e). No bundle format or `schema/` change.
- Red lines: 12 `Unable to find an element with the text: Not signed yet`; 13 `Unable to find an accessible element with the role "link" and name "Open Releases"` (and the release target text); 14 `Unable to find role="link" and name "Promote release 13"`; 15 `Unable to find an element with the text: Shop`, `... You asked for this change`, `Expected to not contain: "Your decision"`. Green: 77 pass, 0 fail (approvals, publish, releases test files). The running stack is not rebuilt, so none of these fixes was seen in the live Studio.

## E-B2-17 Telemetry limits of the registry are written again in the runtime

**Status:** needs maintainer

Severity: medium. `telemetry.fieldsPerEvent` (default 32, up to 256) can be raised, but the device always keeps 32 fields: `packages/plux_flutter/lib/src/telemetry/events.dart:69` `maxTelemetryFields = 32`, used at :84; the generated `limits.g.dart:627` is not read. `maxTelemetryText = 256` bytes (:66) and `outbox.dart:56 maxBatches = 8` are quotas on size and count without a registry entry. Expected: LIM-001, LIM-004. Found by reading the code; not reproduced on a device.
Needs maintainer (`schema/limits.json`: `enforcedBy`, new keys, delivery in the signed app bundle). A: say in the registry that the device keeps 32 whatever the server accepts. B: add `runtime` to `telemetry.fieldsPerEvent` and keys for the field text and the batches per flush, and read them. Recommendation: B.

## E-B3-02 Devices, Security profile, Signing keys and Functions show one environment without naming it, and cannot change it

**Status:** fixed a2b55b09

Severity: medium. Steps: open an app > Devices (or Security, Security > Signing keys, Functions). Expected: STU-110, STU-115, and the functions guide ("pick the environment"). Actual: always Development; Staging and Production only by typing `?env=production` into the address. Evidence: `useScope()` reads `?env`; only Releases, Experiments and Gateway had a picker (row 305 fixed those). Failing before the fix: `Unable to find role="combobox" and name "Environment"`. Fix: a2b55b09.

## E-B3-05 The Data area's plugin choice shows UUIDs

**Status:** fixed 1c0f3caa

Severity: medium (two plugins cannot be told apart). Steps: app > Data. Actual: the Plugin select lists `01a29d07-38d6-...`. Evidence: `features/data/scope.tsx` `usePluginIds` keeps only ids. Fix: `1c0f3caa`.

## E-B3-07 The Gateway's upstream form is closed before the server answers: a refused change loses everything typed

**Status:** fixed c6fde708

Severity: medium. Steps: Gateway > Add upstream > Name `Echo Api`, a base URL, Save. Actual: the form closes, the page says "The change was not saved. PLX-1005 ...", and the form opens empty again (up to 12 fields lost). An empty form says "Required." once at the very bottom, under Operations, which may be empty; Base URL and Allowed methods are not marked. Reproduced twice. Evidence: `features/gateway/upstreams-page.tsx` `onSave={(u) => { setDraft(undefined); run(...) }}`; `config-page.tsx` does the same for values.
Fix: `c6fde708`. Failing before the fix: `Unable to find role="dialog" and name "Upstream"` (a refused change), `Unable to find role="dialog"` (a refused value), 12 pass 3 fail; green 15 of 15. Not yet seen in the running Studio (not rebuilt).

## E-B3-09 Gateway operations (methods, path, assurance, transaction rule, plugins) are typed as a JSON list

**Status:** fixed 0553e019, 92177742

Severity: medium. Steps: Gateway > Add upstream > "Operations (JSON list; empty allows any path)". Expected: UI-only authoring (maintainer, 22 Dec); SEC-027, SEC-031. Actual: the rule that makes a payment need confirmation exists only as raw JSON. Needs maintainer: B: a row editor per operation. Recommendation: B.
Fix: `0553e019` (one row per operation; the same values are sent; an equality test covers every operation field). Failing before the fix: `Unable to find role="button" and name "Add operation"`; green 12 of 12. Not yet seen in the running Studio.

## E-B3-11 The gateway's streaming route reports a timeout as "was cancelled"

**Status:** fixed 84eee7eb

Severity: medium (a developer looks for a client that hung up). Steps: `GET /gateway/v1/echo/slow` with an upstream limit of 3 s. Expected: what `GatewayService/Call` answers for the same case: HTTP 503, `PLX-6062: upstream echo did not answer in time`. Actual: after 3 s HTTP 502 `the call to upstream echo was cancelled`. Same for an upstream that drops the connection. Evidence: `backend/internal/gateway/send.go`.

## E-B3-14 What a function logged before it ended in a system error is lost

**Status:** fixed 23d53248

Severity: medium (the guide sends a developer to these logs to find the cause). Requirements FN-022, FN-032.
Steps: a function panics, times out or answers too much; read its logs in Studio or with `plux fn logs`. Expected: `docs/guides/functions.md`: "Users see a system error generically; the cause stays in the logs", and for PLX-7007 "`plux fn logs`; the panic message is logged at error level". Actual: no line of that invocation exists. Evidence: `fnrunner/runner.go` `invoke` returns only the error and drops `logs`; `function/invoke.go` `run` calls `record` for a success only.

## E-B4-01 The hourly maintenance sweep fails for ever, says it signed what it did not, and piles up

**Status:** fixed 06815711

Severity: medium. Steps: a stack with the `file` signing backend and one app promoted to Production (E-B2-12); wait an hour; `docker logs plux-plux-server-1 | grep sweep`. Expected: the sweep reports what it did (SRV-052, REL-031). Actual: `"manifestsSigned":1` beside `PLX-8030 … cannot sign for production environment production`; 9 `maintenance.sweep` jobs in `retryable` at 22:30, attempt 5-11 of 25 each, all repeating the whole sweep.
Root cause: one production channel with a release that the file backend refuses to sign (`release/manifest.go` SignManifest, SEC-056). `ExpiringChannels` returns it in every sweep because it has no manifest. `RefreshManifests` returned `len(channels)`, not the signed ones; `Maintenance.InsertOpts` kept River's default of 25 attempts. The purges of the sweep do run (each part is independent), so nothing but the failure signal is lost.
Fix: count and 3 attempts (06815711). Failing before the fix: `manifest_integration_test.go:240: a refresh that signed nothing: 1 release: sign a manifest: PLX-8030` and `services_integration_test.go:75: a failed sweep is tried 0 times, want 3`.
Needs maintainer: whether the sweep should pass over a channel this installation can never sign is part of E-B2-12, option B (refuse the promotion up front, and the sweep skips such a channel with one warning). Until then the sweep fails once an hour, three attempts, with the cause named. Recommendation: B.

## E-B4-04 A double click on "Advance to next stage" advances twice or reports a false failure

**Status:** fixed 354d9891

Severity: medium. Steps: an active rollout of three stages; double click Advance. Expected: one stage. Actual: two calls; the stage moved and Studio said "The action failed. Nothing was changed. PLX-1030". When the first call is answered before the second one is handled, the second skips a stage (by code, not seen). On the last stage the button was on and answered PLX-1006.
Fix: 354d9891. Each control waits for its own call; Advance is off on the last stage. Failing before the fix: `releases.test.tsx:135` received two "advance:ro-1".
Needs maintainer (`proto/`): two people who press Advance at the same moment can still skip a stage, because AdvanceRolloutRequest names only the rollout. A: document it. B: an optional `expected_stage` field, refused with PLX-1030 when the rollout is elsewhere. Recommendation B (additive).

## E-B4-05 The experiment wizard hides why it is refused, and a double click reports a false failure

**Status:** fixed ec4f46ca

Severity: medium. Steps: on a Text, "Experiment on data"; key `greeting_test`; metric `sign_up`; Create. Expected: the key's rule. Actual: "The action failed. Nothing was changed." with no reason (the server said PLX-1005, lowerCamelCase). With a valid key a double click on Create sent two calls (200, then 409 PLX-1101), and one on Start experiment said "Nothing was changed. PLX-8033 … is running" although it had started.
Fix: ec4f46ca. Failing before the fix: both new tests in `experiments.test.tsx` failed before it.
Not changed: a reload in the middle of the wizard keeps the step and loses the entries; two variants with the same value are accepted without a hint (an experiment that tests nothing).

## E-B4-09 Flags and experiments look live in an environment whose control document is never signed (not fixed)

**Status:** needs maintainer

Severity: medium. Steps: a new app; Development; start an experiment (or switch a plugin off); `plux control get --env development`. Expected: Studio says whether devices get it. Actual: Studio says "Running"; the control document went from version 1 to 4 and every one still says "waiting for its signature", the first after more than half an hour.
Cause (by code): `control_sign.go` signNewest signs only when the environment has an uploaded root that delegates the control role; a new app's environment has none, and nothing says so. Flags, experiments, mandatory updates and forced rollbacks travel only in that document (guide rollouts-and-experiments.md, line 22). A plugin's kill switch is also in the manifest, so it still reaches devices.
Needs maintainer: A: document in the guide that the environment needs its root first. B: also say it in Studio on the experiment, flag and kill switch pages (the server already returns `signed_version`). Recommendation: both.

## E-A-L1 Counts without a plural form

**Status:** fixed 9892bd3f

- Severity: low (wrong grammar; Arabic wrong for most numbers)
- Steps: open the organisation home with one active device.
- Expected (I18N-001 style, STU-012): "7 apps on 1 device."
- Actual: "7 apps on 1 devices."
- Evidence: failing tests before the fix: Expected "7 apps on 1 device." Received "7 apps on 1 devices."; Arabic Received "٧ تطبيقات على 2 جهاز."; guard listed 24 phrases.
- Fix: 9892bd3f fix(studio): give every count in a message its plural form. notify.retention left (fixed 90).

## E-A-L11 The runtime benchmark's baseline bundle was stale, so TestRuntimeBaseline failed on the branch

**Status:** fixed 63c5899a

Severity: low (a red gate hides new breaks; no user sees it). Steps: `go test ./internal/benchproject`. Expected: green. Actual: baseline.json and bundles/_app.pxb differ. Cause: the locale changes of 14 and 15 December regenerated the compiler's goldens only (as E-A-L4). Fix: "regenerate the runtime benchmark's app bundle".

## E-A-L24 A device cannot reach the development server by its IP address

**Status:** needs maintainer

- Severity: low
- Steps: with `make dev`'s certificates, open https://10.0.2.2:8080 or https://127.0.0.1:8080 from Dart (the Dev app on an emulator without adb).
- Expected (deploy/compose/README.md: "10.0.2.2 is in the certificate too"): it connects.
- Actual: CERTIFICATE_VERIFY_FAILED, "IP address mismatch"; with the certificate that names the addresses, "unsupported name constraint type": Dart's TLS library does not support the IP limits of the development authority. https://localhost:8080 through `adb reverse` works.
- Fix: open. Option A (recommended): correct the README sentence, since `make dev` keeps `adb reverse` on. Option B: a development authority without IP limits, which would weaken it.

## E-A-L26 The terms viewer's scrollbar throws or never shows in a page that scrolls

**Status:** fixed df95210b

- Severity: low
- Steps: e2e-a2-signup, page Terms, on the desktop device: scroll the terms with the mouse wheel.
- Expected (WGT-020): the terms scroll and the scrollbar shows.
- Actual: they scroll, and each wheel step logs "The Scrollbar's ScrollController has no ScrollPosition attached"; on a phone no scrollbar shows.
- Evidence: device log; red test on Android and Linux in plux_markdown_test.dart.
-

## E-A-L3 "Wrap in" offers no scroll view, although Studio marks content that runs past the screen

**Status:** fixed c6ed451f

Severity: low. Steps: add widgets until the page shows content beyond the screen > select the Column > Wrap in. Expected: a way to make it scroll. Actual: ten containers, no scroll view. Fix: in a commit that names this finding.

## E-A-O1-01 The transitions a page timeline drives are drawn without the timeline's value

**Status:** needs maintainer

Severity: low (canvas only). Steps: put a RotationTransition (or a Scale-, Slide- or FadeTransition) on a page with a timeline whose track starts at 0.25. Expected: the child at the track's value; on the device it is the first keyframe's until the timeline runs (plux_flutter animation.dart `_TrackValue`), then the running value. Actual: the child as it is. Listed as a known gap (looks/gaps/layout.json: `timeline`, `track`, `alignment`). Cause: the canvas' layout gets a page's root only, not its timelines (`ScreenDocument`), and structural.ts passes the child through. The turn of E-A-a2-F14-03 can draw it once the value is there.
Needs a decision, which moment to show: A (recommended): the first keyframe, as the device's first frame, and the open timeline's moment while it is scrubbed; use-preview-scene.ts marks the node with the value (`x-studio.track`), the four builders read it. B: the last keyframe, as the implicit animations show their end. C: keep the child as it is.

## E-A-O1-04 A bar chart of several series has no key on the canvas

**Status:** fixed d7178f8e

Severity: low (canvas only). Steps: a BarChart with two series. Expected (packages/plux_charts/lib/src/charts.dart): a dot and the name of each series under the drawing, as a LineChart has on the canvas; the chart is that much higher. Actual: none. Cause: `barChart` in studio/packages/layout/src/widgets/layer2-a.ts lays out the title and the drawing only (its comment says so). Fix: the `key` of layer2-d.ts there too.
Fixed (O3, d7178f8e). Failing before the fix: "(fail) [STU-005] a chart's key > a BarChart's stands below its 220 high drawing, a dot in each series' colour before its name".

## E-A-O1-05 A sparkline is scaled from zero on the canvas, and its last value has no dot

**Status:** fixed 2c6f0e5a

Severity: low (canvas only). Expected (`SparklinePainter`): scaled from the lowest to the highest value, 3 inside its box, a flat line in the middle, a dot of radius 3 at the last value. Actual: from the lowest value or zero, 2 inside, no dot. Cause: `sparkline` in studio/packages/layout/src/paint/media.ts; `media.test.ts` pins no boxes.
Fixed (O3, 2c6f0e5a). Failing before the fix: "(fail) [WGT-021] [WGT-031] charts from their data, previews of what the device shows > a sparkline goes from its lowest to its highest value, 3 inside its box, with a dot at its last".

## E-A-O3-01 A text in a box too low for it runs on past the box on the canvas; the device cuts it

**Status:** open

Severity: low (canvas only, seen in the scene model, not in the browser). Steps: a painted page, SizedBox 120 by 30 around a Text of twelve words. Expected: the lines are cut at 30, as `RenderParagraph` cuts what does not fit unless `overflow` is `visible`. Actual: the text's item is 30 high and has no clip, so its further lines are drawn over what follows; they are outside its bounds, so a tile that holds only them leaves them out and a change can leave them behind (what is left of E-A-O1-03). Cause: `textClipsOf` in studio/packages/canvas/src/screens.ts cuts only a text whose lines do not wrap (`softWrap` false); the paragraph's `needsClipping` (layout/src/flutter/paragraph.ts) does not reach `Placed`. Fix: carry it in the text's measure (`drawnAsMeasured`, layout/src/widgets/screen.ts) and add the box's clip in `textClipsOf` when it is set.

## E-A-O3-02 A click up to 32 beside a plugin box on the app canvas hits the box

**Status:** open

Severity: low (hit index, not in the browser). Steps: a box with the soft `shadow` at (100, 100), 100 by 50; `hitPoint(150, 175)`. Expected: nothing, "its shape, without shadow" (`shapeOf`, studio/packages/canvas/src/hit.ts). Actual: the box. Cause: `shapeOf` leaves out the shadow of a device frame only; `uprightBoundsOf` (scene.ts) adds `SOFT_SHADOW_MARGIN` to a box's. The selection outline (`CanvasHost.boundsOf`) uses the same shape. Fix: the soft shadow belongs in `withShadows`, beside the shadows a widget paints.

## E-A-a2-F14-01 A line or bar chart's value axis is not drawn on the canvas

**Status:** fixed 8e78ec12

Severity: low (canvas only). Steps: place a LineChart or a BarChart. Expected (STU-005; packages/plux_charts/lib/src/painters.dart:97-190): grid lines at the ticks of `ChartAxis.fit`, each with its number left of the plot; bars 0.8 of their slot, square, from the zero line. Actual: one baseline, no numbers, bars 0.7 of their slot with round tops, a margin of 8 and 20 instead of 10 and 24 (`media.test.ts` pins "120 high, 8 above, 20 for the labels below"). Cause: `barChart` and `lineChart` in studio/packages/layout/src/paint/media.ts are an approximation; the numbers' width needs measuring in the layout. Fix: open. A failed step's label in a StatusTimeline is also not red: a component's texts have one colour each for titles and the rest (`partColors`).
FIXED (O1, 24 Dec, fix/e2e-o1): the axis, grid, numbers (in the preview's locale), labels, bars and lines as `CartesianPainter` places them, from texts the layout measures. Failing before the fix: 5 fail of 10 in data-look.test.ts ("(fail) a grid line at each tick across the plot, its number 6 left of it and on its middle"); green: 10 pass. `media.test.ts` pinned the old plot (8 above, 20 below) and now pins the runtime's. Left as it was: a failed step's label in a StatusTimeline (`partColors`), E-A-O1-04 and -05.

## E-A-a2-F14-02 A CountdownTimer shows zero on the canvas

**Status:** needs maintainer

Severity: low (canvas only; part of E-A-d2-09). Expected: the time left until its date. Actual: 00:00:00, by design ("a design-time screen has no clock", layer2-a.ts): a layout that reads the clock draws differently each time, which its tests and the worker's caches do not allow for. Options: A keep it and show a sample such as 23:59:59; B give the layout a `now` from the worker and lay the screen out again each second. Recommendation: A, or B only in the live preview.

## E-A-c2-01 Cupertino button defaults on the canvas differ from Flutter 3.47.5, and tests pin them

**Status:** fixed ff4ef6e0

- Severity: low
Steps: place a filled CupertinoButton (`color` set), size large. Expected (STU-005; cupertino/button.dart): corner radius 12 large, 40 small/medium; disabled fill `quaternarySystemFill`.
Actual: radius 8; disabled fill 0x7676801f (tertiary). Evidence: studio/packages/layout/src/paint/cupertino.test.ts pins both ("radii: [8, 8, 8, 8]", 0x7676801f). Not changed: it needs a test expectation changed.

## E-A-c2-02 a Cupertino label inside a Material screen inherits Material's letterSpacing and line height

**Status:** fixed 3192f52a

- Severity: low
Steps: a CupertinoButton with a Text of fontSize 17 in a screen that also has Material widgets. Expected (STU-005): Cupertino's text theme replaces the ambient style. Actual: canvas label is 0.5 px wider and 1 px taller than Flutter (bodyMedium's values).
Evidence: conformance diff when both stood in one scene (small: 23.16x24 against 22.66x23).

## E-A-c3-02 An AppBar's `flexibleSpace` is not laid out on the canvas

**Status:** fixed 44a4f38a

Severity: low. The scene `AppBar` builder (scene/material-scene.ts) reads leading, title, actions and bottom only. Seen in code, not reproduced. Not fixed.

## E-A-c3-03 Scaffold persistent footer has no top divider on the canvas

**Status:** fixed 3d84369c

Severity: low. Flutter draws `Border(top: Divider)` over `persistentFooterButtons` by default and applies `persistentFooterDecoration`/`Alignment`; `footerOf` (widgets/page-scaffold.ts) draws neither. Seen in code. Not fixed.

## E-A-c3-04 Fixed here: SliverAppBar had no surface, ignored toolbarHeight in its header; NavigationDrawer destinations drew no icons or labels.

**Status:** fixed (same commits as the canvas gaps of E-A-L7)

Severity: low.

## E-A-d1-01 A new data source gets a name the compiler refuses (source-1)

**Status:** fixed ef4588ab

Severity: Low. Steps: Data sources > Add data source. Expected (DAT-001, SCH-002): a valid draft. Actual: PLX-1005 '"source-1" is not a valid name' at once.
Cause: studio/apps/web/src/features/designers/data-source-overlay.tsx:322 (`source-${n}`). Test failed first: `Received: "source-2"`. Fix: first free `source<n>` (this branch).

## E-A-d1-05 Paste does nothing, silently, when the browser refuses to read the clipboard

**Status:** fixed db3de647

Severity: Low. Steps: block clipboard permission for Studio, select a widget, Ctrl+X, select Column, Ctrl+V: nothing happens, no message (the cut widget is gone until undo). Seen twice (8 cut widgets "lost").
Expected (STU-067): the paste lands or Studio says why. Cause: studio/apps/web/src/features/plugin-canvas/clipboard/board.ts:61 `board.readText()` rejects and use-clipboard.tsx `paste` does not catch. Proposed fix: (catch, show a refusal reason).

## E-A-d1-10 kvGet of a key no kvSet writes yet reports a missing field "output"

**Status:** fixed 8277e37d

Severity: Low (seen once; cause is deterministic in code)
Steps: add kvGet (key tipSeen) then setState using =steps.kvGet1.output before any kvSet of that key.
Expected (ACT-002): the problem says that no kvSet fixes the key's type.
Actual: PLX-2012 `PluxStepKvGet1 has no field "output"`; it disappears once a kvSet for the key exists.
Cause: backend/internal/compiler/kv.go:98-106 (kvOutput returns "" when the key has no stored type, so the step gets no output field).
Fix: not fixed; emit a dedicated diagnostic there (option A, recommended) or type the output as dynamic (option B).
- Failing before the fix: `want a problem that says "no kvSet of the plugin writes key \"draft\" with a known type", got … PLX-2012 PluxStepG has no field "output"`. Status: fixed, 8277e37d on fix/e2e-b2 (option A, same code PLX-2012).

## E-A-d1-14 Unapplied data source edits are lost on reload without warning

**Status:** fixed b71db57d

Severity: Low (seen twice)
Steps: import a source, "Add the imported data sources", reload the page before Apply. Actual: no source, no prompt.
Cause: the draft lives in designers/use-source-draft.ts only. Fix: not fixed; warn on unload while the draft differs.

## E-A-d2-01 Importing a GraphQL schema without operations blames the query's variables

**Status:** fixed 2fe58131

Severity: low
Steps: Data source designer, Source format GraphQL, paste a schema, leave "GraphQL operations" empty, "Read the source".
Expected (DAT-002): the message says that the operations are missing and what to type.
Actual: "PLX-1261: no read operation to bind: a source needs a query without required variables; no source is written", although the schema has such a query. Reproduced twice.
Cause: `backend/internal/importer/graphql.go:51` gives one message for "no operation given" and "no operation fits".
Fix: its own message when no document is given. Failing before the fix: `diagnostics = [schema.graphql#: warning PLX-1261 no read operation to bind: …]`.

## E-A-d2-04 Problem codes and data source kinds are cut to two letters

**Status:** fixed 68d10d8a

Severity: low (the code is what a person searches for)
Steps: Data source designer, add a REST source: the problems row says "PL…", the list says "gr…" or "re…". The same in the JSON editor, the DB schema designer, the action graph and the history. Expected (STU-062, U10): "PLX-1170", "graphql". Reproduced in two designers.
Cause: `studio/packages/ui/src/type-tag.tsx:12` fixes the tag at 24 px and truncates it; it was made for three-letter types.
Fix: 24 px is the least width. Failing before the fix: `Expected: false / Received: true` (class truncate).

## E-A-d2-05 "Add item" on a table's rows adds a text instead of a row

**Status:** fixed 5c2a4d71

Severity: low. Steps: DataTable, Properties, open Rows, "Add item" (the last one). Expected (STU-062): an empty row to add cells to. Actual: `""` is added; the page has an error until the row gets its first cell. Reproduced twice.
Cause: `studio/apps/web/src/features/panels/right-dock.tsx` `emptyItem` knows no list items. Fix: `[]` for a list. Failing before the fix: `-     [], / +     "",`.

## E-A-d2-09 The canvas draws chart keys and timelines differently from the app

**Status:** fixed c692d408

Severity: low (canvas only; the device was not checked). Steps: LineChart with two series, PieChart with three slices, StatusTimeline with bound steps. Expected (STU-040): the canvas looks like the app. Actual: the line chart's key lies on the axis labels, the pie chart's key lies on the pie and has no colour marks, the timeline has no markers; CountdownTimer shows 00:00:00 for a date in the future.
Cause: not traced; the widgets are laid out in `studio/packages/layout/src/widgets/layer2-*.ts`. Fix: open.

## E-A-f1-03 A page's own data sources have no form

**Status:** needs maintainer

Severity: Low. Steps: a page document with `dataSources`; open the data source designer.
Expected (STU-063): the same form for a page's sources. Actual: the designer edits the plugin's sources only, so a source that reads the page's `params.*` is written in the page's JSON.
Cause: studio/apps/web/src/features/designers/data-source-overlay.tsx reads and writes plugin.json only.
Fix: open; the form takes its document from the caller, for plugin and page.
Not fixed (F12): it needs a design, not a parameter. The designer's draft (`use-source-draft.ts`) is the plugin document, with the app's variables beside it. A page's source writes up to three documents: the page (`dataSources`, and its events under the page's own `triggers.dataSources`), the plugin (`capabilities.networkDomains`, imported `types`) and the app (variables). The compiler's findings come from `checkPlugin`, which takes a manifest only; a page's come from `validatePage`.
Option A: one designer for all sources: its list has a heading per document (the plugin, then each page), Add asks where, and the draft holds the plugin and the touched pages, applied as one undo step. One place for every source; the draft, the discard guard and Apply change to any number of documents.
Option B: the page's Data section opens the same designer for that page: the draft is the page, and new domains and imported types go to the plugin beside it, as the variables go to the app today. The list, the form and Apply stay as they are; a page's sources are reached from the page only, and the plugin's designer names the pages that have their own.
Recommendation: B, because it extends what the draft already does and shows the source where `params.*` can be read; its cost is that no list shows every source of a plugin.

## E-A-f1-04 The Problems test of a finding's link depends on the machine's load (test only)

**Status:** fixed c4470768

Severity: Low (no person sees it). Steps: four copies of studio/apps/web/src/features/problems/problems.test.tsx at once.
Expected (STU-062, PC-34): passes in any order. Actual: `Expected ["home/hello"], Received []` in 9 of 12 runs at d0e0b91b, before the data source forms, and in most runs after them.
Cause: the stub's `load` found problems in the page and its `validatePage` found none; `usePageChecks` puts the page's check in place of the load's findings 300 ms later, so the links left the list, correctly.
Fix: the test commit for this finding. Not fixed: the file's first test ("loads app.json…") can still pass its 5 s wait for the console when the machine is overloaded (1 of 8 runs after the fix, load about 30). Its time is the same with and without the forms (4 runs each, alternating: 2.1–3.2 s with, 2.5–3.6 s without).
Fix of the rest: `c4470768`: the lazy canvas page's modules load before the first test waits. First test 4.9 and 5.1 s before, 4.1 and 4.2 s after; eight runs, four at a time, none failed.

The first Problems test still renders the whole canvas page inside its five-second wait (about 1.5 to 2 s of rendering at load 20); only the modules' loading (0.7 to 0.9 s) was taken out of it.

## E-A-f1-05 A page file not named after its key loses its error in Studio

**Status:** fixed f3541615

Severity: Low (the server refuses such a file on save, so only a project that got it another way shows it). Steps, with the real validator: schema/testdata/documents/data, change `key` of plugins/shop/pages/tasks.page.json to "other". The load reports PLX-1020 at /key; the page's own check reports nothing.
Expected (SCH-006, SCH-040): the error stays in the Problems list. Actual (from both results and the merge rule, not seen in a browser): it leaves the list when the page's check answers.
Cause: `mergedProblems` (studio/apps/web/src/features/problems/use-page-checks.ts:29) drops every load finding of a checked page, and `ValidatePage` does not check the file's name, as `ValidateDocument` does for other kinds (backend/internal/compiler/validate.go).
Fix: open; the name check in `ValidatePage`, with a Go test. Not done here: outside E-A-d1-02.
- Failing before the fix: `page: want PLX-1020 at plugins/loans/pages/calculator.page.json#/key, got` nothing. Status: fixed, f3541615 on fix/e2e-b2 in `ValidatePage`; Studio shows it once its validator module is built again.

## E-A-f3-02 A tab on a page with required parameters compiles without a finding

**Status:** fixed ad25cd57

- **Severity**: minor. Not fixed: `backend/` is outside this brief.
- **Steps**: in the starter app, add a shell whose tab has `initialRoute: "place"` (page `place` requires `name`), or
  pick it in App navigation; validate.
- **Expected**: a finding at `/navigation/shells/0/tabs/<n>/initialRoute`, as a tab passes no parameters.
- **Actual**: no finding (real wasm validator). By reading, not seen on a device: the runtime opens the tab with no
  parameters (`packages/plux_flutter/lib/src/navigation/shell.dart:213`, `.spec(t.initialRoute ?? '', const {})`), so
  the entry would be refused with PLX-4101. `/navigation/notFound` is checked for existence only too.
- **Cause**: `backend/internal/compiler/navigation.go` `resolveNavigation` checks only that the route exists.
- The new form puts pages without parameters first when it makes a tab, but a person can still pick such a page.

## E-A-f4-01 The empty value of a date, colour, asset, route or money field does not compile

**Status:** fixed b2b4e5d6

- **Severity**: minor. Not fixed (decimal is, in 8f2d138a: it starts at "0").
- **Steps**: declare a type with a field of type `asset` (or `date`, `color`, `money`); give a state entry or a data source that type; leave the default or mock as Studio made it, or fill the asset in.
- **Expected**: the untouched value compiles, or the form says what is missing; an asset is picked from the app's assets (SCH-010).
- **Actual**: `emptyOf` writes "" for date, dateTime, color, asset and route, 0 for duration and null for money, and the form offers a plain text field for an asset, whose text is never valid. The findings of the designer show the refusal.
- **Cause**: `studio/apps/web/src/features/designers/source-types.ts` (`TEXTS`, `emptyOf`) against `backend/internal/compiler/values.go:94-109` (an asset is `{"$asset": id}`, null needs a nullable type). Read in the code; only the asset and money cases are certain from the lines read, the others were not compiled.

## E-A-f4-02 A flow can be deleted before Studio knows whether another plugin calls it

**Status:** fixed 0ec39aa7

- **Severity**: minor. Not fixed. Read in the code, not reproduced.
- **Steps**: open a plugin of a large app and press Delete on a flow before the app's other documents are loaded.
- **Expected**: STU-072: refused while a `callFlow` of another plugin names it.
- **Actual**: `checkFlowDelete` sees the open plugin only and offers the delete.
- **Cause**: `studio/apps/web/src/features/action-graph/flows-section.tsx`: Rename and Delete depend on `canEdit` only, not on `appDocuments !== undefined`. The new types list waits (`known` in `features/types/types-section.tsx`).

## E-A-f4-03 A form field and a database column do not offer the declared types

**Status:** fixed 48231309

- **Severity**: minor. Not fixed: not among the pickers in scope.
- **Steps**: declare an enum; Page > Forms > a field's type, or DB schema > a column's type.
- **Expected**: the enum is offered (SCH-010; the compiler takes it, `forms.go:108`).
- **Actual**: the form field has a fixed list of six types (`panels/forms-model.ts:47`), the column a text field without suggestions (`designers/db-schema-overlay.tsx:277`).
- **Flow output**: Studio has no field for a flow's `output` at all; New flow > Page guard sets it. Where-used and rename do cover it.
- **Red**: `Unable to find role="option" and name "Priority?"`; column: `Expected ["Priority", "string", "int"], Received []`. **Status**: fixed, 48231309 on fix/e2e-b2 (form fields and columns). Open: the flow's `output` still has no field.

## E-A-f4-04 The JSON editor and the Rust editor close with unapplied text without asking

**Status:** fixed 0cfc2dda

- **Severity**: minor. Not fixed. Read in the code, not reproduced.
- **Steps**: open the JSON editor (or a function's Rust editor), type a change that is not applied yet, close the overlay or leave the page.
- **Expected**: the question the designers ask since b71db57d.
- **Actual**: neither overlay registers a guard, so nothing would ask.
- **Cause**: `json-editor-overlay.tsx` and `rust-editor-overlay.tsx` do not use `useDiscardGuard`.

## E-A-f4-05 The wheel zoom test of the plugin canvas fails on a busy machine

**Status:** fixed 39b8457b

- **Severity**: minor (test only). Not fixed; not caused by this branch.
- **Steps**: `plugin-canvas.test.tsx -t "Ctrl.wheel zooms"`, alone, at a load average of about 20.
- **Expected**: passes, as it does in a run of the whole file (17 pass).
- **Actual**: `expect(received).toBeGreaterThan(expected)`, received 0: 3 of 4 runs on 8f2d138a and 3 of 4 on the base 2a8e7090 (the fourth run printed no summary in both).
- **Cause**: likely the 1 s default of `waitFor` for the first view, which a cold first render exceeds; not confirmed.

## E-A-p2-03 A negative duration can be typed

**Status:** fixed bf2604d2

Severity: low. Steps: Tooltip > waitDuration > -3. Expected (STU-062): refused by the field. Actual: written; "-3 is not a duration". Cause: no lower bound on durations. Fix: clamp at 0.

## E-A-p2-08 A closed set of words is a free text field

**Status:** fixed f2cf335e

Severity: low. Steps: SignaturePad > format. Expected (STU-062): a choice. Actual: any text; "does not match ^(svg|png)$". Fix: choices from the pattern.

## E-A-w1-01 The image picker offers Studio's screen thumbnails as app images

**Status:** fixed f43be54a

- Severity: minor. Steps: select a ProductCard, press Image > App images. Expected (AST-002, STU-134): only the app's uploaded images, as in the Assets tab. Actual: the screen thumbnails are listed beside them.
- Cause: `studio/apps/web/src/features/plugin-canvas/screen-images.ts` `useAppImages` did not filter `isGenerated` (`panels/assets-tab.tsx:193`). Test first: "Export named 'pickableImages' not found". Fix: committed.

## E-A-w1-08 Changing a state entry's type keeps the old default

**Status:** fixed b2b4e5d6

Severity: minor. Steps: State designer, entry of type map (default {}), change Type to money. Expected: the default follows the type or is flagged in the designer (SCH-012 typed state). Actual: {} is kept; publish check says PLX-1117 "not a money". Cause: not traced. Fix: not made when written.

## E-A-w1-10 Writing a checkbox's new value to a bool entry needs "event ?? false"

**Status:** needs maintainer

Severity: minor. Steps: CheckboxListTile (tristate off) onChanged > setState a bool entry, value PXL "event". Expected: accepted. Actual: PLX-1106 "expected bool, the expression is bool?"; "event ?? false" passes. SwitchListTile and Slider accept "event". Cause: payload typed nullable regardless of tristate (not traced to a line). Fix: not made when written.

## E-A-w2-05 The example in "Visible when" does not compile

**Status:** fixed 0864eb11

Severity: low. Steps: select a widget, Conditions; the empty field says "Always (e.g. page.items.isNotEmpty)"; type an expression of that form. Expected (PXL-007): the example works. Actual: `PLX-2002 a string has no fields` (`plugin.query.isNotEmpty`). PXL has `isEmpty(x)`; the canvas's own evaluator (`plugin-canvas/conditions.ts:78`) also accepts the invalid form, so the canvas looks right and publish is refused. Cause: `studio/apps/web/src/features/panels/condition-panel.messages.ts:21`. Fix: the text becomes `!isEmpty(page.items)` in en, de and ar; `emptiness()` reads the function form.
- Failing before the fix: `Expected "Always (e.g. !isEmpty(page.items))", Received "Always (e.g. page.items.isNotEmpty)"`. Status: fixed, 0864eb11 on fix/e2e-b2.

## E-A-w2-06 A text state's default typed as text is refused or becomes a number

**Status:** fixed f3efb5da

Severity: low. Steps: State designer, entry of type string, Default: `hot` gives "not JSON" and keeps the old default; `3.20` is stored as the number 3.2 (`PLX-1117 3.2 is not a string`). Expected (STA-002): for a string entry, the text as typed. Cause: `studio/apps/web/src/features/state-designer/state-model.ts` `parseDefault` does not know the type. Fix: for `string` and `string?`, text that is not a JSON string or null is the value itself.
- Failing before the fix: `Expected {"value": "hot"}, Received undefined`. Status: fixed, f3efb5da on fix/e2e-b2 (string, decimal, date, dateTime and color; the State tab too).

## E-A-w2-07 "Filter properties" finds no condition or motion field

**Status:** fixed e13aeb8c

Severity: low. Steps: select a widget, type `visible` (or `enter`) in Filter properties. Expected (STU-062): "Visible when". Actual: "No property matches.". The Conditions and Motion sections are left out of the filter (`studio/apps/web/src/features/panels/right-dock.tsx`). Proposed fix:
- Failing before the fix: `Unable to find role="textbox" and name "Visible when"`. Status: fixed, e13aeb8c on fix/e2e-b2.

## E-A-w2-08 A back or close button is reported as unnamed

**Status:** fixed add99956, df00f2f7

Severity: low (a warning in the standard profile, an error that blocks publish in strict and maximum). Steps: put a BackButton in an app bar. Expected (A11Y-002): no finding, as Flutter names the button itself ("Back", "Close", in the app's language). Actual: `PLX-1401 BackButton has no semantics label and no text to announce`. Cause: `backend/internal/compiler/policy.go` `accessibleName` looks only at props, slots and semantics. Fix: `selfNamed`. Failing before the fix: `BackButton: 1 PLX-1401, want 0`.

## E-A-w2-11 The labels of a CupertinoSlidingSegmentedControl wrap on the canvas

**Status:** fixed 679f584e, fe0bcdd9

Severity: low. Steps: a control with the segments "Haircuts" and "Shaves", or "Light", "Dark", "Auto". Expected (STU-005): one line each, as on the device. Actual: "Haircut/s" and "Dar/k", also in Arabic. A layout test gives one line (height 19) and a width of 52.6 for "Haircuts", so the layout is right for the font it measures and the painted text is wider than the measured one. Cause: not found (paint, not `packages/layout/src/flutter/cupertino-sliding.ts`). Fix: not made when written.

## E-A-w2-14 The palette fills the neighbour of a full slot without a word

**Status:** fixed 92ca50bc

Severity: low. Steps: a new SliverList or PageView (it starts with a ListTile in `item`); choose the row `item` in Layers; click Card in the palette. Expected: a refusal, or the new widget replaces the starter (requirement ID not looked up). Actual: the Card lands in `empty`, and its texts fail with `"item" is not available here PLX-2003`. Seen on build 4205dd22, before 395eaf6f; not tried again with that fix. Open.
- Failing before the fix: `Unable to find an element with the text: /› title is full/`. Status: fixed, 92ca50bc on fix/e2e-b2: a palette click with a full slot's row chosen inserts nothing and names the slot. A click with the widget itself selected still takes its next empty slot, as the guide says.

## E-A-x1-04 The invokeFunction step has no field for its function when the app has none, and says nothing

**Status:** fixed 492ab685

- Severity: low (follows E-B3-01: Studio cannot create a function, so most apps have none).
- Steps: action graph › add invokeFunction in an app without functions: inputs show only `input`; Problems says `action invokeFunction needs input "function"`.
- Expected: STU-065: a required input has a control, or the step says that no function exists and how to make one.
- Actual: no control for `function`; the graph cannot be made valid.
- Cause: the function comes only from the `function:<name>` catalogue entries (studio/apps/web/src/features/action-graph/graph-model.ts `entryOf`).
- Fix: open.
- Failing before the fix: `Unable to find an element with the role "combobox" and name /^function/`. Status: fixed, 492ab685 on fix/e2e-b2: the step lists the functions the plugin may call; without one, the step and the catalogue say how to get one.

## E-A-x5-02 A page cannot send an event to other pages, and nothing can listen to one (design gap, not a defect)

**Status:** needs maintainer

Severity: low (question for the maintainer).
Steps: e2e-a2-flows, page button > Editors > Action graph > add `emitEvent`: the event list is empty and disabled ("No event is declared here ... only its own widgets can send them"). Look for a listener: a page offers onInit/onEnter/onResume/onLeave/onDispose; the app's handlers offer onAppResume, onAppPause, onPushOpened, onError, host events (sent by the host app) and data-source events.
Expected (SCH-030, ACT-002): as built. `emitEvent` belongs to components; a page or flow using it is refused (`backend/internal/compiler/flows.go:105`). No requirement asks for page-to-page events.
Actual: "a button tells the other screens, the home page reacts" cannot be built with an event. The nearest route is a plugin or app state entry with a state watcher.
Note: Studio still offers the `emitEvent` tile in a page's graph, where it can never be valid. Hiding it or saying why on the tile would avoid the dead end.

## E-A1-04 The canvas does not draw the buttons of a RatingBar and a QuantityStepper as the device does

**Status:** fixed e163575a

- Severity: low (STU-005: the canvas shows what the device shows)
- Steps: drag a RatingBar and a QuantityStepper onto a screen; compare the canvas with the device.
- Expected: tappable stars 48 px apart and the stepper's round buttons, as on the device.
- Actual: the canvas draws small stars close together and no round buttons.
- Fix: open (canvas look family "commerce", with E-A-L7).

## E-A3-01 App canvas dialogs style Cancel as the primary action

**Status:** fixed 5391848d

Severity: low (UX). Steps: app canvas, New plugin (same in plugin settings, frame, position, import-rename dialogs): Cancel and Save are both filled primary buttons.
Expected: Cancel secondary, as in CreateDialog (STU-034 dialogs). Actual: two primary buttons.
Evidence: studio/apps/web/src/features/app-canvas/plugin-dialogs.tsx (`<Button onClick={props.close}>`), box-list.tsx, frame-tools.tsx, plugin-transfer.tsx.
Fix: fix(studio) "app canvas dialogs style Cancel as a secondary button" (first-plugin.test.tsx). Note: these tests need a longer findBy timeout when the machine is loaded.

## E-A3-04 `plux codegen` names its component class like the plux_components package's class

**Status:** needs maintainer

Severity: low-medium. Steps: a host app using `plux_components` imports `lib/plux/plux.g.dart` of an app with an exported component in the file that writes `widgetPackages: const [PluxComponents()]`.
Expected: generated names do not clash with a first-party package (HST-030, HST-031). Actual (from code, compile not run): both declare `PluxComponents`: ambiguous import.
Evidence: backend/internal/codegen/codegen.go:383 `abstract final class PluxComponents`; packages/plux_components/lib/src/package.dart:38 `final class PluxComponents implements PluxWidgetPackage`.
Needs maintainer: the generated API is used by hosts (apps/starter `PluxComponents.counterBadge`). A: document `import ... as` / `hide`. B: rename the generated class (e.g. `PluxExports`), changing starter. Recommendation: B before 0.0.1.

## E-B-x6-04 Installation > Storage says database and object store, shows only the database

**Status:** fixed ba7a339a

Severity: low.
Steps: open /installation/storage.
Expected: STU-116 "storage"; the page's caption "How much space the database and the object store use."
Actual: one row, database 58.9 MiB. No object-store row (the database lists 9,644 blobs, 28.5 MB).
Cause: backend/internal/api/installation.go, GetInstallationStorage returns only the "database" area.
Caption fixed. Failing before the fix: "Unable to find an element with the text: /The object store, where uploaded files are kept, is not measured/".
Open, object store size: A) the server adds a second StorageArea named after the bucket (the message already allows it, so no proto change; e.g. sum of the recorded blob sizes, which is what the database lists, not what the bucket holds); B) keep the caption. Recommendation: A, as its own change, since STU-116 says "storage".

## E-B-x6-05 Segments and Feature flags: a refused save says only "The action failed. Nothing was changed."

**Status:** fixed b0c8d0f2

Severity: low-medium.
Steps: Experiments > Segments: save a segment with a key that exists already. Feature flags: save a flag with key "a3-new-checkout".
Expected: the server's reason is shown, as the Administration pages do (error-handling.md: code and reason).
Actual: the generic sentence only. The server said "PLX-1030: segments/a3-beta.segment.json already exists..." and "PLX-1005: ... is not a flag key: a lowerCamelCase name". The flag form states no key rule, while the segment form next to it asks for lower case and hyphens.
Cause: flags-page.tsx:354 and segments-page.tsx:241 render m.actionFailed and drop the error.
Fixed (b0c8d0f2, fix/e2e-o2). Failing before the fix: "Unable to find an element with the text: The action failed. Nothing was changed. PLX-1005: ..." and the same with PLX-1030. Not done: the flag form still states no key rule.

## E-B-x6-06 New experiment: a bad key is reported only on the last of six steps

**Status:** fixed fcc06319

Severity: low.
Steps: New experiment (from "Experiment on data" in a plugin), key "a3-headline", press Next five times.
Expected: STU-103; the key is checked on the step where it is typed.
Actual: Next works on every step; on Schedule "An experiment key starts with a lower-case letter and has only letters and digits." and Create is disabled. Opened from the Experiments page, the "Subject of the experiment" field is an empty free text with no hint that it expects page:<uuid> or prop:<uuid>/<name> (seen once; format from experiments.schema.ts:69-78).
Cause: new-experiment-page.tsx: Next is not gated on the step's problems (experiments.schema.ts:270 "key").
Fixed (fcc06319, fix/e2e-o2) for the key. Failing before the fix: "Unable to find an element with the text: An experiment key starts with a lower-case letter ...". Not done: the subject field still has no hint about page:<uuid> or prop:<uuid>/<name>.

## E-B1-06 Licence and retention pages show stored values instead of words

**Status:** fixed efff352c

- Severity: low. Not fixed. Without a licence: State "absent", Expires "Never" (seen as two people). Retention: rollups "0" days, which means kept without limit, and raw class names such as `audit_production`.
- Fix: `efff352c`. Failing before the fix: `Unable to find an element with the text: No licence`; green 5 of 5 (O29, O30).

## E-B1-08 The page that accepts an invitation says little

**Status:** fixed c4470768

- Severity: low. Not fixed. It names neither the organisation nor the email address, shows the password rule only after a failed try, and gives no confirmation before the sign-in page.
- Fix: `c4470768` (rule, explanation, confirmation with the address). Failing before the fix: `Unable to find an element with the text: /sign in with that password …/`; green 2 of 2. Naming the organisation: see f13.md.

Severity: low. The page now shows the rule at once and says, once accepted, which address to sign in with. It still names neither the organisation nor the address before that: no RPC reads an invitation without accepting it.
- A: a read-only RPC (`GetInvitation`: organisation name, address, expiry) for whoever holds the token, rate-limited like `AcceptInvitation`. Needs `proto/` and a security look: a leaked link would then name a person and an organisation without being used.
- B: leave it. The administrator sends the link themselves, and the page names the address after acceptance.
Recommendation: B until invitations are sent by mail; then A.

## E-B2-01 `plux <command> -h` prints its usage on standard error

**Status:** fixed 2d55bc29, 6b4a55e4

Severity: low. Steps: `plux release list -h | less`. Expected: the usage asked for is the answer: standard output, exit 0, as `plux help <command>` (CLI-*, docs/reference/cli.md). Actual: empty pipe; usage on stderr. Failing before the fix: `help_test.go:44: plux whoami -h: the usage is not on standard output alone`. Fix: 2d55bc29.

## E-B2-02 `plux version -h` is a usage error

**Status:** fixed 2d55bc29

Severity: low. Steps: `plux version -h`. Actual: exit 2 and the usage of the whole CLI. Failing before the fix: `help_test.go:41: plux version -h: exit 2, output "Usage: plux <command> [flags]"`. Fix: 2d55bc29.

## E-B2-07 A release's changelog is raw English ("added page main home") in every language

**Status:** fixed e1cd2284

Severity: low (REL-081, STU i18n). Fix: e1cd2284.

## E-B2-10 `/releases/abc` crashes; a release that does not exist says "The server did not answer as expected"

**Status:** fixed e1cd2284

Severity: low. Cause: `BigInt(param)`; PLX-8031 not told apart. Fix: e1cd2284.

## E-B2-11 "Filter properties" does not find nested fields

**Status:** fixed 1f8b1d46

Severity: low. Steps: select a TextField > Properties > type "label" in the filter. Expected: the label field. Actual: nothing; only top-level prop names match (`panels/right-dock.tsx:1192`), so "label" and "hint" (`decoration.labelText`) are found only by typing "decoration". Not fixed.

Severity: low. Steps: TextField > filter "label text". Expected (STU-061): the decoration field. Actual: nothing. Fix: field names are matched; the row opens.

## E-B2-16 The CLI reference lacks 22 commands, and two guides use http for the local server

**Status:** fixed ad525cec

Severity: low. Steps: compare `plux --help` with docs/reference/cli.md; follow docs/guides/first-release.md step 4 on the compose stack. Expected: every command documented (CLI-003); the address works. Actual: no row for l10n, golden, render-worker, release report, rollout, control, flags, experiment, policies, approvals, breakglass, freeze, compliance, sessions, tokens, notifications, webhooks, analytics, dsr, audit, search, git; `http://localhost:8080` answers 400 because the stack serves TLS. Fixed (docs only).

## E-B2-18 A function call can fail when `gateway.userTokenBytes` is raised

**Status:** needs maintainer

Severity: low, by code reading only (not reproduced). `gateway.userTokenBytes` goes up to 64 KiB, but `function/grant.go:173 maxUserClaims` is a fixed 16 KiB and `:175 maxGrantSize` 32 KiB, so a person whose identity provider sends more claims would pass the gateway and then fail every server function with an untyped error (`grant.go:135`). LIM-001. Needs maintainer. A: cap `gateway.userTokenBytes` at what a grant can carry. B: derive the grant's bound from the limit. Recommendation: B.

## E-B2-19 Small points seen on the way, not fixed (low, each seen once)

**Status:** fixed c4470768

Severity: low.
- The rollout form asks for the health gate in "basis points" with "0: off"; the Target step lists environments alphabetically, not in promotion order.
- "Audit record 599" on a request and "opened in Approvals" after a held promotion are plain text, not links.
- `plux release list -h` prints flags of the other release commands (-break-glass, -format, -kind, -notes, -wait).
- `plux publish` in a folder without a project says "PLX-1002: the import holds no documents" without naming the folder.
Fix: help flags `c4470768`, folder without documents `c4470768`, health gate in percent `c4470768`, link to Approvals `c4470768`. Left: environment order, audit record link (f13.md).

Severity: low.
- The Target step lists environments by key, not in promotion order. An environment stores no order (`proto/plux/v1/app.proto`: key, name, `production`). A: a position on the environment (`proto/`, a migration). B: Studio puts `development` first and `production` environments last. Recommendation: B, unless teams chain custom environments.
- "Audit record 599" on a request stays plain text: the audit log filters by time, person, action and resource, not by sequence, so no address shows that record. A: a sequence filter in the audit log and its address, then the link. B: leave the number. Recommendation: A, with the next change to the audit log. The comment on `AuditRecords` in `features/approvals/evidence.tsx` says that the log searches by sequence; it does not.

## E-B3-04 Analytics overview lists apps by UUID, and every app of the organisation on one app's page

**Status:** fixed 1c0f3caa

Severity: low. Steps: app > Analytics. Actual: the table's App column shows `01a29d07-38a0-...`. Evidence: `features/analytics/pages.tsx` `cells: [a.appId, ...]`. Fix: `1c0f3caa`.

## E-B3-06 The device page leaves out the key storage the guide promises

**Status:** fixed ecf83bb1

Severity: low. Steps: Devices > open one. Expected: guide security-and-admin.md "Open one for its key storage". Actual: no key storage, installed release or time of revocation, though the API returns all three. Evidence: `features/security/device-page.tsx`. Fix: open. Also here: the revoke dialog is titled "Break-glass justification" (`components/dialogs/dialogs.messages.ts`).
Fix: `ecf83bb1`. Failing before the fix: `Unable to find an element with the text: Key storage`, `Unable to find role="dialog" and name "Revoke device"`; green 26 of 26.

## E-B3-10 Small wrong or internal texts in Functions and Security

**Status:** fixed c4470768

Severity: low. (a) The version column of a function's Versions and Logs tables and of its Dependencies is headed "Latest version" (`functions.colVersion` is reused). (b) Security > Capability grants says "What plugins of this app may do (SEC-080)."; a requirement ID means nothing to a developer. Fix: (b) `3358652a`; (a) open.
Fix (a): `c4470768`. Failing before the fix: `Expected to contain: "Version", Received: [ "Latest version", … ]`; green 13 of 13.

## E-B3-12 (dropped) A response over the size limit on the streaming route

**Status:** not confirmed, withdrawn

Severity: low.
Not a bug. Repeated on 22 Dec with a client that keeps the read error: after 8 MiB the connection ends with `unexpected EOF` (HTTP/1.1, chunked), so no client takes the body as whole. My first client ignored that error. The status is 200 because it was sent before the limit was reached.

## E-B4-06 At the plugin limit Studio does not say why, and limits in time are called a count

**Status:** fixed 763f4340

Severity: low. Steps: limit `app.plugins` of the app to 2 (it has 2); New plugin, a name, Save. Actual: the server answers PLX-1320, and the open dialog says nothing. Administration, Limits and usage: `action.runTimeout 120000 count`.
Fix: 763f4340. Failing before the fix: `tenancy_integration_test.go:544: the unit of action.runTimeout = "count", want "milliseconds"`; the dialog test in `first-plugin.test.tsx`. The app's limit was put back to 200.

## E-B4-07 Environments and secrets opens on another app than the one in use (not fixed)

**Status:** fixed 8dcb2697

Severity: low. Steps: work in e2e-b4-harbour; Administration, Environments and secrets. Actual: the page shows the first app of the organisation (demo), and falls back to it after a reload, while the sidebar still names e2e-b4-harbour; a secret is easily set in the wrong app. Cause: `environments-page.tsx`, `chosenApp ?? apps[0]`, not kept in the URL. Proposed: keep app and environment in the search parameters.
Fix: `8dcb2697`. Failing before the fix: `Expected to contain: "Harbour", Received: "Demo"`; green 36 of 36.

## E-B4-08 A confidential release cannot be asked for in Studio (not fixed)

**Status:** needs maintainer

Severity: low (gap). There is no per-plugin mark: confidentiality is per environment (`confidentialBundles`) and per release (`CreateRelease.confidential`), as docs/guides/confidential-bundles.md says. Studio offers neither the setting nor the flag. Asked through the API while the setting is off: PLX-8033, as documented. Needs maintainer: is a Studio switch wanted, and in which phase?
