<!--
SPDX-FileCopyrightText: 2026 Plux contributors
SPDX-License-Identifier: Apache-2.0
-->

# 0119. Pages build again only for what they read; shells build tabs when shown; first icons load with the release

- **Status:** Accepted (maintainer, 2026-12-09: option A on decisions 1–3 and on each Dev app
  item; decision 4, option A, on 2026-12-08). All are implemented. Every `plux_flutter` test directory
  passed on the merged branch before the acceptance.
- **Date:** 2026-12-08
- **Requirements:** `RT-011`, `RT-012`, `NFR-002`, `NFR-003`, `NFR-004`, `NFR-008`, `THM-005`,
  `NAV-005`, `DEV-001`, `L-6` (spec §6.7)
- **Clarifies:** [ADR-0031](0031-rendering-model.md) ("rebuilding only what changed"),
  [ADR-0040](0040-navigation-delegate-and-router-adapters.md) (the default shell),
  [ADR-0032](0032-design-tokens-to-material-and-cupertino.md) § Icons

## Context and problem

The maintainer reported that Apply Register, run in the Plux Dev app on a Galaxy A34 (the spec's
mid-tier class, §30.1; 120 Hz, an 8.3 ms frame budget), lags on every page open, tab switch, button
ripple and keyboard show or hide, scrolls unevenly, and draws its icons late, also offline.

Measured with the VM-service timeline, without screenshots (method and raw numbers in the hand-off
note, `docs/WORKLOG.md`):

- The APK on the phone was a **debug** build (JIT, asserts): every UI frame cost about 5–6× a
  profile build's. Debug mode does not explain the lag: a **profile** build of the same code still
  took 42–63 ms of UI thread per tab switch, 47–61 ms per keyboard show or hide and 59–88 ms per page
  open — `NFR-003` (≤ 8 ms for 300 nodes) and `NFR-002` missed on every interaction.
- Per-widget build counts showed why: **every node of every page in the shell was built again** on
  each of those events — about 355 `PluxNode` builds per keyboard event on Home, 10 page builds per
  keyboard cycle across the four tabs. ADR-0031 promises the opposite ("rebuilding only what
  changed"); the node-level `select` subscriptions of `RT-012` worked, but the page root above them
  rebuilt everything:
  1. the page root read the whole `MediaQuery`, so each frame of the keyboard's inset animation
     rebuilt it (the shell did too);
  2. each page build made a new `RenderScope`, the object every node depends on;
  3. a rebuilt route — `Navigator.didUpdateWidget` calls `ModalRoute.changedExternalState`, which
     builds every route's page again; the shell's `setState` on a tab switch does it — and a push or
     pop above the page (`ModalRoute.of`) rebuilt the page;
  4. the theme memos compared `Theme.of` results by identity, but `Theme.of` returns a localized
     copy from a FIFO cache of five entries; with more themes alive (the host's, the shell's, each
     page's) the same theme came back as a new object, so the shell and every page resolved their
     themes from tokens again on each shell build.
- The default shell built **every tab's page when it opened** (an `IndexedStack` of eager
  `Navigator`s): four pages in the first frames (31, 66, 94 and 51 ms), against `RT-011`'s
  "a page builds only the nodes reachable in the current frame". `plux_go_router`'s
  `StatefulShellRoute.indexedStack` builds its branches lazily, so the two shells differed.
- An icon font started loading only when the first icon built, then waited behind those frames: the
  tab bar's icons were built at 102 ms and drawn at 436 ms after the tap; Home's icons appeared
  230 ms after Home's first frame.
- Each data-source change still `setState`s the whole page (ADR-0048's `DataScope` listener), so
  every source that loads after a page opens builds all of its nodes once more (367 nodes, 47 ms on
  Home in the profile build). After decisions 1–3 these are the heaviest frames left. They are 17–21 ms
  per change on Home. They also cause the hiccups left in scrolling: a pull to refresh (`refreshData`)
  rebuilds Home twice, once for loading and once for the result.
- In the Dev app (not the runtime): the status pill's `BackdropFilter` blur costs about 0.7 ms of
  raster per frame in which anything moves (scroll raster p50 3.3 ms with it, 2.5–2.8 ms without, in
  an experiment build), and for the first ~20 s after an app opens every frame took ~9.2 ms of raster
  with it (70–80 % of frames over the 120 Hz budget) against 2.6 ms without it.

Memory mapping (`SEC-052`, ADR-0030) is not involved: sections are read in place, and no mapping,
section check or asset hash appeared on the UI thread in any trace.

## Decision drivers

- `NFR-002`, `NFR-003`, `NFR-004` on the mid-tier device, in profile and release builds alike.
- ADR-0031's promise, made structural: a node builds for what it reads, nothing else.
- No change to what a page shows, to verification (`SEC-052`), or to the bundle format.
- Bounded memory with many plugins (`NFR-008`).
- The same behaviour from the default shell and the router adapters (ADR-0040).

## Considered options

For decisions 1–3 the alternative was to keep the behaviour and tune node builds; it was rejected
because the cost is the number of builds, not their unit cost. Decision 4's options are below.

## Decision

### 1. A page builds again only when what it reads changes (implemented)

- The page root and the shell read only the `MediaQuery` aspects they use: width, text scaler,
  reduce motion, bold text, high contrast, accessible navigation, platform brightness.
- A page keeps the inputs of its last build (`_PageInputs`: environment, live control, locale state
  and locale, host theme, those aspects, the text direction, its route). The live
  control is one of them because flags and experiments are read when a node builds: a page that kept
  its widget through a new control document would show the old values (`ABT-006`). A build with the same
  inputs returns the very widget it built, so Flutter stops at the page and no node builds; a node
  still rebuilds through its own `select` subscriptions.
- Host themes compare by identity, then by value (`ThemeData.==`).
- A node that builds again returns the very widgets it returned for its children before
  (`RenderScope.nodeWidgets`, by node index), so a child builds again only for what it reads itself,
  or when its scope changes. Before this, a node that rebuilt for a state or data change made new
  child widgets, and its whole subtree built again. On Apply Register's home a data load still built
  146 and 193 nodes after decision 4.

### 2. A shell builds a tab's page when the tab is first shown (implemented)

The default `PluxShell` builds a tab's `Navigator` the first time the tab is selected and keeps it,
as `StatefulShellRoute.indexedStack` does. A tab's page, and its lifecycle triggers, start when the
tab is first shown, not when the shell opens. `docs/reference/navigation.md` §9 says so.

### 3. The icon fonts of a start's first bundles load with the release (implemented)

When a release becomes active, the runtime starts loading the icon fonts of the app bundle, the entry
route's plugin and each shell tab's initial plugin (`PluxRenderer.preloadIconFonts`), after checking
any asset-index section above 64 KiB off the UI isolate as a page does. Other plugins' fonts still
load on first use, so a release with many plugins does not hold every font (`NFR-008`). Each font's
load is a `plux.iconFont.load` timeline task, beside ADR-0031's `plux.page.build` (`RT-015`).

### 4. Nodes subscribe to the data sources they read (option A, maintainer 2026-12-08; implemented)

Options:

- **A. Per-source subscriptions (recommended).** A node records the sources it reads — the
  `data.<source>` paths of its bindings' read sets (`Program.reads`, already computed by the
  compiler) and the sources its builder asks for through `NodeContext.dataSource` — and watches one
  provider per source controller (`dataSourceRevisionProvider(controller)`, auto-disposed), as it
  watches page state with `select`. A binding that reads the whole `data` root, or a source by a
  computed name, watches all the page's sources. The page no longer rebuilds on a data change. Cost:
  an audit of the builders that read data outside those two paths (motion nodes, database item reuse,
  DB-006), and tests that a load rebuilds only the nodes that show the source.
  As built: `NodeContext.dataSource(name)` records `data.<name>` among the node's reads; the node's
  `subscribe` watches `dataSourceRevisionProvider(controller)` for each source it read (every source
  for a whole-root read); the page no longer listens to its `DataScope`. Computed state entries cannot
  read `data` (their roots are the scopes, `user`, `params`/`props` and the `use` roots), so no
  dependency hides behind page state. Items of a list are built in a new scope when their list
  rebuilds, as before; database items keep DB-006's reuse.
- **B. Keep the page-wide rebuild.** No risk; every source that loads after a page opens costs a full
  page build (47 ms on Home in a profile build).
- **C. Coalesce data notifications over a short window.** Fewer full builds when several sources load
  together, but content appears later and a single load still rebuilds everything.

### Dev app items (option A on each, maintainer 2026-12-09; implemented)

- **Profile builds on phones used to judge performance.** The Dev app is installed there as a
  profile build (`flutter build apk --profile --dart-define-from-file=dev-defines.json`); it keeps
  the dev channel (`kPluxDevtools` follows the `plux.devtools` define, not debug mode), the VM service
  and the timeline. Debug builds stay for breakpoints and hot reload; a release build has nothing to
  measure with. `apps/plux_dev/README.md` says so. Rejected: release builds; debug builds with a
  "not representative" mark.
- **The status pill draws no blur.** Measured in an experiment build without it, the pill's
  `BackdropFilter` cost about 0.7 ms of raster in every frame in which anything moved, and 9.2 ms a
  frame (against 2.6 ms) for about 20 s after an app opened. The Dev app is the instrument that judges
  plugin apps, so its overlay must not add raster time to what it measures. The floating pill keeps
  its see-through fill, raised from 62 % to 88 % opacity so its label reads over any content.
  Rejected: the solid pill (it hides what is under it); keeping the blur.
- **The kept version runs while the pairing is made.** Opening an app that is open in Studio and
  kept on the phone runs the kept version as soon as it opens and verifies, under the development key
  the join certified, as before, and pairs beside it (`dev_app.dart`); before, nothing showed until
  the pairing's round trips were over. The pill says "Connecting" while the pairing runs, not
  "Offline". A refused pairing leaves the kept version running and says why, as before; with nothing
  kept, the app still opens once paired. Leaving during the pairing ends the session it makes, and
  an app opened meanwhile starts once the one left has stopped. Rejected: running the kept version at
  the tap, before the join, under the key the phone trusts (ADR-0109): it would change which key
  verifies the first open on the live path, a security decision of its own.

## Results on the phone (profile builds, same flows before and after)

| Flow | Before: worst UI frames | After: worst UI frames |
|---|---|---|
| Tab switch, tab already shown | 63, 58, 51, 42 ms; 62, 48, 48, 44 ms | 10, 1, 1, 1 ms |
| Tab switch, first time shown | built at the shell's opening | 38, 33, 22 ms (the tab's own first build) |
| Keyboard up and down, twice | 61, 60, 60, 47 ms; 65, 60, 55, 40 ms | 12, 9, 2, 2 ms |
| Open a category and go back, twice | 88, 79, 71, 59 ms | 21, 21, 21, 13 ms |
| Open the app from the list (kept, offline) | 4 pages built; frames 31–90 ms; tab-bar icons blank 190–234 ms | 1 page built; frames 19–38 ms; icons with the first frame |
| Scroll Home | UI p99 2–7 ms; raster p50 3.3 ms | UI p99 2–3 ms; raster p50 3.3 ms (unchanged: raster bound) |

Decision 4 and the reuse of child widgets were measured later on the app's newer content (the kept
set of 22:19). The before column is the build with decisions 1–3 only:

| Flow | Decisions 1–3 | Plus decision 4 | Plus child-widget reuse |
|---|---|---|---|
| Data loads after opening Home (cold, kept, offline) | whole page twice: 180 and 228 nodes, 20–29 ms | 146 and 193 nodes, 14–26 ms | 53 and 4 nodes |
| Pull to refresh at the top of Home | two whole-page builds, worst UI frame 16–21 ms | — | worst UI frame 4.0 ms |
| Open a category and go back, twice | 31, 30, 29, 26 ms | — | 32, 28, 27, 27 ms (the opened page's own first build) |

Tabs and keyboard were measured again on 9 December, live, on the app's current content (Studio's
set of 12:49 for the first column and 14:00 for the others, with the same layout). The columns are
the profile build before the changes, the branch tip with decisions 1–4 and child reuse but the pill
still blurred, and the accepted state (all decisions and the Dev app items):

| Flow | Before | Branch tip, pill blurred | Accepted |
|---|---|---|---|
| Tab switch, first time shown | built at the shell's opening | 58, 41, 38, 23 ms | 49, 42, 36, 22 ms |
| Tab switch, tab already shown | 86, 80, 78, 68 ms; 80, 76, 72, 68 ms | 15, 13, 12, 12 ms | 21, 11, 9, 9 ms; 16, 15, 13, 10 ms |
| Keyboard up and down, twice | 82, 72, 65, 62 ms; 75, 74, 71, 70 ms | 20, 19, 18, 9 ms; 18, 16, 15, 9 ms | 20, 17, 17, 13 ms; 18, 18, 17, 13 ms |
| Raster p50 in those runs | 4.1–4.8 ms | 4.5–5.3 ms | 3.0–4.0 ms |
| Open the app from the list: tap to Home's first frame | 0.83, 1.07 s (joins, then opens) | — | 0.94, 0.99 s (opens the kept version, joins beside it) |

On this content a tab switch or keyboard event still costs 9–21 ms, against `NFR-003`'s 8 ms. In
the worst keyboard frames about 5–8 ms is build and 7–9.5 ms paint; layout is under 0.1 ms. The
build is the shell and its navigators (about 40 widgets), and no page nodes. Without the pill's
blur, raster's median is about 1 ms lower. The join took under 0.1 s on this network: the runtime
started 80–115 ms after the tap in both builds. So running the kept version first saved no
measurable time here; it saves the join's round trips where those are slow.

### Page transitions (proposed, 2026-12-09)

Measured on the same phone in profile builds, opening and closing Explore's filters (`slideUp`,
300 ms) and an organisation (the platform transition, Flutter's fade-forwards on Android, 450 ms)
twice each. The display ran at 60 Hz during these runs.

- The first 100–150 ms after a tap are the costliest, and for reasons a transition cannot
  change: the opened page's own first build (24–29 ms for the organisation, 48–61 ms for the
  filters, whose 58 nodes make about 1,500 Material widgets), then raster frames of 10–20 ms
  in which Impeller rasterizes the new page's glyphs (`UpdateAtlasBitmap`, about 13 ms) or
  creates a Vulkan pipeline it has not used before (`PipelineVK::Create`, about 13 ms).
- After that, Impeller, which keeps no raster cache, draws both pages again in full in every
  frame: about 15.5 ms of raster a frame in the middle of the platform transition.

**Proposed decision:** while a page moves in or out, and while the next page moves over it,
`PluxPageRoute` draws it from a snapshot (`SnapshotWidget`, as Flutter's zoom transition does)
and live again once it stops. The page holds still for the transition. A page with a platform
view, a back gesture and a route whose `allowSnapshotting` is false move live.

| Flow, two runs each | Without snapshots | With snapshots |
|---|---|---|
| Organisation (platform): raster in the middle of the transition | 15.4–15.5 ms a frame | 3.0–4.6 ms a frame |
| Organisation: raster p90; janky frames at 120 Hz | 9.2–10.9 ms; 15–21% | 5.5–8.7 ms; 10–17% |
| Filters (`slideUp`): raster p90; janky frames at 120 Hz | 10.8–11.2 ms; 15–21% | 9.3–11.6 ms; 14–20% |

The shorter `slideUp` spends most of its 300 ms in the first-draw frames, which snapshots do not
change. A `scale` transition also stops rasterizing the page's glyphs at every new size.
Rejected: shorter or different transitions (they change what the app designer chose);
precompiling Impeller's pipelines and glyphs (not under the runtime's control).

## Consequences

- **Positive:** keyboard, tab switches and pushes build no page nodes; a shell's opening builds one
  page; the first icons draw with their first frames; the default shell and the router adapters
  behave alike.
- **Negative:** a page's build depends on an explicit list of inputs: a new input read in the page's
  build must join `_PageInputs`, or the page would show stale values. The tests of
  `test/render/rebuild_scope_test.dart` pin the list's effect. A tab's load actions run later than
  before, when the tab is first shown. A node that reads data outside its bindings and
  `NodeContext.dataSource` would not follow its source; no builder does today, and a new one must
  read through those two.
- **Follow-up:** a device benchmark of `NFR-002`/`NFR-003` in CI (`QA-007`). Tab switches and
  keyboard events on the current content still miss `NFR-003`, so the paint and the shell's rebuild
  in those frames need finding out. In the Dev app the shell builds once on each keyboard show or
  hide, but not in a host test where focus moves the same way, so the trigger is in the Dev app's
  tree. A page's own first build is 24–61 ms on Material-heavy pages, about 30 µs a widget.
  The reference-device numbers are in `docs/benchmarks/p3-runtime.md`, with what the spans
  inside `Plux.initialize` found and what was changed for `NFR-001`.
