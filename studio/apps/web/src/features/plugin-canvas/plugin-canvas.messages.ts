// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import type { I18n } from "@lingui/core";
import type { Refusal } from "./select/drop-rules.ts";

/** Messages of the plugin canvas (STU-050, STU-056). */
export function pluginCanvasMessages(i18n: I18n) {
  return {
    contextToolbar: i18n._({
      id: "pluginCanvas.contextToolbar",
      message: "Selected widget",
      comment: "Accessible name of the bar of quick actions shown above the selected widget on the canvas.",
    }),
    wrapIn: i18n._({
      id: "pluginCanvas.wrapIn",
      message: "Wrap in",
      comment: "Toolbar menu: wrap the widget in a container.",
    }),
    convertTo: i18n._({
      id: "pluginCanvas.convertTo",
      message: "Convert to",
      comment:
        "Toolbar menu: turn the widget into a related one (a column into a row, a filled button into an outlined one).",
    }),
    addSibling: i18n._({
      id: "pluginCanvas.addSibling",
      message: "Add after",
      comment: "Toolbar menu: add a new widget right after the selected one.",
    }),
    alignInParent: i18n._({
      id: "pluginCanvas.alignInParent",
      message: "Align in row or column",
      comment: "Toolbar menu: how the children of the selected widget's row or column line up across it.",
    }),
    crossAlign: (a: "start" | "center" | "end" | "stretch") =>
      i18n._({
        id: "pluginCanvas.crossAlign",
        message: "{a, select, start {Start} center {Centre} end {End} other {Stretch}}",
        values: { a },
        comment: "A cross-axis alignment of a row's or column's children.",
      }),
    addAction: i18n._({
      id: "pluginCanvas.addAction",
      message: "Add an action",
      comment: "Toolbar button: opens the Actions pane to give the widget an action (what a tap does).",
    }),
    siblingName: (type: string) =>
      i18n._({
        id: "pluginCanvas.siblingName",
        message:
          "{type, select, Text {Text} FilledButton {Button} Icon {Icon} SizedBox {Space} Divider {Divider} Image {Image} other {Box}}",
        values: { type },
        comment: "A widget the toolbar adds after the selected one.",
      }),
    siblingText: i18n._({
      id: "pluginCanvas.siblingText",
      message: "New text",
      comment: "Starting text of a text added with the toolbar; the user changes it.",
    }),
    siblingButton: i18n._({
      id: "pluginCanvas.siblingButton",
      message: "Button",
      comment: "Starting label of a button added with the toolbar; the user changes it.",
    }),
    paddingHandle: (side: "top" | "right" | "bottom" | "left") =>
      i18n._({
        id: "pluginCanvas.paddingHandle",
        message:
          "{side, select, top {Drag to change the top padding} bottom {Drag to change the bottom padding} left {Drag to change the left padding} other {Drag to change the right padding}}. Alt: both sides; Shift: all sides.",
        values: { side },
        comment: "Tooltip of a handle on the canvas that changes a widget's padding by dragging.",
      }),
    gapHandle: i18n._({
      id: "pluginCanvas.gapHandle",
      message: "Drag to change the gap between the children.",
      comment: "Tooltip of a handle on the canvas that changes a row's or column's spacing by dragging.",
    }),
    inlineText: i18n._({
      id: "pluginCanvas.inlineText",
      message: "Edit text",
      comment: "Accessible name of the field that edits a text in place on the canvas.",
    }),
    inlineSaved: (key: string) =>
      i18n._({
        id: "pluginCanvas.inlineSaved",
        message: "Saved under the translation key {key}.",
        values: { key },
        comment: "Announced after a text edited on the canvas is saved as a translation key.",
      }),
    toolInteract: i18n._({
      id: "pluginCanvas.toolInteract",
      message: "Interact",
      comment:
        "Canvas tool: the screens behave as on a device — scroll lists, switch tabs, open the drawer, follow links — without changing the plugin.",
    }),
    liveOpened: (title: string) =>
      i18n._({
        id: "pluginCanvas.liveOpened",
        message: "Opened {title}.",
        values: { title },
        comment: "Announced when a link is followed with the Interact tool: the canvas shows the screen it opens.",
      }),
    liveRuns: (actions: string) =>
      i18n._({
        id: "pluginCanvas.liveRuns",
        message: "Runs on a device: {actions}.",
        values: { actions },
        comment:
          "Announced when a widget whose actions only a device runs (network calls, functions) is clicked with the Interact tool.",
      }),
    liveHint: i18n._({
      id: "pluginCanvas.liveHint",
      message: "Interact: scroll, switch tabs, open the drawer and follow links. Press V to edit.",
      comment: "Hint shown while the Interact tool is on.",
    }),
    pageKindLabel: i18n._({
      id: "pluginCanvas.pageKindLabel",
      message: "Kind",
      comment:
        "Label of the select in the New screen dialog: a page, a dialog, a bottom sheet or a full-screen dialog.",
    }),
    pageParts: i18n._({
      id: "pluginCanvas.pageParts",
      message: "Page parts",
      comment:
        "Accessible name of the buttons on a selected page that add its app bar, navigation bar, action button or drawer.",
    }),
    addAppBar: i18n._({
      id: "pluginCanvas.addAppBar",
      message: "App bar",
      comment: "Button on a selected page with no app bar: adds one at the top of the page.",
    }),
    addNavigationBar: i18n._({
      id: "pluginCanvas.addNavigationBar",
      message: "Navigation bar",
      comment: "Button on a selected page with no bottom navigation bar: adds one with three destinations.",
    }),
    addActionButton: i18n._({
      id: "pluginCanvas.addActionButton",
      message: "Action button",
      comment: "Button on a selected page with no floating action button: adds one at the bottom end.",
    }),
    addDrawer: i18n._({
      id: "pluginCanvas.addDrawer",
      message: "Drawer",
      comment: "Button on a selected page with no drawer: adds a side drawer (a menu that slides in from the edge).",
    }),
    drawerToggle: (side: "drawer" | "endDrawer", shown: boolean) =>
      i18n._({
        id: "pluginCanvas.drawerToggle",
        message:
          "{side, select, endDrawer {{shown, select, yes {Hide end drawer} other {Show end drawer}}} other {{shown, select, yes {Hide drawer} other {Show drawer}}}}",
        values: { side, shown: shown ? "yes" : "no" },
        comment:
          "Button on a page with a drawer: shows the drawer open on the canvas, or hides it again. The end drawer slides in from the other edge.",
      }),
    partHome: i18n._({
      id: "pluginCanvas.partHome",
      message: "Home",
      comment: "Label of the first destination of a navigation bar or drawer added to a page; the user can change it.",
    }),
    partSearch: i18n._({
      id: "pluginCanvas.partSearch",
      message: "Search",
      comment: "Label of the second destination of a navigation bar added to a page.",
    }),
    partProfile: i18n._({
      id: "pluginCanvas.partProfile",
      message: "Profile",
      comment: "Label of the third destination of a navigation bar added to a page.",
    }),
    partSettings: i18n._({
      id: "pluginCanvas.partSettings",
      message: "Settings",
      comment: "Label of the second entry of a drawer added to a page.",
    }),
    pageKind: (kind: "screen" | "dialog" | "bottomSheet" | "fullscreenDialog") =>
      i18n._({
        id: "pluginCanvas.pageKind",
        message:
          "{kind, select, dialog {Dialog} bottomSheet {Bottom sheet} fullscreenDialog {Full-screen dialog} other {Page}}",
        values: { kind },
        comment: "The kind of a page (a full page, a dialog, a bottom sheet or a full-screen dialog), shown above it.",
      }),
    title: i18n._({
      id: "pluginCanvas.title",
      message: "Plugin canvas",
      comment: "Accessible name of the canvas that shows all screens of a plugin.",
    }),
    screens: i18n._({
      id: "pluginCanvas.screens",
      message: "Screens in navigation order",
      comment: "Label of the list of the plugin's screens, in the order the navigation flow reaches them.",
    }),
    overflow: (name: string) =>
      i18n._({
        id: "pluginCanvas.overflow",
        message: "{name}: content beyond the screen",
        values: { name },
        comment: "Describes the translucent region below a screen that holds content taller than the device screen.",
      }),
    selectionNone: i18n._({
      id: "pluginCanvas.selectionNone",
      message: "Nothing selected",
      comment: "Announced to screen readers when the canvas selection becomes empty.",
    }),
    selectionOne: (name: string) =>
      i18n._({
        id: "pluginCanvas.selectionOne",
        message: "{name} selected",
        values: { name },
        comment: "Announced to screen readers when one element is selected on the canvas.",
      }),
    selectionMany: (count: number) =>
      i18n._({
        id: "pluginCanvas.selectionMany",
        message: "{count, plural, one {# element selected} other {# elements selected}}",
        values: { count },
        comment: "Announced to screen readers when several elements are selected on the canvas.",
      }),
    wrapCommand: i18n._({
      id: "pluginCanvas.command.wrap",
      message: "Wrap selection in a column",
      comment: "Command that wraps the selected canvas elements in a new column.",
    }),
    unwrapCommand: i18n._({
      id: "pluginCanvas.command.unwrap",
      message: "Unwrap selection",
      comment: "Command that replaces the selected container on the canvas by its children.",
    }),
    experimentCommand: i18n._({
      id: "pluginCanvas.command.experiment",
      message: "Create experiment from selection",
      comment: "Command that opens the experiment wizard with the selected canvas elements as the subject.",
    }),
    a11yView: i18n._({
      id: "pluginCanvas.a11yView",
      message: "Accessibility view",
      comment: "Toggle that marks focus order, small touch targets and low-contrast texts on the screens.",
    }),
    a11yTarget: (w: number, h: number, min: number) =>
      i18n._({
        id: "pluginCanvas.a11yTarget",
        message: "{w} × {h}, under {min}",
        values: { w, h, min },
        comment: "A touch target smaller than the minimum, e.g. 32 × 32, under 48.",
      }),
    a11yContrast: (ratio: string, needed: string) =>
      i18n._({
        id: "pluginCanvas.a11yContrast",
        message: "Contrast {ratio}:1, needs {needed}:1",
        values: { ratio, needed },
        comment: "A text whose colour does not stand out enough from its background.",
      }),
    l10nView: i18n._({
      id: "pluginCanvas.l10nView",
      message: "Localisation view",
      comment: "Toggle that marks missing translations, untranslated texts and overflowing texts on the screens.",
    }),
    l10nMissing: (locale: string) =>
      i18n._({
        id: "pluginCanvas.l10nMissing",
        message: "Missing in {locale}",
        values: { locale },
        comment:
          "Canvas mark: the text's translation key has no message in the previewed locale, e.g. Missing in de-DE.",
      }),
    l10nLiteral: i18n._({
      id: "pluginCanvas.l10nLiteral",
      message: "Not translated",
      comment: "Canvas mark: a text written in the page itself rather than as a translation key.",
    }),
    l10nOverflow: i18n._({
      id: "pluginCanvas.l10nOverflow",
      message: "Overflows",
      comment: "Canvas mark: the text does not fit its box in the previewed locale.",
    }),
    costNodes: (nodes: number, limit: number) =>
      i18n._({
        id: "pluginCanvas.costNodes",
        message: "{nodes} of {limit} nodes",
        values: { nodes, limit },
        comment: "Under a screen: its widgets against the page's node budget, e.g. 142 of 5000 nodes.",
      }),
    costTitle: (warning: number, limit: number) =>
      i18n._({
        id: "pluginCanvas.costTitle",
        message: "The compiler reports a page above {warning} nodes; {limit} is the most a page may hold.",
        values: { warning, limit },
        comment: "Tooltip of a screen's node count: the page budget from the limits registry.",
      }),
    costTimelines: (running: number, limit: number) =>
      i18n._({
        id: "pluginCanvas.costTimelines",
        message: "{running, plural, one {# timeline runs} other {# timelines run}} at once, more than {limit}",
        values: { running, limit },
        comment:
          "Under a screen: more timelines autoplay or follow a scroll than the compiler accepts without a warning.",
      }),
    costErrors: (n: number) =>
      i18n._({
        id: "pluginCanvas.costErrors",
        message: "{n, plural, one {# error} other {# errors}}",
        values: { n },
        comment: "Under a screen: the errors of its page document.",
      }),
    costWarnings: (n: number) =>
      i18n._({
        id: "pluginCanvas.costWarnings",
        message: "{n, plural, one {# warning} other {# warnings}}",
        values: { n },
        comment: "Under a screen: the warnings of its page document.",
      }),
    badgesView: i18n._({
      id: "pluginCanvas.badgesView",
      message: "Badges on every widget",
      comment:
        "Toggle that shows every widget's event, binding and component badges, not only the hovered and selected widget's.",
    }),
    sizesView: i18n._({
      id: "pluginCanvas.sizesView",
      message: "Size classes view",
      comment: "Toggle that marks each screen's window size class and the widgets that change with it.",
    }),
    sizeClassName: {
      compact: i18n._({
        id: "pluginCanvas.sizeCompact",
        message: "Compact",
        comment: "Window size class below 600 dp.",
      }),
      medium: i18n._({
        id: "pluginCanvas.sizeMedium",
        message: "Medium",
        comment: "Window size class from 600 to 839 dp.",
      }),
      expanded: i18n._({
        id: "pluginCanvas.sizeExpanded",
        message: "Expanded",
        comment: "Window size class from 840 dp.",
      }),
    },
    sizeScreen: (sizeClass: string, width: number) =>
      i18n._({
        id: "pluginCanvas.sizeScreen",
        message: "{sizeClass} · {width} dp",
        values: { sizeClass, width },
        comment: "Tag over a screen: its window size class and width, e.g. Medium · 673 dp.",
      }),
    sizeLayer: (sizeClass: string, props: string) =>
      i18n._({
        id: "pluginCanvas.sizeLayer",
        message: "{sizeClass}: {props}",
        values: { sizeClass, props },
        comment: "Canvas mark: the props a size class changes on this widget, e.g. Medium: padding, width.",
      }),
    sizeOnly: (sizeClasses: string) =>
      i18n._({
        id: "pluginCanvas.sizeOnly",
        message: "Only {sizeClasses}",
        values: { sizeClasses },
        comment: "Canvas mark: the widget is shown only in these size classes, e.g. Only Medium, Expanded.",
      }),
    sizeFold: i18n._({
      id: "pluginCanvas.sizeFold",
      message: "Crosses the fold",
      comment: "Canvas mark on a foldable: a control or image sits across the display's fold.",
    }),
    adaptiveNavigation: i18n._({
      id: "pluginCanvas.adaptiveNavigation",
      message: "Make navigation adaptive",
      comment: "Toolbar button on a navigation bar: a navigation rail replaces it on medium and expanded screens.",
    }),
    duplicateCommand: i18n._({
      id: "pluginCanvas.command.duplicate",
      message: "Duplicate selection",
      comment: "Command that copies the selected canvas elements right after themselves.",
    }),
    empty: i18n._({
      id: "pluginCanvas.empty",
      message: "This plugin has no screens yet.",
      comment: "Shown on the plugin canvas when the plugin has no screens.",
    }),
    loading: i18n._({
      id: "pluginCanvas.loading",
      message: "Loading screens",
      comment: "Shown while the plugin's screens load.",
    }),
    failed: i18n._({
      id: "pluginCanvas.failed",
      message: "The screens could not be loaded.",
      comment: "Shown when loading the plugin's screens failed.",
    }),
    preview: i18n._({
      id: "pluginCanvas.preview",
      message: "Preview",
      comment:
        "Button of the plugin canvas's top bar that opens the preview switches (device frame, theme, locale, text scale).",
    }),
    actionBar: i18n._({
      id: "pluginCanvas.actionBar",
      message: "Canvas actions",
      comment: "Accessible name of the toolbar under the plugin canvas.",
    }),
    backToApp: (app: string) =>
      i18n._({
        id: "pluginCanvas.backToApp",
        message: "Back to {app}",
        values: { app },
        comment: "Link at the start of the plugin canvas's top bar to the app canvas.",
      }),
    nothingSelected: i18n._({
      id: "pluginCanvas.nothingSelected",
      message: "Nothing selected",
      comment: "Status in the plugin canvas's top bar when no widget is selected.",
    }),
    oneSelected: (type: string) =>
      i18n._({
        id: "pluginCanvas.oneSelected",
        message: "{type} selected",
        values: { type },
        comment: "Status in the plugin canvas's top bar: one widget of this type is selected.",
      }),
    send: i18n._({
      id: "pluginCanvas.send",
      message: "Send",
      comment: "Short visible label of the top bar's Send to device button; its accessible name is the full phrase.",
    }),
    publish: i18n._({
      id: "pluginCanvas.publish",
      message: "Publish",
      comment: "Primary button of the canvas action bar that opens the release flow.",
    }),
    undo: i18n._({
      id: "pluginCanvas.undo",
      message: "Undo",
      comment: "Button that undoes the last edit.",
    }),
    redo: i18n._({
      id: "pluginCanvas.redo",
      message: "Redo",
      comment: "Button that repeats the last undone edit.",
    }),
    currentScreen: i18n._({
      id: "pluginCanvas.currentScreen",
      message: "Current screen",
      comment: "Accessible name of the select that chooses the screen the screen actions apply to.",
    }),
    newScreen: i18n._({
      id: "pluginCanvas.newScreen",
      message: "New screen",
      comment: "Button and command that create a blank screen.",
    }),
    duplicateScreen: i18n._({
      id: "pluginCanvas.duplicateScreen",
      message: "Duplicate screen",
      comment: "Command that copies the current screen.",
    }),
    experimentOnScreen: i18n._({
      id: "pluginCanvas.experimentOnScreen",
      message: "Create experiment on this screen",
      comment:
        "Screen menu item: opens the experiment wizard to show some devices full copies of this screen at its route (STU-103).",
    }),
    variantScreen: (title: string, variant: string, experiment: string) =>
      i18n._({
        id: "pluginCanvas.variantScreen",
        message: "{title} · variant {variant} of {experiment}",
        comment:
          "Name of a screen that is a page experiment's variant page in the screen picker: the screen it varies, the variant and the experiment.",
        values: { title, variant, experiment },
      }),
    renameScreen: i18n._({
      id: "pluginCanvas.renameScreen",
      message: "Rename screen",
      comment: "Command that renames the current screen.",
    }),
    deleteScreen: i18n._({
      id: "pluginCanvas.deleteScreen",
      message: "Delete screen",
      comment: "Command that deletes the current screen.",
    }),
    screenTitle: i18n._({
      id: "pluginCanvas.screenTitle",
      message: "Screen title",
      comment: "Label of the text field that names a screen.",
    }),
    untitled: i18n._({
      id: "pluginCanvas.untitled",
      message: "New screen",
      comment: "Default title of a newly created screen.",
    }),
    copySuffix: i18n._({
      id: "pluginCanvas.copySuffix",
      message: "(copy)",
      comment: "Appended to the title of a duplicated screen.",
    }),
    create: i18n._({
      id: "pluginCanvas.create",
      message: "Create",
      comment: "Button that confirms creating a screen.",
    }),
    rename: i18n._({
      id: "pluginCanvas.rename",
      message: "Rename",
      comment: "Button that confirms renaming a screen.",
    }),
    cancel: i18n._({
      id: "pluginCanvas.cancel",
      message: "Cancel",
      comment: "Button that closes a dialog without changing anything.",
    }),
    close: i18n._({
      id: "pluginCanvas.close",
      message: "Close",
      comment: "Accessible name of the close button of a dialog.",
    }),
    delete: i18n._({
      id: "pluginCanvas.delete",
      message: "Delete",
      comment: "Button that confirms deleting a screen.",
    }),
    blockedEntry: i18n._({
      id: "pluginCanvas.blockedEntry",
      message: "This is the plugin's entry page. Choose another entry page before deleting it.",
      comment: "Reason a screen cannot be deleted.",
    }),
    blockedNavigate: (title: string) =>
      i18n._({
        id: "pluginCanvas.blockedNavigate",
        message: "The screen {title} navigates to it. Remove that step first.",
        values: { title },
        comment: "Reason a screen cannot be deleted: another screen navigates to it.",
      }),
    blockedTitle: i18n._({
      id: "pluginCanvas.blockedTitle",
      message: "This screen cannot be deleted",
      comment: "Heading of the dialog that lists what blocks deleting a screen.",
    }),
    confirmDelete: (title: string) =>
      i18n._({
        id: "pluginCanvas.confirmDelete",
        message: "Delete {title}? Its document is removed from the draft.",
        values: { title },
        comment: "Question that asks to confirm deleting a screen.",
      }),
    ghostLinks: (count: number) =>
      i18n._({
        id: "pluginCanvas.ghostLinks",
        message: "{count, plural, one {# link} other {# links}}",
        values: { count },
        comment:
          "Number of navigate actions of this plugin that lead to a ghost screen or native route, drawn on its card.",
      }),
    ghostLeaveTitle: i18n._({
      id: "pluginCanvas.ghostLeaveTitle",
      message: "Open another plugin?",
      comment: "Title of the confirmation that opens the canvas of the plugin a ghost screen belongs to.",
    }),
    ghostLeaveBody: (screen: string) =>
      i18n._({
        id: "pluginCanvas.ghostLeaveBody",
        message:
          "{screen} belongs to another plugin. Your changes here are saved. Leave this canvas and open that screen?",
        values: { screen },
        comment: "Body of the confirmation that opens the canvas of the plugin a ghost screen belongs to.",
      }),
    ghostOpen: i18n._({
      id: "pluginCanvas.ghostOpen",
      message: "Open screen",
      comment: "Button that leaves this plugin's canvas and opens the ghost screen on its own plugin's canvas.",
    }),
    ghostStay: i18n._({
      id: "pluginCanvas.ghostStay",
      message: "Stay here",
      comment: "Button that closes the confirmation and keeps the current canvas.",
    }),
    ghostPulse: (screen: string) =>
      i18n._({
        id: "pluginCanvas.ghostPulse",
        message: "Showing {screen}",
        values: { screen },
        comment: "Announced to screen readers when the canvas pans to a screen and highlights it.",
      }),
    offline: i18n._({
      id: "pluginCanvas.offline",
      message: "You are offline. Nothing was changed; try again when the connection is back.",
      comment: "Shown when a screen action needs the server and the browser is offline.",
    }),
    pendingSave: i18n._({
      id: "pluginCanvas.pendingSave",
      message: "This screen has unsaved changes. Wait until they are saved, then try again.",
      comment: "Shown when a screen cannot be deleted while edits are waiting to be saved.",
    }),
    writeFailed: i18n._({
      id: "pluginCanvas.writeFailed",
      message: "The server did not accept the change.",
      comment: "Shown when a screen action failed.",
    }),
    screenMenu: i18n._({
      id: "pluginCanvas.screenMenu",
      message: "Screen menu",
      comment: "Accessible name of the button that opens the menu of actions on the current screen.",
    }),
    moveScreen: i18n._({
      id: "pluginCanvas.moveScreen",
      message: "Move to plugin",
      comment: "Menu entry and command that move the current screen, with its links, to another plugin (D23).",
    }),
    move: i18n._({
      id: "pluginCanvas.move",
      message: "Move",
      comment: "Button that confirms moving a screen to the chosen plugin.",
    }),
    moveTarget: i18n._({
      id: "pluginCanvas.moveTarget",
      message: "Target plugin",
      comment: "Label of the choice of the plugin a screen moves to.",
    }),
    moveRefused: (reason: string) =>
      i18n._({
        id: "pluginCanvas.moveRefused",
        message: "The screen cannot move: {reason}",
        values: { reason },
        comment: "Shown when a move to another plugin is refused; reason is one of the moveReason messages.",
      }),
    moveReasonEntry: i18n._({
      id: "pluginCanvas.moveReasonEntry",
      message: "it is the entry screen; choose another entry first.",
      comment: "Reason a screen cannot move: it is its plugin's entry (STU-071).",
    }),
    moveReasonKey: i18n._({
      id: "pluginCanvas.moveReasonKey",
      message: "the target plugin already has a screen with this key.",
      comment: "Reason a screen cannot move: the key is taken in the target plugin.",
    }),
    moveReasonPrivate: i18n._({
      id: "pluginCanvas.moveReasonPrivate",
      message: "it uses a component that is private to this plugin.",
      comment: "Reason a screen cannot move: it uses a component that is not exported.",
    }),
    moveReason: (reason: "entry" | "key-taken" | "private-component" | "unknown" | "same-plugin") => {
      switch (reason) {
        case "entry":
          return i18n._({
            id: "pluginCanvas.moveReasonEntry",
            message: "it is the entry screen; choose another entry first.",
            comment: "Reason a screen cannot move: it is its plugin's entry (STU-071).",
          });
        case "key-taken":
          return i18n._({
            id: "pluginCanvas.moveReasonKey",
            message: "the target plugin already has a screen with this key.",
            comment: "Reason a screen cannot move: the key is taken in the target plugin.",
          });
        case "private-component":
          return i18n._({
            id: "pluginCanvas.moveReasonPrivate",
            message: "it uses a component that is private to this plugin.",
            comment: "Reason a screen cannot move: it uses a component that is not exported.",
          });
        default:
          return i18n._({
            id: "pluginCanvas.moveReasonOther",
            message: "the screen or the target is unknown.",
            comment: "Reason a screen cannot move: the screen or the target plugin could not be found.",
          });
      }
    },
    changeRefused: i18n._({
      id: "pluginCanvas.changeRefused",
      message: "The change was not applied because a document changed meanwhile. Nothing was written.",
      comment: "Shown when an atomic change across documents is refused by the server; nothing was written.",
    }),
    redirectTitle: i18n._({
      id: "pluginCanvas.redirectTitle",
      message: "Redirect links",
      comment: "Title of the dialog that chooses the screen links are redirected to.",
    }),
    redirectTarget: i18n._({
      id: "pluginCanvas.redirectTarget",
      message: "New target screen",
      comment: "Label of the choice of the screen links are redirected to.",
    }),
    redirect: i18n._({
      id: "pluginCanvas.redirect",
      message: "Redirect",
      comment: "Button that confirms redirecting links to the chosen screen.",
    }),
    deleteConfirmAction: i18n._({
      id: "pluginCanvas.deleteConfirmAction",
      message: "Delete screen",
      comment:
        "Label of the destructive button of the type-to-confirm dialog that deletes a screen of an app with a production release.",
    }),
    deleteProductionNote: (name: string) =>
      i18n._({
        id: "pluginCanvas.deleteProductionNote",
        message: "{name} is part of an app with a production release. Deleting it changes the next release.",
        values: { name },
        comment: "Explains why deleting a screen needs typing its name (STU-074).",
      }),
    laneTitle: (title: string) =>
      i18n._({
        id: "pluginCanvas.laneTitle",
        message: "Link: {title}",
        values: { title },
        comment: "Title of the dialog of one navigation link picked on the canvas; title names source and target.",
      }),
    laneRedirect: i18n._({
      id: "pluginCanvas.laneRedirect",
      message: "Redirect to another screen",
      comment: "Button that points the picked link at another screen (STU-046).",
    }),
    laneRemove: i18n._({
      id: "pluginCanvas.laneRemove",
      message: "Remove link",
      comment: "Button that removes the picked navigation link (STU-046).",
    }),
    laneReadOnly: i18n._({
      id: "pluginCanvas.laneReadOnly",
      message: "Take the editing lock to change this link.",
      comment: "Shown in the dialog of a picked link when the plugin cannot be edited.",
    }),
    laneUnavailable: i18n._({
      id: "pluginCanvas.laneUnavailable",
      message: "This link is not set directly on a widget event, so it cannot be changed here.",
      comment: "Shown when a picked link cannot be redirected or removed from the canvas.",
    }),
    deleteSelection: i18n._({
      id: "pluginCanvas.deleteSelection",
      message: "Delete",
      comment: "Command and context-menu item that deletes the selected widgets from their screen.",
    }),
    selectParent: i18n._({
      id: "pluginCanvas.selectParent",
      message: "Select parent",
      comment: "Context-menu item that selects the widget around the selected one.",
    }),
    selectChildren: i18n._({
      id: "pluginCanvas.selectChildren",
      message: "Select first child",
      comment: "Context-menu item that selects the first widget inside the selected one.",
    }),
    zoomToSelection: i18n._({
      id: "pluginCanvas.zoomToSelection",
      message: "Zoom to selection",
      comment: "Context-menu item that zooms and pans the canvas so the selection fills the view.",
    }),
    zoomToScreen: i18n._({
      id: "pluginCanvas.zoomToScreen",
      message: "Zoom to screen",
      comment: "Context-menu item that zooms and pans the canvas so the screen fills the view.",
    }),
    fitAll: i18n._({
      id: "pluginCanvas.fitAll",
      message: "Fit all screens",
      comment: "Context-menu item that zooms the canvas out so every screen is in view.",
    }),
    canvasMenu: i18n._({
      id: "pluginCanvas.canvasMenu",
      message: "Canvas actions",
      comment: "Accessible name of the menu a secondary click opens on the plugin canvas.",
    }),
    dropRefused: (reason: Refusal, type: string, parent: string) => dropRefusalMessage(i18n, reason, type, parent),
    dropNotice: (reason: string) => dropNoticeMessage(i18n, reason),
    positionsFailed: i18n._({
      id: "pluginCanvas.positionsFailed",
      message: "The screen's new place could not be saved. It is back where it was.",
      comment:
        "Shown when the server refused to save a screen's move on the canvas; a move made offline or during an outage is kept and saved later.",
    }),
    unbuiltWidget: (type: string, reason: string) =>
      i18n._({
        id: "pluginCanvas.unbuiltWidget",
        message: "The canvas could not draw this {type} as a device does, so it shows a stand-in: {reason}",
        values: { type, reason },
        comment:
          "Problems list: the canvas failed to lay out a widget the way Flutter does and drew a placeholder or an approximation instead. {type} is the widget type (Column, AppBar); {reason} is the technical cause, in English.",
      }),
    unboundedFlex: (type: string) =>
      i18n._({
        id: "pluginCanvas.unboundedFlex",
        message:
          "This {type} has Expanded or Flexible children but no limit along its axis, as inside a scroll view: a debug build on the device reports an error and draws nothing, while the canvas and release builds lay them out as not flexible. Remove the Expanded or Flexible, or give the {type} a limited size.",
        values: { type },
        comment:
          "Problems list: a Row, Column or Flex whose flexible children (Expanded, Flexible) get no space to share because its height or width is unbounded, for example inside a scroll view. Flutter's debug builds fail on it; release builds and the canvas lay the children out at their own size. {type} is the widget type (Column, Row, Flex); Expanded and Flexible are widget names and stay in English.",
      }),
    unsizedWidget: (type: string) =>
      i18n._({
        id: "pluginCanvas.unsizedWidget",
        message:
          "This {type} has no limit on its size here, as inside a scroll view, and a device then shows the whole page blank. Give it a width and height, for example with a SizedBox around it. For a Stack, a child that is not positioned also gives it a size.",
        values: { type },
        comment:
          "Problems list: a widget that takes all the space it gets stands where the space has no end, for example a Stack with only positioned children, or a sideways list, inside a scroll view. The canvas draws it small; Flutter on a device cannot lay the page out. {type} is the widget type (Stack, ListView); SizedBox and Stack are widget names and stay in English.",
      }),
    flexOverflow: (widget: string, side: string, pixels: number, width: number, height: number) =>
      i18n._({
        id: "pluginCanvas.flexOverflow",
        message:
          "{widget} overflows by {pixels} px at the {side, select, bottom {bottom} right {right} other {edge}} in the {width} × {height} frame",
        values: { widget, side, pixels, width, height },
        comment:
          "Problems list: the children of a Row, Column or Flex are larger than its box along its axis, so the canvas cuts them at the box's edge, where a debug build on a device paints yellow and black stripes. {widget} is the widget type (Column, Row); {pixels} is a whole number of logical pixels; {side} is bottom or right; {width} × {height} is the size of the device frame the canvas draws in, in logical pixels.",
      }),
    rangeOverflow: (o: {
      readonly widget: string;
      readonly side: string;
      readonly pixels: number;
      readonly where: string;
      readonly limit: number;
      readonly devices: string;
      readonly scale: string;
      readonly moreAt: string;
    }) =>
      i18n._({
        id: "pluginCanvas.rangeOverflow",
        message:
          "{widget} overflows by up to {pixels} px at the {side, select, bottom {bottom} right {right} other {edge}} {where, select, every {on every device checked} narrow {on screens narrower than {limit} dp ({devices})} short {on screens shorter than {limit} dp ({devices})} other {on {devices}}}{scale, select, none {} other { at text {scale}× and above}}{moreAt, select, none {} other {, and on more screens at text {moreAt}×}}",
        values: o,
        comment:
          "Problems list: Studio laid the screen out on several reference phones (and tablets) at the normal and the largest text size, and the children of a Row, Column or Flex are larger than its box on some of them, so a device cuts them off (a debug build paints yellow and black stripes there). {widget} is the widget type (Column, Row); {pixels} is the largest overflow in logical pixels; {side} is bottom or right; {where} says where it happens: on every device checked, on screens narrower or shorter than {limit} logical pixels (dp), or on the devices named; {devices} lists device names, such as Small Android phone and iPhone SE. {scale} is the smallest text size, a factor such as 1.3, from which it happens, or none when it happens at the normal size; {moreAt} is the largest text size, a factor such as 2, at which more screens are affected, or none. Keep the select keywords (none, every, narrow, short) untranslated.",
      }),
    rangeCurrentFrame: (width: number, height: number) =>
      i18n._({
        id: "pluginCanvas.rangeCurrentFrame",
        message: "the current {width} × {height} frame",
        values: { width, height },
        comment:
          "Problems list: names the device frame the canvas is drawn in when it is none of the presets, in a list of devices on which a Row or Column overflows. {width} × {height} is its size in logical pixels.",
      }),
  };
}

/**
 * Why a dragged widget cannot go where it is (PC-20), in a few words: `type` is the dragged widget, `parent` the widget
 * the refusal is about. Shared by the canvas and the Layers tree.
 */
export function dropRefusalMessage(i18n: I18n, reason: Refusal, type: string, parent: string): string {
  return i18n._({
    id: "pluginCanvas.dropRefused",
    message:
      "{reason, select, needsScrollView {{type} needs a CustomScrollView} needsFlex {{type} needs a Row, Column or Flex} needsStack {{type} needs a Stack} full {{parent} is full} offScreen {Drop it on a screen} other {{type} can't go here}}",
    values: { reason, type, parent },
    comment:
      "Why a dragged widget cannot be dropped where the pointer is, shown beside it; widget names such as Row stay in English.",
  });
}

/** What a refused drop says once let go: nothing changed, and why. */
export function dropNoticeMessage(i18n: I18n, reason: string): string {
  return i18n._({
    id: "pluginCanvas.dropNotice",
    message: "Not dropped: {reason}",
    values: { reason },
    comment: "Shown for a moment where a widget was let go but could not be dropped; {reason} says why.",
  });
}
