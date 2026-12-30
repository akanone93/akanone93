<!--
SPDX-FileCopyrightText: 2026 Plux contributors
SPDX-License-Identifier: Apache-2.0
-->

# Canvas and Editing

Studio has two canvases. The **app canvas** shows the plugins of an app and how they link; the
**plugin canvas** shows the screens of one plugin and lets you edit them. Both draw with Plux
Canvas, and you can drive both from the keyboard.

## Create an organisation, an app and its first plugin

1. An installation administrator chooses **New organisation** in the top bar (or **Create
   organisation** on the page shown to a person who belongs to no organisation). Give it a name and
   a key. The key is 1 to 64 lower-case letters, digits and hyphens, starting and ending with a
   letter or digit; Studio suggests one from the name, and it cannot be changed later. Studio
   switches to the new organisation. If the server refuses (for example a quota), the dialog says
   why and nothing changes.
2. On the organisation home, people who hold the `app.manage` permission see **Create app**, on the
   list of apps and on the empty state. Give the app a name and a key as above. Studio opens the
   new app's canvas. People without the permission see the apps, but no button.
3. The new app has no plugins. Choose **New plugin** on its canvas to add the first one.

## Arrange the plugins of an app

1. Open the app: its card, or its detail card, on the organisation home. The **App canvas** fills the
   window: a dotted surface with a card per plugin and arrows for the links between them. A card
   shows the plugin's initial on a coloured tile, its name and key, its newest version (**v3**, or
   **Draft** before the first publish), how many screens, versions and links it has, and its status
   along the foot (for example **Valid**, **2 errors** or **Unpublished changes**); a **+N** pill
   counts the rest, which the detail panel lists; the line under the name adds the owning team. A
   **native** target (a screen of the host app) is a dashed outline with a **Native** chip. An arrow
   starts with a dot at the plugin it leaves and ends with its head at the one it opens, and goes round the cards in
   its way; point at a card, or select it, and its own arrows light up while the others fade. The
   canvas opens with every plugin in view beside the dock, at 100 % at most; when they would need less than 35 %, it
   opens at 35 % on the middle of them. Panels float over the canvas as frosted glass, so
   the plugins stay in view beneath them:
   - top left, the way back to the organisation and the app's name and number of plugins;
   - top centre, the tools (**Select** and **Hand**), **Frame selection**, **Arrange**, **Trash** and
     **New plugin**;
   - top right, what is selected, whether your changes are saved, the validation errors over every
     plugin, and the light and dark switch;
   - on the start side, the **App canvas** dock: **Plugins** lists every plugin with its mark, key,
     owner, version and state — search it, or show only **Unpublished**, **With errors** or
     **Archived** ones; choose a row to select the plugin and bring it into view, double-click to
     open it. **Frames** lists the frames to rename or resize them, and **Overview** counts the
     plugins, screens, frames and problems and names the entry plugin; its **App navigation…** opens
     the [app's navigation](#the-apps-navigation) in a form. Fold the dock away with its arrow;
   - on the end side, the plugin's **detail panel**;
   - bottom left, **Zoom out**, the zoom (choose it to go back to 100%), **Zoom in** and **Zoom to
     fit**, and above them a map of the whole canvas with a frame on the part in view: drag the frame,
     press elsewhere on the map to go there, or focus the map and use the arrow keys (Shift for bigger
     steps). **Hide the map** folds it to a button; it stays as you leave it. The plugin canvas has the
     same map.
2. Move around as in a design tool. Scroll, or drag with two fingers, to pan; hold **Ctrl** (or
   **Cmd**) and scroll, or pinch, to zoom about the pointer. Drag with the **Hand** tool (**H**),
   with **Space** held, or with the middle mouse button to pan. **V** goes back to **Select**;
   **+** and **-** zoom, **Shift+1** fits everything, **Ctrl+0** resets the zoom and **Escape**
   clears the selection.
3. Hover a plugin, or move keyboard focus to it, to see its detail panel: the description, a
   mini-map of its screens and the links among them, its screens and versions, its bundle size,
   how many links go out and in, the functions it uses, and who published it last and when. Select
   a plugin to add its actions: **Open plugin**, **Plugin settings**, **Duplicate plugin**, **Export**,
   **Make entry plugin**, **Move to…**, **Archive plugin** (or **Restore plugin**) and **Delete plugin**.
   Right-click a plugin for the same actions in its context menu. **Duplicate plugin** copies every
   document with new identifiers; route names are unique in the app, so each copied screen gets
   `<route>-copy` (then `-copy-2` and so on), and the copy's links open the copy's own screens.
   **Export** downloads the plugin as a `.plux` archive with the translation keys, messages and assets
   it uses, and nothing else of the app.
4. Choose **Import plugin** in the toolbar to add a plugin from such an archive. The server checks
   every file first; the plugin's documents get new identifiers and free route names, its translation
   keys and assets are added beside the app's (a key or a file the app already has is reused, and a
   key whose name the app uses is renamed `<plugin>.<name>`), and the message says what was added and
   how many problems the plugin has here — such as a component or type only its first app declares.
   When the app already has a plugin with the archive's key, Studio asks for another name.
5. Choose **New plugin**, give it a name and a key, and save. The plugin starts with its manifest and
   one blank screen, its entry, whose route is the plugin's key (or `<key>-home` when that is taken).
   Creating, duplicating, deleting and restoring a plugin keeps the app's `plugins` list in
   `app.json` up to date, so the app never reports a plugin folder that is not listed (PLX-1020).
6. Drag a plugin — or a native target — to move it, or use **Move to…** with X and Y positions; a native target keeps
   its place too. It goes exactly where you drop it; a plugin you drag stays on top of the ones it passes over.
   Drag on the background to select every plugin the rectangle meets. Frame a group with **Frame selection**, then rename or
   resize the frame from the **Plugins** panel. **Arrange** lays the plugins out by their links: from the entry
   plugin outwards in layers, a crowded layer folded into columns, a long flow wrapped into bands, and the plugins
   without links in a grid beside them, the whole about the shape of the window. Plugins without a saved place are
   laid out the same way.
7. **Plugin settings** changes the description, tags and owning team.
8. **Delete plugin** moves a plugin to the **Trash** for 30 days; restoring it brings its links back.
   Deleting or deprecating a plugin of an app with a production release asks you to type its key.
   If other plugins link into it, **Redirect incoming links** to a new target screen first.

The canvas follows the light, dark and contrast themes.

Positions are read-only while someone else is editing the app.


### The app's navigation

**App canvas › Overview › App navigation…** edits the `navigation` of the app document in a form, under the app lock.
Every change is saved at once and is one step of the app canvas's undo; what the compiler finds shows beside its field.

- **Not-found page**: the page an unknown route opens, instead of Plux's own or the host app's.
- **Deep links**: the hosts whose `https` links open the app, its own schemes, and the paths that open a page. A path
  names the page's parameters in braces, as in `/places/{name}`; the list under the page says which it has.
- **Tabbed shells**: **Add shell** makes one of the app's first two pages, since a shell has at least two tabs. Each
  tab has a page, a key for the `switchTab` action, a label (text, a translated text or a PXL expression) and an icon;
  the arrows put it earlier or later. The host app shows a shell with `PluxShell('<key>')`.

**App canvas › Overview › App types…** lists the types the app declares for all its plugins, made and edited as a
[plugin's own](#types).

**App canvas › Overview › Host events…** lists the events the app and the host app around it send each other: a name,
a **Direction**, and the fields the event carries, each with a type. An `emitHostEvent` step of any plugin then offers
the ones that go to the host, and **App logic…** a handler for each. An event a plugin's step sends keeps its name and
cannot be removed until the step is gone.

How routes, links and shells behave on the device is in the [routing guide](../routing.md) §5 to §7.

## Edit a plugin

1. Double-click a plugin. The **Plugin canvas** shows its screens arranged by flow on the same
   dotted surface as the app canvas, and zooms, pans and draws the same way; it opens with every screen's frame in view,
   with the boxes of the screens and routes outside the plugin that it links to, at 100 % at most, or at 15 % on the
   middle of them when there are more than fit. Each of those boxes carries its name above it, like a screen's title;
   drag one to put it where it reads best — it keeps that place — or click it to go to that screen. The
   top bar has three parts: on the left the way back to the app canvas and the app over the plugin's
   name; in the centre **New screen**, the current screen (choose another to bring it into view),
   **Screen menu**, **Undo** and **Redo**, **Edit with AI**, **Preview**, **History**, **Pair a device**, **Send to
   device** and **Publish**; on the right what is selected, whether your changes are saved, the error
   and warning counts (choose them to open **Problems**) and the light and dark switch. The zoom is at
   the bottom start, as on the app canvas. On the left, the **Plugin editor** dock names the plugin
   and opens **Insert**, **Layers**, **Assets** and **Data** from its coloured rail; on the right is
   the **Inspector**.
2. Work on the canvas as in a design tool. **Select** (V) picks and moves, **Hand** (H) pans; Space held, the middle
   mouse button, the wheel or two fingers pan with either tool, and Ctrl or Cmd with the wheel (a pinch) zooms.
   Point at a screen and the widget a click selects is outlined with its name. A click selects the top-level widget
   under the pointer; Ctrl-click (Cmd-click) selects the innermost; Shift-click adds or removes; double-click goes one
   level in at the pointer, Esc one level out (from a top-level widget to its screen, then nothing); Enter selects the
   first child and Tab the next sibling. The selection is outlined with its name above it and, where it has a width
   and a height, eight handles that resize it; under it, one stack holds its size, then its problems, the steps its
   events run, its bindings and its component, each below the last. The badges of a widget sit in one row on its top
   end corner. A widget's problem dot always shows; its event, binding and component badges show on the widget under
   the pointer and the selected one, or on every widget with **Badges on every widget** in the tool bar, which Studio
   remembers for you; where a widget and the one inside it share that corner, only the inner one's badges show until
   you point at or select the outer one. Drag a selected widget to move it: in a column, row or wrap a line
   shows where it lands among its siblings or in another container (outlined in green); in a stack it moves to where
   you drop it (always inside its stack); the arrow keys nudge by 1
   (Shift: 10). Each screen has a label above its frame, quiet at rest and a small chip under the pointer or when the
   screen is selected: click it, its title included, to select the screen, and drag it — or a selected screen's body —
   to move it with every selected screen; it stays where you drop it (Undo puts it back). Its ⋯
   menu has **Rename** (the title becomes a field: Enter keeps the new title, Escape the old one; when the new title
   would change the route name and break deep links or generated code, the rename dialog shows what changes first),
   **Duplicate**, **Make it the entry screen**, **Zoom to screen**, **Show on every device** (the device matrix),
   **Move to another plugin…** and **Delete…**. Drag on the empty canvas, or across a screen that is not selected, to select the screens or the
   widgets the rectangle meets (Alt: only those inside it). Right-click a widget, a screen or the empty canvas for its
   actions: copy, cut, paste, duplicate, wrap, unwrap, select the parent or the first child, zoom to the selection
   (Shift+2) and delete (Delete or Backspace); a screen's rename, duplicate, move and delete; a new screen and fit all
   (Shift+1). The current screen in the top bar follows the selection. Where the browser does not let Studio read
   the clipboard, paste uses what you last copied or cut here, or says why nothing was pasted.
3. Insert a widget from **Insert**: search it, choose a kind under **Categories** (**Layout**, **Content**,
   **Inputs**, **Interaction**, **Navigation**, **Motion**, **Platform**, **More**) to show it, or open a kind's
   section or **Recently used**. In every pane of both docks only the first folding section is open at first (in
   **Layers**, the first screen); the rest open when you choose them, and Studio remembers your choice; point at a tile to read what the widget does, then choose it or drag it
   onto a screen. Chosen with a widget selected, it goes into that widget: into its content slot first (a
   Scaffold's **body**, a wrapper's **child**), then its next empty slot. Chosen
   with a slot's row selected in **Layers**, it goes into that slot, or a note says that the slot is full. **Layers** shows each screen over its widgets with their icons and what they show:
   choose a caret to fold a row, **Expand all** or **Collapse all**, **Filter layers** by name, type
   or text, and drag a layer to move it. A widget with named slots (a Scaffold's **appBar**, **body**,
   **floatingActionButton** and the rest) shows one row per slot between it and what the slot holds; an empty slot
   says **empty**, and dropping a layer on it moves the layer there (a list slot takes it last, a filled single
   slot takes nothing). A child in a slot the widget does not have is marked **Not a slot of this widget**, since the
   device never shows it. Double-click a layer's name (or press F2) to rename it; the
   eye hides it on the canvas (Ctrl+Shift+H) and the lock keeps it from being selected, moved or edited
   (Ctrl+Shift+L). Names, hiding and locks are Studio's own: the device still shows the widget. The
   card at the top of **Layers** lists the selection, with **Show on canvas** and **Clear selection**.
   The fold button in each dock's header folds it; the button beside the folded dock (or a tab on its
   rail) opens it again, on both canvases and both sides. **Assets** takes files dropped on its zone (or chosen
   by clicking it) and shows them as cards you can search and filter by kind. Assets belong to the app: the app
   canvas has the same **Assets** tab, and the icon picker in the app's settings uploads an icon directly. The
   screenshots Studio stores for its own use (screen thumbnails and previews) are not listed; **Data** holds the
   plugin's **State** and **Data sources**. Select a widget and edit it in the **Inspector** on the right: its header
   names the widget, its screen and its id, and its rail on the outer edge holds **Properties** (open at first),
   **Editors** (JSON, translations, theme, state, data sources, database, action graph, Rust), **Actions**, **JSON**,
   **Code**, **Localisation**, **Accessibility**, **Performance** and **Docs**. **Page** holds the settings of the
   page the selection is on: its title, description, kind, route name (a new name takes this plugin's links with it;
   links from other plugins block it), key, whether it is the plugin's entry, a dialog's result type, its typed
   parameters with defaults and design-time mocks, its state and data sources (each opens its editor), its lifecycle
   handlers (edited in the action graph editor with the screen selected, whose event list has them), its transition, timeline and guards (**New flow…** makes one and sets it), and whether it blocks screenshots or needs an assurance level. A
   text field there changes the page when you leave it or press Enter; Escape takes the change back. **Properties** lists one property per
   row — its name, a dot when it is set, and its editor — in folding sections: **Content**, the list, **Layout** (with
   how the widget sits in its row, column or stack and how it lays out its children), **Appearance**, **Theme**,
   **Keyboard & input** (for text fields), **Behaviour**, **Form field**, **Conditions**, **Motion** and **Other**.
   Each section's head shows how many of its properties are set; the first section opens and the others stay closed
   until you open them, and Studio remembers which you opened. Filter the properties by name, those of
   **Conditions** and **Motion** included, or show **Set only**
   (every section opens to show what matches), pick the **Size class** an edit applies to (**M** or **E** marks an
   override), and point at a name to reset it. A text switches between a literal, a translation key and a PXL
   expression from the button at its end; short choices are segmented, an alignment is a 3×3 grid of points, a padding
   is four sides in one row, and a decoration, a text style, a border or a list folds into a row that summarises its
   value and opens to edit its fields. A long name takes its own line above its editor, so no name or value is cut. With nothing selected the **Inspector** shows the **Plugin overview**. Each editor opens over
   the canvas; **Close** or Escape returns. **Wrap selection in a column**, **Unwrap selection**,
   **Duplicate selection** and **Create experiment from selection** are on the selection's menu.
4. Manage screens with **New screen**, **Duplicate screen**, **Rename screen**, **Delete screen** and
   **Move to plugin**. The entry screen and a screen another screen navigates to cannot be deleted
   until you choose another entry or remove the link.
5. Under **Preview**, use the preview switches to see the screen on a **Device frame** (or a **Custom frame**), in
   **Light** or **Dark**, in any **Locale**, at a **Text scale**, in **Material** or **Cupertino**
   style, and in the **Success**, **Loading**, **Empty** or **Error** data state. Every screen is drawn at the chosen
   device's size, in **Portrait** or **Landscape** (**Orientation**), with the device's status bar, camera cutout
   (a punch hole, a notch or an island) and home indicator, gesture handle or navigation buttons; set **Device
   chrome** to **Hidden** to draw the screens without them (their space stays, as on the device). A new frame or
   orientation centres the screens again at your zoom. **Device matrix** opens the screen you are working on (the
   selected one, else the entry) in every device frame at one scale, each with its own chrome, size and size class
   (compact, medium, expanded), in the current orientation; **Back to the canvas** or Escape closes it. A
   right-to-left locale and the text scale change the screens only; Studio's own panels keep your Studio language
   and size.
6. The **Developer console** at the bottom lists validation errors, warnings and information under
   **Problems** as you type. The canvas adds warnings (`PLX-4001`) of its own: a widget it could not build as a device
   does, drawn as a stand-in; a widget without any limit on its size, such as a Stack with only positioned children in a
   scroll view, which leaves the whole page blank on a device; a Row, Column or Flex whose Expanded or Flexible children
   have no limit along its axis, as inside a scroll view, which a debug build on the device reports as an error and
   leaves blank while the canvas draws it as a release build does; and a Row, Column or Flex whose children are larger
   than its box. That one
   is checked on a range of devices, not only the frame you draw in: shortly after you stop editing, the canvas lays
   every screen out again, off the main thread and between its frames, on the phones of the frame list (small Android,
   iPhone SE, Galaxy A-series, iPhone, Pixel and iPhone Pro Max), at the normal text size and at the largest the app
   supports (the largest text scale of the app's golden matrix, else 2×); the foldable, the iPad and the desktop window
   join for a screen that changes with the window's size class, and for every screen when your frame is one of them,
   and a frame of another size joins as the current one. Each widget and side is listed once, with by up to how many
   pixels and where it happens: on every device checked, on screens narrower (or shorter) than a width found to the
   logical pixel, with the devices it affects, on the devices named, or from a text size on, found in tenths (for
   example "Row overflows by up to 28 px at the right on screens narrower than 380 dp (Small Android phone and iPhone
   SE)"). A size you scale with the text (`160.0 * device.textScale`) is worked out at each text size checked; a
   scroll view's content is laid out whole, as the device scrolls it; a ForEach in a Wrap, a pager or a Stack puts its
   items there one by one, as the device does; and a cut in the page a dialog or sheet is drawn over is listed on that
   page only. Only screens you changed are laid out again. In the frame you draw in, the canvas still marks the edge they
   are cut at (the bottom of a column, the right of a row) with a narrow hatched band, as a debug build paints its
   stripes there. A paired device's own report of such an overflow joins the list too, marked **Reported by** and the
   device's name, with its screen size and text scale once the device has sent a screenshot in the session, once per
   widget (its latest report), until the dev session ends or you change the page; it stands at its widget when the
   device names the widget by its place in the page, and at the page with the device's node path when the device names
   it only by its number in the compiled app, which Studio cannot map to a widget. Known findings say what they mean and offer their fix: **Upload** a missing asset file
   under its name (its uses work again), add a plugin to `app.json` or remove one that no longer exists, and **Open in
   JSON editor** on the finding's file, which lists the app's `app.json`, theme and translation keys beside the
   plugin's documents; the counts also appear on the plugin card. Open it to stream the paired
   devices' **Logs**, **Process flow**, **State**, **Network**, **Functions**, **Sync**,
   **Performance** and **Console** — tabs in a rail down its side, each scrolling on its own — with a source
   device, a level filter, search, **Pause** and **Export trace** above the rows; the **Device** tab opens a
   screen there, **Highlight selection on device** and **Capture screenshot** (icons in the console's bar) work
   on it, and in the Dev app's sheet **Pick widgets for Studio** makes a tap on the phone select the widget under it
   on the canvas instead of acting, until you turn it off there; a captured screenshot opens the **Screenshot** tab, where **Compare with the canvas** shows it next to the canvas's
   drawing of the same screen — side by side, the canvas over the device with its opacity to slide, or their
   **Difference**, black where they match, so what differs lights up. Above them, Studio says what each side is drawn
   under — the size in logical pixels and the text scale — and a different platform (an iPhone against a Material
   canvas) counts too; when the canvas's differ from the device's, **Match the canvas to the device** sets the preview
   to the device's screen (a custom frame of its size and system bars, its text scale and its platform) and hides the
   drawn status bar and home indicator, which the device's image
   does not have. Light or dark is yours to set alike on the device and the canvas (**Preview › Theme**); the
   comparison does not check it. Drag the console's top edge, or use the arrow keys on it, to
   change its height.

Each screen's header bar shows its kind as an icon (**Page**, **Dialog**, **Bottom sheet** or **Full-screen
dialog**), its title, **Entry** on the plugin's entry screen and its route name when it differs from the title; it keeps
one size at every zoom; on a narrow frame it drops the route, then Entry and the kind, and under the pointer it shows
the whole title. A
button or a field shows its text inside its box. A page's app bar reaches under the status bar and keeps its title
below it, a `SafeArea` keeps its content clear of the status bar, the cutout and the home indicator, and the status
bar's icons turn light over a dark app bar or header, as the device draws them. A page's `Scaffold` is laid out at the
device's size with its parts where the device puts them: the app bar at the top, the navigation bar and persistent
footer buttons at the bottom above the home indicator, the floating action button at its location and the bottom sheet
above the bottom bar. A page whose body scrolls — a scroll view, or one inside a `SafeArea`, `Padding`, `FormScope`,
`RefreshIndicator` or `Scrollbar` — keeps all its content: its frame grows to hold it, with its bars below the
content, so everything above a footer can be seen and edited; a short line beside each side of the frame marks where
the device's screen ends before it scrolls, and the frame shrinks back as content is removed. Content that overflows a
box that does not scroll is drawn in a translucent region below the frame, as it would be cut off on the device.
Select a page to add what its scaffold lacks from the chips on its frame — **App bar**, **Navigation bar**, **Action
button** and **Drawer** — each as one undo step; **Show drawer** draws the drawer open over its scrim, and selecting anything inside a drawer opens it too.
Showing a drawer changes only the canvas, never the page. **New screen** asks for its **Kind**: a **Page**, a
**Dialog**, a **Bottom sheet** or a **Full-screen dialog**, each starting from a fitting layout; **From an AI prompt**
has the screen made from a description instead ([working with AI](../ai.md)); the **New plugin** dialog of the app
canvas has the same choice for a plugin's screens. While the canvas shows an AI proposal,
editing and the screen actions wait until you accept or reject it. A dialog page is drawn
as the device presents it — over the page that opens it, dimmed by a scrim, on Material 3's dialog card — and a bottom
sheet page at the bottom of that page on its sheet; a full-screen dialog is drawn as a page. A link to a dialog or
sheet page opens it as one (`openDialog`, `openBottomSheet`), and its arrow comes from the page that opens it. Choose
**Interact** in the tool bar (or press I) to use the screens as on a device: the wheel scrolls a screen's list or
scroll view inside its frame, a click switches a tab, a navigation destination or a segment (a choice bound to page
state switches everything bound to it, as a tab bar switches its view), the app bar's menu button opens the drawer and
its scrim closes it, back and close go to the page that opens the screen, and a button that opens a page brings that
page into view. Actions that call networks or functions are not run; the canvas names them — they run on a device.
Nothing you do there changes the plugin; V or Escape returns to editing. A selected widget shows its spacing: the
padding around its child striped in magenta and the gaps between its children in violet, each with its size. A widget
with an error or a warning has a red or amber dot on its corner — every page is checked in full as it loads and again
shortly after each edit — and its problems (each with its code) show under its
size when it is selected; a warning about a timeline — an expensive animation, say — is pinned to the widget it
animates. Under each screen's corner its cost shows: its widgets against the page's node budget (amber above the count
the compiler reports, red over the limit), the timelines that run at once when there are more than the compiler
accepts, and its errors and warnings; the **Performance** tab lists every screen this way. Double-click down to a text to edit it in place — the text itself, in its own face, size and colour where the screen
shows it: type, then press Enter (Shift+Enter breaks the line) or click away to save, Escape to cancel. A text you write this way becomes a translation key named after the page and its
words, with your text as the default locale's message, when you may edit the app's keys and messages; a text already
bound to a key changes its message in the default locale. A selected widget that pads its child shows a short magenta
bar on each side of the child, and a row or column one in each gap between its children: drag a bar to change that
padding (with Alt both sides of the axis, with Shift all four) or the gap, live and as one undo step. A value near one
of the theme's spacing tokens snaps to it and is saved as that token (`space.md`), so the design keeps to the theme;
resizing a widget snaps its width and height to a dimension token near them the same way. A bar of quick actions stands
above the selected widget: **Wrap in** a container (a column, a row, a container, a padding, a card, or a scroll view for content that runs past the screen…), **Convert to** a
related widget (a column to a row, a filled button to an outlined one; the props both have and the children are kept),
**Add after** it a text, a button, an icon, a space, a divider, an image or a box, **Align in row or column** to line up
the children of the row or column it is in, **Duplicate**, **Add an action** (opens **Actions**) and **Delete**. Drag a widget anywhere: among its siblings, into
another row, column or stack, into an empty padding, centre, card, box or any other widget that holds one child, or
onto another screen, where it lands at the drop as one undo step across both pages. An image dragged from **Assets**
onto an image or an avatar replaces its picture; dropped anywhere else it adds an image. An app bar shows the button it implies on the
device: the menu with a drawer, back on a page another opens, close on a full-screen dialog. Screens are drawn in the app theme's colours: switch **Theme** to **Dark**, or choose a **Brand** under
**Preview**, and they recolour. A colour property opens a picker with the theme's colours, its colour tokens and a
custom colour with its opacity, which takes a pasted code such as `#CC0000`; a decoration has its own editor for fill, gradient, corners (or a circle), border and
a shadow by Material elevation. A property set per interaction state — a button's background, content colour,
outline, shape, elevation or padding — shows a chip for each state (**Default**, **Pressed**, **Hovered**,
**Focused**, **Disabled**, **Selected**, **Error**, **Dragged**), marked in its colour when it is set: pick one to edit
it, and the canvas draws the selected widget in that state, with Material 3's state layer over it, until you pick
**Default** again or select something else. A state left unset uses **Default**, as on the device. A shape has its
kind (rounded, pill, circle, bevelled or smooth rectangle), its corner radius and its outline. A number offers the
theme's dimension tokens beside it — radii first for a radius, spacing first for a gap or a padding — and a number bound
to a token shows the token with its pixels; **Unlink** keeps the pixels instead. **Copy style** (Ctrl+Alt+C,
Cmd+Option+C on a Mac) and **Paste style** (Ctrl+Alt+V) in a widget's menu carry its colours, decoration, borders,
shape, elevation and text style to other widgets, all in one undo step: each takes the properties it has of the same
type, so a button's style lands on buttons and a container's colour on boxes. A selected row, column, flex or wrap
shows **Auto layout** above its properties: its **Direction** (a row becomes a column keeping its settings), a grid of
nine points that aligns its children along and across it, **Distribute** (packed, space between, around or evenly),
**Stretch children**, the **Gap** (and a wrap's **Run gap**) and its **Size** (hug its children or fill its parent). A
widget in a row or column is sized **Hug** (by its content), **Fill** (it takes the free space, in an `Expanded`, with
its **Share** of it) or **Fixed** (its own width or height, or a `SizedBox` around it); a widget in a stack is pinned to
its edges from a box of four bars, with **Set the width** and **Set the height** — pinning puts it in a `Positioned`,
and taking off the last pin takes it out. A box's **Constraints** edit their least and most width and height (an empty
most is unbounded). Pick **Medium** or **Expanded** above the properties to edit what the widget does on wider windows:
a value set there overrides the smaller classes, and the widget lists the classes it overrides — click one to edit it,
or clear it. **Reset layout** clears the layout properties at the class you edit. A widget bound to an expression is
drawn with the value it would have on the device at design time: a page parameter's mock (else its default), the
default of the page's, plugin's or app's state, or a data source's mock in the state chosen under **Preview** — one
**Data state** for all sources, or one for each source (**Data: orders**). Any other expression — arithmetic such as
`40.0 * device.textScale`, a call such as `format.number(item)` or `t(…)`, a condition with parentheses — is worked out
by the same PXL engine that checks the page, with those values, the previewed locale's formats and messages, and the
preview's device (platform, text scale, dark mode, size class): the screen is drawn at once and takes these values a
moment later, page by page, in the background. A bound widget has a small teal badge on its
corner (with a count when several of its properties are bound); select it to see each binding, its expression and the
value drawn, and the inspector shows **The canvas shows** under a bound field. A value only the device knows (a
computed state, a flag, an event) is drawn as the widget's default and marked with a dash. A list, grid or page view
with an item template is drawn as the device builds it: one copy of the template for each of its items (up to 24),
each with `item` and `index` bound to that item, from a list written in the page or the data source the items are
bound to. Click any copy to select the template. A list follows its data's state — a loading or failed source shows
the list's **loading** or **error** view, an empty one its **empty** view (a default view when it has none), and a
list that `hasMore` ends in a progress row. Select the list to see its **Items** and pick the state drawn under
**Show** (**From data**, **Items**, **Empty**, **Loading**, **Error**, **Loading more**); **Add an empty view**, **Add a
loading view** and **Add an error view** give the list a view for that state from a template — an error view's **Try
again** reloads the list's source — which you then design like any widget. Conditions are drawn the way the device
would decide them now: an `If` draws its **then** or **else** branch, a `Match` the branch of its value (or
**otherwise**), a `ForEach` one copy of its template per item, and a widget whose **Visible when** is false is left
out. The canvas works out comparisons (`page.count > 0`, `params.tab == "paid"`), negations and
`isEmpty(page.items)`, joined by `&&` or `||`, from the same design-time values as bindings; anything else the PXL engine works
out, and only what it cannot draws the first branch and keeps the widget. Select a widget to edit its **Visible when** under **Conditions**, see what it is now
(**Now true**, **Now false**, or **Only the device can work this out**), and pick what the canvas draws — **From
data**, a branch, **Shown** or **Hidden** — to design a branch the data does not show. A page's forms are edited under **Page › Forms**: **Add a form**, name it
(bindings read it as `page.<form>`), and give it fields — a name, a type (built in, or one the
plugin or the app declares), an initial value and checks (**Required**,
**Length**, **Range**, **Pattern**, **Email**, **Phone**, **IBAN**, **Date range**, **Decimals**, **Custom rule**,
**Server check**), each with its options and message. Select a text field, a checkbox, a switch or a slider and pick
a field under **Form field** to bind it in one step: its value reads the field, a change writes it, leaving it marks it
touched, and a text field shows the field's error under it. A field bound to a **SecureTextField**,
**PhoneInput**, **IbanInput** or **AmountInput** is marked **Sensitive** with it, so its value is never logged, traced
or sent to analytics; the mark stays when you bind another widget, until you take it away. Preview a form **Pristine**, with its **Errors** (the
checks run on the initial values, as the device would), **Valid** (filled with values every check accepts) or
**Submitting**; widgets bound to `page.<form>.status` or `.valid` follow. A widget whose events run actions has an
amber badge on its corner (with their count), and the selected one lists each event, its action and what it acts on.
Under **Actions › Quick actions**, pick the event and a common action — **Open a dialog**, **Open a sheet**, **Show a
message** (with an optional button), **Open a link**, **Go back**, **Set state** or **Submit a form** — and **Add
action**: it replaces what the event runs, or runs after it. The value of **Set state** is written in the type of the
state entry; a value that is not one of that type is a PXL expression (`event ?? false`), and the button **PXL
expression** makes any text one. **What its events run** lists every step, each with a button to remove it. A selected widget that shows a message draws it at the bottom of its screen as the device's
snackbar shows it, above the navigation bar, with the action button lifted over it. An arrow's lane names the
parameters its link passes (`Orders → Order (orderId: item.id)`); pick a lane to give the page it opens each parameter
the page declares — an expression such as `item.id`, a number, `true` or `false`, or `"text"` in quotes — with the
required ones it misses named, and choose the transition the page **Opens with**. **Arrange by flow** (in the top bar,
the canvas menu and the command palette) lays the screens out as **Arrange** does on the app canvas: from the entry
screen along the links, at their full heights, folded and wrapped to about the shape of the window, the screens no link
reaches in a grid beside them. Screens without a saved place are arranged that way when the plugin opens. Every widget has **Motion** in its properties: an **Enter** and an **Exit** transition (fade,
scale, or a slide in any direction) with its duration and curve — **Play enter** and **Play exit** play it on the
canvas, as the device would — **Animate changes** (its numbers and colours animate when their bound value changes,
with a duration, a delay and a curve; a curve is one of Flutter's or a **Cubic Bézier** you set by its four
control points), a **Hero tag** (widgets of other screens with the same tag are outlined while
it is selected: it flies to them when one opens the other), and what it does when the device asks to **Reduce
motion**. A page's timelines are under **Page › Timelines**: **Add a timeline**, or open one on the canvas. A new timeline starts with
one track on the selected widget, or on the page's root: an opacity fade where the widget has an opacity, else one of its
numbers or colours held at its value, ready to change. A timeline always keeps a track with two keyframes; to remove it,
use the bin beside its name. Its strip
over the canvas plays and pauses it and scrubs it with the **Playhead** — the canvas draws the page at that moment — and
lists a row per track with its keyframes: click one to go to it, Shift+click to remove it. Select a widget, pick a
property and a value, and **Add keyframe** at the playhead; a new track starts from the widget's value. Its settings set
the duration, the repeats, **Loop**, **Reverse on repeat**, **Play when the page shows**, and **Driven by scroll**: a
scroll view whose offset moves the timeline over the **Scroll extent** — scroll it in **Interact** mode to see it move.
**Accessibility view** in the tool bar (off until you turn it on; Studio remembers your choice) marks on every screen the order focus moves through its interactive widgets
(numbered; an explicit **Focus order** comes first, then reading order), each touch target smaller than the platform's
minimum (48 × 48 on Android, 44 × 44 on iOS, outlined with its size) and each text whose colour does not stand out
enough from what is behind it (4.5:1, 3:1 for large text, with its ratio), worked out from the theme's colours. Labels
never cover one another: where they would, the contrast and size findings stay and a focus number gives way, and a
small target whose label gives way keeps its outline — zoom in to read it. Below 30 % only the outlines show. The
inspector's **Accessibility** tab edits a widget's label and hint, **Header** with its **Heading level**, **Button**,
**Live region**, **Group**, **Decorative**, **Exclude semantics** and **Focus order**, and lists its accessibility
problems.

The **Locale** switch previews the screens in the app's own locales (and the pseudo-locales in development). Each
text takes its message along the fallback chain the device uses (`de-AT`, then `de`, then the app's default locale), a
plural, `select`, `number`, `date` or `time` message is formatted with its arguments' design-time values, with Latin
digits as on the device, and a node's **localeOverrides** for the locale replace its props (the language's first,
the exact locale's over them). **Localisation view** in the tool bar marks every text whose key has no message in the
locale (the device shows the default locale's), every text written in the page rather than as a key in an app with
more than one locale, and every text that does not fit its box in this locale (a cut line included). The inspector's
**Localisation** tab shows the selected widget's messages in the locale and whether each is translated, a plural
message's **Plural sample** (from the data, or 0, 1, 2, 5 or 21) the canvas draws it with, and the props it sets
**Only in** this locale, added and removed in place.

Each screen is drawn in the window size class of its frame, as the device draws it (Material 3: **Compact** below
600 dp, **Medium** to 839 dp, **Expanded** from 840 dp): a widget's **responsive** props for medium apply from 600 dp and
those for expanded over them from 840 dp, a **Responsive** shows the variant of the size class (else the next narrower
one), and a widget whose **Visible when** or an **If** reads `device.sizeClass` shows what that size class shows — in
the device matrix too, where each frame is drawn in its own. The inspector's **Properties** edits the layer of the
frame's size class. **Size classes view** in the tool bar tags each screen with its size class and width, and marks
the widgets a size-class layer changes there and the widgets shown only in some size classes; on a foldable it also
marks the controls and images that cross the fold, which the frame draws as a crease down the middle (across it in
landscape). On a page's navigation bar, **Make navigation adaptive** in the selection's toolbar keeps the bar on
compact screens and puts a navigation rail with the same destinations, selection and handler beside the body from
600 dp, extended from 840 dp.

The selection's **Theme** card lists each colour and size the widget sets. A value bound to a design token shows the
token, its value and how many widgets on the plugin's screens use it (choose it to select them all); change the value
there and every widget using the token changes on every screen at once, as do edits in the theme editors — the canvas
draws the theme as it is being edited, before it is saved. A value written in the widget shows **Not a token**, with
**Use** the theme's token of that same value or **Make a token**, which adds it to the theme under a name you can change
(`space.18`, `color.custom1`) and binds the widget to it.

A component instance is drawn as its component: its props fill the component's bindings (the component's defaults
where it sets none) and each slot it fills shows its own widgets, else the slot's fallback; choosing any part of it
selects the instance. A violet diamond marks each instance's corner — amber when the component has a newer version the
app has not adopted here, red when the app does not have the component — and the selected instance shows its
component, version and overrides. The inspector's instance card can **Isolate** it, dimming everything else
(**Show everything** or Escape ends it), and **Open component** shows its versions, instances and adoption.

Texts take Material 3's type scale, or the theme's `typography` tokens where it has
them; a text style opens an editor with the type-scale role (display to label) or a custom size, weight, letter
spacing, line height, colour, italic and line, and a text with **maxLines** ends in an ellipsis; a rich text draws each
span in its own style. Screens are laid out edge to edge, as on the device: a column, row, padding, size, alignment or
container follows its properties, and a page body that does not scroll is as high as the device. Icons are drawn
from Material Symbols and the Cupertino icons in their colour and size; an icon property opens a picker of every icon
of both sets, searched by name. The canvas draws Material Symbols at their default fill and weight. Images of the
app's uploaded assets are drawn in their fit and corners, and avatars in their image or colour with their initials;
drag an image from **Assets** onto a screen to add it, or pick one for an image property. Beside the
**Url** of a video player, an audio player, a Lottie or a Rive view, **Choose a file of the app for url** lists the
app's files that widget plays, or uploads one: it writes `asset:<key>` and lists the key in the plugin's
`dynamicAssets` in one step, so one undo takes both back. In **Assets** each file shows how many
places use it (or **Unused**): the plugin's widgets, by the file itself or by its key (`asset:<key>`), a key the plugin
only lists in `dynamicAssets`, the app icon, `app.json` and other plugins' documents; deleting a
file that is used says where, and a delete the server refuses says why, and a meter shows what the plugin's used files weigh against the limit
publish enforces (`plugin.assetBytes`, amber from 80 %); a file above `asset.fileSize` is refused before it is sent.
Choose a file for its details — preview, type, pixels, bytes, content hash, processing and variants, the server's
findings — then **Select its uses** on the canvas or **Replace…** it: the new file is uploaded and the plugin's uses
point at it, the old file staying until you delete it. Where a use names the file by its key, the new file takes that
key, so the `asset:<key>` urls, the listing and your API's answers stay as they are, and every plugin that names the
key shows the new file. An image, Lottie or Rive file's **Delivery** is **With the
release** or **On demand**, downloaded the first time a widget shows it; video and audio (MP4, MP3, filed under
`media/`) are always on demand, and files delivered on demand do not count against the meter
([data guide](../data.md#media-from-plux-storage)). Deleting a file the plugin uses says how many widgets lose
their image. A web image is loaded on the
device; the canvas shows its placeholder. An image named by data as `asset:<key>` is drawn as the image the plugin
lists for that key in `dynamicAssets` where the binding's design-time value names one, and as a placeholder for
any other key, as the device shows its error state ([data guide](../data.md#images-named-by-data)). A video or audio player whose `url` is `asset:<key>` of no listed asset it plays is drawn in its error state. Buttons, chips, checkboxes, radios, switches, sliders and progress
indicators look as Material 3 draws them, their labels and icons in the component's colours, and a button in its own
style where it sets one; a control without an
action is drawn disabled, as it is on the device until you add one, and so is a button whose **enabled** is off — bind
it to a condition, such as whether a choice was made, and the device draws it disabled, running none of its actions,
while the condition is false. Text fields show their decoration — underline,
filled or outlined, the label resting or floating over a value, hint, prefix, suffix, icons, and the helper or error
text, the error in red; search bars are drawn as Material 3's. A page's app bar is its own, with its title, leading
button and actions; navigation bars, rails and tab bars show their selected destination or tab; list tiles, cards and
dividers are drawn as on the device. Cupertino widgets — buttons, switches, sliders, text fields, activity indicators,
navigation and tab bars, segmented controls — are drawn with iOS's colours; choose **Cupertino** as the platform style
under **Preview** and a control marked adaptive is drawn the iOS way. Layer 2 components show their content — money
amounts, card numbers, totals, list items — on their surfaces, as on the device. Charts are drawn from their data;
maps, scanners, videos, audio players, QR codes, animations and native slots show a preview of what the device draws.
The canvas previews with the same layout code the device runs; the device decides. Check anything
that matters with [a paired device](security-and-admin.md#pair-a-device).

## Link screens

Select a widget, open **Actions**, choose the **Event**, the **Target screen** (in this plugin or
another) and **Add link**. Or drag the link handle on the widget to a screen; the keyboard
equivalent is **Link to screen** beside the handle, then choose a screen (screens with the same title are told
apart by their routes). The handle shows on widgets a person acts on — a tap, a press, a choice, a submission, a
finished task — and not on a screen itself; the picker offers those events. If the event already does something you
choose **Replace** or **Add after**.

Point at an arrow and its bundle opens into one lane per link, each titled with its widget and target; a click on a
closed bundle opens it too. A click on a lane selects that link: change its trigger, redirect it, open its source
or target, or remove it. An arrow starts with a dot at its screen and ends with its head at the target, and goes round
the screens and their titles in its way; the arrows of the screen you are working in, and of a screen or target box
you rest the pointer on, light up while the others fade.
Arrows follow a screen while you drag it. Open the **Action graph** for anything a link cannot express:
add built-in, host, function and flow steps and connect their ports; a step says which required inputs it still
lacks. The host's actions and the functions the plugin may call are in the list by their own names, once there are any;
while the plugin may call no function, the list and an `invokeFunction` step say how to get one.
The **State designer** edits
state entries (single value, list or map; in memory, for the session, saved on the device or in
secure storage; sensitive or not), with the default of an entry of one of your own [types](#types) filled in field by
field, and the **JSON editor** edits the document itself with a
comparison against the last published version. Each object and list folds from the gutter, the path of the section
you are in stays at the top while you scroll, and the bar above the text has **Collapse all**, **Expand all**,
**Outline** (the document's top-level parts, folded), **Format** and **Find**. **Apply** writes only a valid document;
closing the editor, or choosing another document, with text you have not applied asks first.

Under **Editors** › **Logic**, **Flows** lists the plugin's named action graphs. **New flow** asks for its name and
whether it holds steps other actions run (`callFlow`, whose step then offers it) or is a **Page guard**, which starts
by letting signed-in users in and showing the page's fallback to everyone else. The sparkle beside **New flow** asks AI
for a new one, and the one beside a flow for a change of it ([working with AI](../ai.md)). A flow opens in the action graph
editor; **Rename** takes every `callFlow` that names it along, and one that is in use cannot be deleted: Studio lists
where it is used instead.

Below them, **Components** lists the components the plugin's own documents hold, each with the **events** it sends to
the places that use it. A component opens its events: **Add event**, its name (`onSelected`) and, if it carries a value,
the type of its **Payload**; a new name takes the component's `emitEvent` steps and the plugin's handlers of the event
along. The button beside a component opens the action graph editor on the component's widgets, where an `emitEvent` step
offers these events. A placed component then offers them wherever a widget offers its own: in the action graph and in
the **Actions** tab.

### Types

Under **Editors** › **Data**, **Types** lists the types the plugin declares. **New type** makes an object, whose fields
each have a name, a type (built in, or another of your types; one, a list or a map; with or without nothing) and may be
sensitive, or an enum, which is a list of values. Everywhere a type is chosen, in the State designer, the data source
designer and a page's parameters, it is offered at once. **Rename** takes everything that names the type along, and a
type that is in use cannot be deleted: Studio lists where it is used instead, and each entry goes there. A plugin's types
and the app's share their names, so no two can have the same one.

## Undo, locks and conflicts

- Every edit goes through one pipeline. `Mod+Z` and `Mod+Shift+Z` undo and redo, including after a
  restore, which is one undo step.
- One person edits a plugin at a time. Others can look around, select and copy; **Request edit**
  asks the holder to hand over, and **Take over** works once the holder has stopped editing. Your
  work up to a takeover is kept as a snapshot.
- A change applies as a whole or not at all. When the server refuses a save (for example a value it does not
  accept), that change is undone in every document it touched, on the server too, and a message says what the
  server refused; nothing is left half saved, and nothing is undone silently. The rolled-back change leaves the
  undo history.
- Changes made while you are offline show as waiting. If the server's version moved, a conflict dialog shows
  where the two versions differ: **Keep mine**, **Take the server's** or **Copy mine as JSON**.
  Autosave is paused until you choose.
- **History** lists snapshots (edit, lock taken over, published, restored). Pick two to compare;
  **Restore** returns the plugin's documents to a snapshot.

See also [Concepts](../concepts.md), [Routing](../routing.md) and [Actions](../actions.md).
