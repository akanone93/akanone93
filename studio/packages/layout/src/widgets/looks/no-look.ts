// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

// The properties a still picture of a screen cannot show, each with why. A
// property belongs here only when the widget looks the same at rest whatever
// it is set to; one the canvas should draw and does not is a gap (`gaps/`).

/** Property names that have no look on any widget. */
const everywhere: readonly { readonly why: string; readonly names: readonly string[] }[] = [
  {
    why: "seen only while the widget is touched, hovered or focused",
    names: [
      "autofocus",
      "behavior",
      "canRequestFocus",
      "enableHapticFeedback",
      "enableFeedback",
      "enableTapToDismiss",
      "excludeFromSemantics",
      "focusColor",
      "focusElevation",
      "highlightColor",
      "highlightElevation",
      "hitTestBehavior",
      "hoverColor",
      "hoverDuration",
      "hoverElevation",
      "mouseCursor",
      "overlayColor",
      "pressElevation",
      "pressedOpacity",
      "splashColor",
      "splashFactory",
      "splashRadius",
      "transformHitTests",
      "triggerMode",
    ],
  },
  {
    why: "read by assistive technology only",
    names: [
      "addSemanticIndexes",
      "alwaysIncludeSemantics",
      "excludeHeaderSemantics",
      "isSemanticButton",
      "semanticChildCount",
      "semanticContainer",
      "semanticIndexOffset",
      "semanticLabel",
      "semanticsIdentifier",
      "semanticsLabel",
      "semanticsValue",
      "useDefaultSemanticsOrder",
    ],
  },
  {
    why: "how a change moves, not what it ends in",
    names: [
      "curve",
      "duration",
      "firstCurve",
      "reverseCurve",
      "reverseDuration",
      "secondCurve",
      "sizeCurve",
      "switchInCurve",
      "switchOutCurve",
    ],
  },
  {
    why: "how a gesture scrolls or drags, and what a list keeps alive outside the screen",
    names: [
      "addAutomaticKeepAlives",
      "addRepaintBoundaries",
      "dragStartBehavior",
      "keyboardDismissBehavior",
      "physics",
      "primary",
      "scrollPhysics",
    ],
  },
  {
    why: "how fine the device samples edges and pictures",
    names: ["filterQuality", "gaplessPlayback", "isAntiAlias"],
  },
  {
    why: "what the keyboard and the text input do",
    names: [
      "autocorrect",
      "autofillHints",
      "enableIMEPersonalizedLearning",
      "enableInlinePrediction",
      "enableInteractiveSelection",
      "enableSuggestions",
      "keyboardAppearance",
      "hintLocales",
      "keyboardType",
      "maxLengthEnforcement",
      "scrollPadding",
      "selectAllOnFocus",
      "smartDashesType",
      "smartQuotesType",
      "stylusHandwritingEnabled",
      "textCapitalization",
      "textInputAction",
    ],
  },
  {
    why: "the text cursor and the selection, which only a focused field has",
    names: [
      "cursorColor",
      "cursorErrorColor",
      "cursorHeight",
      "cursorOpacityAnimates",
      "cursorRadius",
      "cursorWidth",
      "selectionColor",
      "selectionHeightStyle",
      "selectionWidthStyle",
      "showCursor",
    ],
  },
];

const names = new Set(everywhere.flatMap((group) => group.names));

/** Properties without a look on one widget, each with why. */
const onWidget: Readonly<Record<string, Readonly<Record<string, string>>>> = {
  AppBar: {
    scrolledUnderElevation: "applies only while content is scrolled under the bar",
    animateColor: "how the colour changes as content scrolls under the bar",
  },
  SafeArea: { maintainBottomViewPadding: "only differs while the keyboard is up" },
  Scaffold: {
    resizeToAvoidBottomInset: "only differs while the keyboard is up",
    drawerDragStartBehavior: "how a drag on the drawer starts",
    drawerBarrierDismissible: "what a tap on the scrim does",
    drawerEdgeDragWidth: "how wide the edge that opens the drawer by a drag is",
    drawerEnableOpenDragGesture: "whether a drag opens the drawer",
    endDrawerEnableOpenDragGesture: "whether a drag opens the end drawer",
  },
  CupertinoNavigationBar: {
    enableBackgroundFilterBlur: "the blur of what scrolls under the bar; nothing does at rest",
    brightness: "only sets the style of the system's status bar",
    transitionBetweenRoutes: "how the bar moves from one page to the next",
  },
  Tooltip: {
    message: "seen only in the tooltip, which opens on a long press or hover",
    richMessage: "seen only in the tooltip, which opens on a long press or hover",
    constraints: "seen only in the tooltip, which opens on a long press or hover",
    padding: "seen only in the tooltip, which opens on a long press or hover",
    margin: "seen only in the tooltip, which opens on a long press or hover",
    verticalOffset: "seen only in the tooltip, which opens on a long press or hover",
    preferBelow: "seen only in the tooltip, which opens on a long press or hover",
    decoration: "seen only in the tooltip, which opens on a long press or hover",
    textStyle: "seen only in the tooltip, which opens on a long press or hover",
    textAlign: "seen only in the tooltip, which opens on a long press or hover",
    waitDuration: "seen only in the tooltip, which opens on a long press or hover",
    showDuration: "seen only in the tooltip, which opens on a long press or hover",
    exitDuration: "seen only in the tooltip, which opens on a long press or hover",
    ignorePointer: "seen only in the tooltip, which opens on a long press or hover",
  },
  Autocomplete: {
    options: "listed only while the person types",
    optionsMaxHeight: "the height of the list, shown only while the person types",
  },
  SearchAnchor: {
    suggestions: "seen only in the search view, which opens on a tap",
    isFullScreen: "seen only in the search view, which opens on a tap",
    viewHintText: "seen only in the search view, which opens on a tap",
  },
  DropdownMenu: {
    menuHeight: "seen only in the menu, which opens on a tap",
    enableFilter: "seen only in the menu, which opens on a tap",
    enableSearch: "seen only in the menu, which opens on a tap",
    requestFocusOnTap: "seen only in the menu, which opens on a tap",
    selectOnly: "seen only in the menu, which opens on a tap",
    alignmentOffset: "seen only in the menu, which opens on a tap",
    closeBehavior: "seen only in the menu, which opens on a tap",
  },
  Icon: {
    fill: "an axis of a variable icon font; the runtime's Material and Cupertino icon fonts are static",
    weight: "an axis of a variable icon font; the runtime's Material and Cupertino icon fonts are static",
    grade: "an axis of a variable icon font; the runtime's Material and Cupertino icon fonts are static",
    opticalSize: "an axis of a variable icon font; the runtime's Material and Cupertino icon fonts are static",
  },
  Image: {
    cacheWidth: "the size the device decodes the picture at",
    cacheHeight: "the size the device decodes the picture at",
  },
  TextField: {
    readOnly: "only stops typing; Material draws the field as before",
    ignorePointers: "what a tap does",
    onTapAlwaysCalled: "what a tap does",
  },
  TextFormField: {
    readOnly: "only stops typing; Material draws the field as before",
    ignorePointers: "what a tap does",
    onTapAlwaysCalled: "what a tap does",
    autovalidateMode: "when the field is checked, which happens after input",
  },
  CupertinoTextField: {
    clearButtonSemanticLabel: "read by assistive technology only",
  },
  BottomAppBar: { notchMargin: "the runtime sets no shape, so there is no notch" },
  SliverAppBar: {
    elevation: "a bar at rest has none, and one scrolled under takes `scrolledUnderElevation` (3 by default)",
    floating: "what scrolling does; at rest the bar looks the same",
    pinned: "what scrolling does; at rest the bar looks the same",
    snap: "what a released scroll does",
    stretch: "what scrolling past the start does",
    stretchTriggerOffset: "what scrolling past the start does",
  },
  ListTile: { style: "`ListTileStyle` only picks Material 2's title type; the runtime's theme is Material 3" },
  CheckboxListTile: { checkboxSemanticLabel: "read by assistive technology only" },
  ExpansionTile: { maintainState: "whether collapsed children keep their state; they take no room either way" },
  CupertinoListSection: {
    clipBehavior: "a base section's group has square corners, which its rows never overflow",
  },
  CupertinoListTile: { backgroundColorActivated: "the colour while the tile is being tapped" },
  ActionChip: {
    clipBehavior: "a chip's label and icons stay inside its padding, clear of its outline",
    tooltip: "seen only on a long press or hover",
  },
  Chip: {
    clipBehavior: "a chip's label and icons stay inside its padding, clear of its outline",
    deleteButtonTooltipMessage: "seen only on a long press or hover",
  },
  ChoiceChip: {
    clipBehavior: "a chip's label and icons stay inside its padding, clear of its outline",
    tooltip: "seen only on a long press or hover",
  },
  FilterChip: {
    clipBehavior: "a chip's label and icons stay inside its padding, clear of its outline",
    tooltip: "seen only on a long press or hover",
    deleteButtonTooltipMessage: "seen only on a long press or hover",
  },
  InputChip: {
    clipBehavior: "a chip's label and icons stay inside its padding, clear of its outline",
    tooltip: "seen only on a long press or hover",
    deleteButtonTooltipMessage: "seen only on a long press or hover",
  },
  QuantityStepper: {
    step: "how far a tap moves the quantity",
    decreaseLabel: "read by assistive technology, or seen on a long press",
    increaseLabel: "read by assistive technology, or seen on a long press",
  },
  RatingBar: { ofLabel: "read by assistive technology only" },
  RatingInput: { starLabel: "read by assistive technology only" },
  RadioListTile: { toggleable: "what a tap on the selected radio does" },
  // Flutter's default (2023) progress indicators take these and draw nothing for them.
  CircularProgressIndicator: { trackGap: "Flutter draws the gap only on its 2024 indicator" },
  LinearProgressIndicator: {
    stopIndicatorColor: "Flutter draws the stop indicator only on its 2024 indicator",
    stopIndicatorRadius: "Flutter draws the stop indicator only on its 2024 indicator",
    trackGap: "Flutter draws the gap only on its 2024 indicator",
  },
  Slider: { allowedInteraction: "which gestures move the thumb" },
  Radio: { toggleable: "what tapping a selected radio does" },
  IconButton: { tooltip: "seen only on a long press or hover" },
  FloatingActionButton: {
    tooltip: "seen only on a long press or hover",
    enabled: "Flutter draws a disabled button like an enabled one; only its `disabledElevation` differs",
  },
  CupertinoSlider: { divisions: "where a drag snaps; the thumb stays at the value" },
  CupertinoActivityIndicator: { animating: "the spinner stands still in a picture either way" },
  CupertinoSwitch: {
    onLabelColor: "seen only with the iOS On/Off Labels accessibility setting",
    offLabelColor: "seen only with the iOS On/Off Labels accessibility setting",
  },
  PopupMenuButton: {
    items: "seen only in the menu, which opens on a tap",
    initialValue: "seen only in the menu, which opens on a tap",
    elevation: "seen only in the menu, which opens on a tap",
    color: "seen only in the menu, which opens on a tap",
    shadowColor: "seen only in the menu, which opens on a tap",
    surfaceTintColor: "seen only in the menu, which opens on a tap",
    tooltip: "seen only on a long press or hover",
  },
  MenuAnchor: {
    items: "seen only in the menu, which opens on a tap",
    consumeOutsideTap: "what a tap outside the open menu does",
  },
  CupertinoContextMenu: { actions: "seen only after a long press" },
  InkWell: {
    radius: "the shape of the ink, seen only while touched",
    borderRadius: "the shape of the ink, seen only while touched",
    customBorder: "the shape of the ink, seen only while touched",
  },
  RefreshIndicator: {
    displacement: "the indicator appears only while the list is pulled",
    edgeOffset: "the indicator appears only while the list is pulled",
    color: "the indicator appears only while the list is pulled",
    backgroundColor: "the indicator appears only while the list is pulled",
    strokeWidth: "the indicator appears only while the list is pulled",
    elevation: "the indicator appears only while the list is pulled",
  },
  SegmentedButton: {
    multiSelectionEnabled: "what tapping a segment does",
    emptySelectionAllowed: "what tapping the selected segment does",
  },
};

/** Whether `prop` of `widget` has no look of its own. */
export function hasNoLook(widget: string, prop: string): boolean {
  return names.has(prop) || onWidget[widget]?.[prop] !== undefined;
}
