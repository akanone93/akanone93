<!--
SPDX-FileCopyrightText: 2026 Plux contributors
SPDX-License-Identifier: Apache-2.0
-->

# Changelog

## Unreleased

- **A `Stepper`'s step numbers are whole at large text sizes (WGT-020, A11Y-005, build log #516):** at 200 % text size the circle's fixed 24 pixels cut the number. The circle now grows with the text size, a document's `stepIconWidth` and `stepIconHeight` with it, up to the 80 pixels Flutter allows. At 100 % and below nothing changes.
- **A `Stepper` can hide Flutter's Continue and Cancel (WGT-020, build log #489):** a Stepper always drew the default controls below its open step, so a page that moves through its steps with its own button (nb-identity) showed two Continue buttons, and small steppers gave the controls their width. The new prop `controls` (`StepperControls`, Stepper revision 2, runtime 0.6.0) keeps them with `default` and builds none with `none`; `onStepTapped` still fires, and `onStepContinue` and `onStepCancel` fire only from the default controls.
- **An `ImageGallery` with one invalid image keeps its other pages (WGT-020, build log #492):** the gallery decoded `images` all or nothing, so one source the release could not resolve made the whole list missing; the node failed with PLX-4001 and the page showed the fallback panel. An item that does not decode is now a broken-image page, like one that fails to load, so the page count and indicators stay right, and the node reports it once (PLX-4002). A value that is not a list is still missing.
- **`RatingInput` writes its stars in the plural of the locale (WGT-020, I18N-004, build log #486):** under German the star buttons read "2 Stern" to "5 Stern", because the component joined the number to one word. With no `starLabel` of its own the document now gets the plural runtime string `plux.rating.stars` ("2 Sterne"); a `starLabel` is kept as given.
- **A countdown writes its units in the locale (WGT-020, I18N-004, build log #481):** `CountdownTimer` and `PromoBanner` wrote "135d 08:22:58" in every locale; the day, hour, minute and second units now come from the runtime strings (`plux.countdown.*`), "135 T 08:22:58" in German.
- **A `PromoBanner` countdown writes days (WGT-020, build log #452):** the banner always wrote the time left as hours, minutes and seconds, so an offer ending in 80 days read "1935:59:07". From a day left it now writes days as `CountdownTimer`'s `dhms` format does ("80d 15:59:07"), with the same formatting; below a day it still reads "23:08:34".
- **A date picker with no initial date opens within its years (WGT-020, build log #425):** a `CupertinoDatePicker` in the date or month-year mode opened at 1 January 2000 when the document gave no initial date, even below its `minimumYear`, which Flutter refuses, and the page showed an error. The opening date is now kept within `minimumYear` and `maximumYear` in those modes, then within `minimumDate` and `maximumDate`.
- **A shrink-wrapped `ReorderableListView` lays out in a scroll view (WGT-020, build log #418):** the overlay the list's dragged item is drawn in sized itself to the space it was given, and inside a page's scroll view, where the height is not limited, it failed with "Overlay was given infinite constraints" and took the whole page down with it. The list now sizes the overlay there; with a limited height nothing changes.

## 0.1.0

- First version. The Layer 2 components of the catalogue catch-up that most apps do not use
  (forms and lists, commerce, campaigns, ratings, uploads, and the money and locale
  components) and the Layer 1 widgets that pull large parts of the Flutter framework into a
  build (`Table`, `ReorderableListView`, `NestedScrollView`, `DataTable`, `Stepper`,
  `SearchBar`, `SearchAnchor`, `Autocomplete`, `CalendarDatePicker`, `NavigationRail`,
  `CupertinoPicker`, `CupertinoDatePicker`, `CupertinoContextMenu`, `Draggable`,
  `DragTarget`, `InteractiveViewer`) moved out of `plux_flutter` 0.5.0 to keep its size within
  `RT-061` (`RT-060`). Register `PluxComponents()` in `PluxConfig.widgetPackages`.
