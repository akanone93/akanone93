# End-to-end audit: coverage matrix

Every widget and action of the catalogue, and every data, navigation, interop and platform area, with what tested it. A gap is a gap: nothing here is claimed from reading code alone unless the row says so. Findings are in [findings.md](findings.md). Security findings that are not fixed yet were given to the maintainer directly.

"Device" is the Plux Dev app on a Linux desktop (this session had no phone and no emulator); camera, sharing, attestation and the other checks that need a real phone were not run.

## Summary

| Area | Rows | Results |
|---|---|---|
| Widgets | 208 | 199 pass, 9 built, not run on the device |
| Actions | 58 | 47 pass, 10 built, not run on the device, 1 gap |
| Data sources and state | 23 | 8 partial, 8 built, 5 pass, 1 gap, 1 fixed |
| Navigation | 16 | 10 pass, 3 built, 2 partial, 1 tests only |
| Native interop | 14 | 12 pass, 2 partial |
| Identity, access and tenancy | 13 | 10 partial, 2 gap, 1 pass |
| Releases and delivery | 18 | 6 partial, 5 gap, 3 pass, 3 fixed, 1 fail |
| Device trust, functions and operations | 14 | 10 partial, 3 pass, 1 fail |


## Apps

| App | Topic | Widget types | Actions | Device |
|---|---|---|---|---|
| e2e-a1-habits | habit tracker, motion and gestures | 42 | 9 | pass: installed: release 1 left one page blank (E-A-L18), release 2 came as a delta and shows it |
| e2e-a1-shop | corner shop | 34 | 6 | pass: installed release 1: search, basket, checkout message, Back; sharing needs a phone |
| e2e-l-tea | tea bar, material buttons and menus | 37 | 6 | pass: release 2: from the list to the order, and a web page opened by the system |
| e2e-l-barber | barber shop with an iOS look | 23 | 7 | pass: installed release 1: two service lists, booking with wheels and slider, free time, shop tab |
| e2e-l-magazine | magazine, layout | 45 | 4 | pass: release 1: cover story, contents, Back, German and English |
| e2e-l-coffee-shop | coffee shop, scrolling | 38 | 4 | pass: release 2: favourite, paged beans, error screen |
| e2e-a2-todo | todo list on the local database | 22 | 14 | pass: installed release 1: add, tick, hide, delete, tip, sample task; tasks kept after a restart |
| e2e-a2-chat | chat | 17 | 7 | pass: release 2: list, conversation, send, Back; SSE and WebSocket connected; a message sent without a network went out 2 s after it came back |
| e2e-a2-flows | home automation, long action flows | 12 | 12 | pass: rooms, scenes, evening mode, good night |
| e2e-a2-signup | account opening, every form field | 40 | 10 | pass: release 1: every page from the introduction to the finished account: names, e-mail, phone, country, currency, IBAN, date, signature, password, PIN pad, code, terms; the photo and file pickers need a phone |
| e2e-a2-dashboard | sales dashboard | 30 | 5 | pass: release 3: week, month, year, regions and channels, sorted orders, two orders, packed and Undo |
| e2e-a3-quiz | quiz, dialogs and sheets | 15 | 5 | pass: installed release 1: rules dialog, hint sheet, wrong answer, three questions, result |
| e2e-a3-routine | daily routine, tabs and drawers | 25 | 7 | pass: 8 steps: detail, snackbars, sheet, dialog, Back; no error in the log (dev session) |
| e2e-a3-clinic | clinic booking, guards and links | 15 | 5 | pass: installed release 1: booking in three steps, dialogs, Back twice, appointments |
| e2e-a3-native | field service, inside the host app | 16 | 9 | cannot be released: E-A-x3-02; its host app was run with the plugin of apps/e2e_native instead |
| e2e-b3-bank | bank | 28 | 14 | partly: the login screen; its secure screen needs a phone |
| e2e-functions | city guide with functions | 7 | 3 | pass: release 1: visitor status, walking tours, reserve |
| e2e-b2-invoices | invoices and deliveries, maps | 17 | 3 | pass: installed release 1: list, new invoice, save message, cancel; maps not opened yet |
| e2e-b2-habits | meditation, media | 18 | 3 | pass: release 1: week, Back, mark all, meditate; the players do not play on the desktop, plux_rive is not in the desktop build |
| e2e-release | news reader, the release walk | 15 | 2 | pass: release 3: three articles, profile, sign out message, Back, and the page of the other plugin |


## Widgets

"Canvas" counts the properties that Studio's canvas draws, or that have no look, of all the widget's properties (`looks.test.ts`, E-A-L7). "Panel" counts the controls and options of the properties panel that were pressed one by one.

| Widget | Layer | Apps | Canvas | Panel | Device | Result |
|---|---|---|---|---|---|---|
| ActionChip | layer1 | e2e-l-tea | 18/18 | gap | pass | pass |
| Align | layer1 | e2e-l-magazine | 3/3 | 99 | pass | pass |
| AnimatedAlign | layer1 | e2e-a1-habits | 5/5 | gap | pass | pass |
| AnimatedContainer | layer1 | e2e-a1-habits | 10/13 | 479 | pass | pass |
| AnimatedCrossFade | layer1 | e2e-a1-habits | 6/9 | gap | pass | pass |
| AnimatedOpacity | layer1 | e2e-a1-habits | 4/4 | 89 | pass | pass |
| AnimatedPadding | layer1 | e2e-a1-habits | 3/3 | gap | pass | pass |
| AnimatedPositioned | layer1 | e2e-a1-habits | 8/8 | 107 | pass | pass |
| AnimatedRotation | layer1 | e2e-a1-habits | 5/5 | gap | pass | pass |
| AnimatedScale | layer1 | e2e-a1-habits | 5/5 | 80 | pass | pass |
| AnimatedSize | layer1 | e2e-a1-habits | 3/5 | gap | pass | pass |
| AnimatedSlide | layer1 | e2e-a1-habits | 3/3 | 63 | pass | pass |
| AnimatedSwitcher | layer1 | e2e-a1-habits | 4/4 | gap | pass | pass |
| AppBar | layer1 | e2e-a1-habits, e2e-a1-shop, e2e-l-tea, e2e-l-magazine, e2e-l-coffee-shop, e2e-a2-todo, e2e-a2-chat, e2e-a2-flows, e2e-a2-signup, e2e-a2-dashboard, e2e-a3-quiz, e2e-a3-routine, e2e-a3-clinic, e2e-a3-native, e2e-b3-bank, e2e-functions, e2e-b2-invoices, e2e-b2-habits, e2e-release | 24/24 | 468 | pass | pass |
| AspectRatio | layer1 | e2e-l-magazine | 1/1 | gap | pass | pass |
| Autocomplete | layer1 | e2e-l-tea | 4/4 | 90 | pass | pass |
| BackButton | layer1 | e2e-l-tea, e2e-a2-signup, e2e-a2-dashboard | 2/2 | gap | pass | pass |
| BackdropFilter | layer1 | e2e-l-magazine | 0/3 | 113 | pass | pass |
| Badge | layer1 | e2e-a1-shop | 9/9 | gap | pass | pass |
| Baseline | layer1 | e2e-l-magazine | 1/2 | 59 | pass | pass |
| BottomAppBar | layer1 | e2e-l-tea | 8/8 | gap | pass | pass |
| BottomNavigationBar | layer1 | e2e-a3-routine | 12/12 | 556 | pass | pass |
| CalendarDatePicker | layer1 | e2e-a2-signup | 0/4 | gap | pass | pass |
| Card | layer1 | e2e-l-tea, e2e-l-barber, e2e-l-magazine, e2e-l-coffee-shop, e2e-a2-dashboard, e2e-a3-quiz, e2e-a3-routine, e2e-a3-clinic, e2e-b3-bank, e2e-b2-invoices, e2e-b2-habits, e2e-release | 9/9 | 342 | pass | pass |
| Center | layer1 | e2e-l-magazine, e2e-l-coffee-shop, e2e-b3-bank | 2/2 | 60 | pass | pass |
| Checkbox | layer1 | e2e-a2-todo | 17/17 | gap | pass | pass |
| CheckboxListTile | layer1 | e2e-a1-habits, e2e-l-coffee-shop, e2e-a2-signup | 32/32 | 533 | pass | pass |
| Chip | layer1 | e2e-l-tea, e2e-a3-quiz, e2e-a3-routine, e2e-a3-clinic | 18/18 | gap | pass | pass |
| ChoiceChip | layer1 | e2e-a1-shop | 24/24 | 480 | pass | pass |
| CircleAvatar | layer1 | e2e-a2-chat | 7/7 | gap | pass | pass |
| CircularProgressIndicator | layer1 | e2e-l-coffee-shop, e2e-a2-dashboard, e2e-b3-bank | 12/12 | 145 | pass | pass |
| ClipOval | layer1 | e2e-l-magazine | 1/1 | gap | pass | pass |
| ClipRRect | layer1 | e2e-l-magazine | 2/2 | 23 | pass | pass |
| CloseButton | layer1 | e2e-l-tea | 2/2 | gap | pass | pass |
| ColoredBox | layer1 | e2e-l-magazine | 2/2 | gap | pass | pass |
| Column | layer1 | e2e-a1-habits, e2e-a1-shop, e2e-l-tea, e2e-l-barber, e2e-l-magazine, e2e-l-coffee-shop, e2e-a2-todo, e2e-a2-chat, e2e-a2-flows, e2e-a2-signup, e2e-a2-dashboard, e2e-a3-quiz, e2e-a3-routine, e2e-a3-clinic, e2e-a3-native, e2e-b3-bank, e2e-functions, e2e-b2-invoices, e2e-b2-habits, e2e-release | 4/7 | 89 | pass | pass |
| ConstrainedBox | layer1 | e2e-l-magazine | 1/1 | gap | pass | pass |
| Container | layer1 | e2e-l-magazine | 10/12 | 72 | pass | pass |
| CupertinoActivityIndicator | layer1 | e2e-l-barber | 3/3 | gap | pass | pass |
| CupertinoButton | layer1 | e2e-l-barber | 12/12 | gap | pass | pass |
| CupertinoContextMenu | layer1 | e2e-l-barber | 2/2 | gap | pass | pass |
| CupertinoDatePicker | layer1 | e2e-l-barber | 0/12 | gap | pass | pass |
| CupertinoListSection | layer1 | e2e-l-barber | 9/9 | gap | pass | pass |
| CupertinoListTile | layer1 | e2e-l-barber | 5/5 | gap | pass | pass |
| CupertinoNavigationBar | layer1 | e2e-l-barber | 4/8 | gap | pass | pass |
| CupertinoPicker | layer1 | e2e-l-barber | 0/9 | gap | pass | pass |
| CupertinoSlider | layer1 | e2e-l-barber | 6/6 | gap | pass | pass |
| CupertinoSlidingSegmentedControl | layer1 | e2e-l-barber | 7/8 | gap | pass | pass |
| CupertinoSwitch | layer1 | e2e-l-barber | 15/15 | gap | pass | pass |
| CupertinoTabBar | layer1 | e2e-l-barber | 6/7 | gap | pass | pass |
| CupertinoTextField | layer1 | e2e-l-barber | 31/50 | gap | pass | pass |
| CustomScrollView | layer1 | e2e-l-coffee-shop | 7/12 | gap | pass | pass |
| DataScope | layer1 | e2e-a2-todo, e2e-a2-chat, e2e-a2-dashboard | 0/3 | gap | pass | pass |
| DataTable | layer1 | e2e-a2-dashboard | 4/21 | gap | pass | pass |
| DecoratedBox | layer1 | e2e-l-magazine | 2/2 | gap | pass | pass |
| Dismissible | layer1 | e2e-a1-habits | 2/6 | gap | pass | pass |
| Divider | layer1 | e2e-a1-shop, e2e-l-tea, e2e-l-coffee-shop, e2e-a2-todo, e2e-a3-routine, e2e-a3-clinic, e2e-b2-habits | 6/6 | gap | pass | pass |
| DragTarget | layer1 | e2e-a1-habits | 2/4 | gap | pass | pass |
| Draggable | layer1 | e2e-a1-habits | 1/8 | gap | pass | pass |
| Drawer | layer1 | e2e-a3-routine | 8/8 | gap | pass | pass |
| DropdownMenu | layer1 | e2e-l-tea | 17/23 | gap | pass | pass |
| ElevatedButton | layer1 | e2e-l-tea | 4/4 | gap | pass | pass |
| Expanded | layer1 | e2e-l-magazine, e2e-l-coffee-shop, e2e-a2-signup, e2e-a2-dashboard, e2e-a3-routine, e2e-b3-bank | 1/1 | gap | pass | pass |
| ExpansionTile | layer1 | e2e-l-coffee-shop | 23/23 | gap | pass | pass |
| FadeTransition | layer1 | e2e-a1-habits | 1/3 | gap | pass | pass |
| FilledButton | layer1 | e2e-a1-habits, e2e-a1-shop, e2e-l-tea, e2e-l-magazine, e2e-l-coffee-shop, e2e-a2-todo, e2e-a2-chat, e2e-a2-flows, e2e-a2-signup, e2e-a2-dashboard, e2e-a3-quiz, e2e-a3-routine, e2e-a3-clinic, e2e-a3-native, e2e-b3-bank, e2e-functions, e2e-b2-invoices, e2e-b2-habits, e2e-release | 4/4 | 319 | pass | pass |
| FilterChip | layer1 | e2e-a1-shop | 27/27 | gap | pass | pass |
| FittedBox | layer1 | e2e-l-magazine | 2/3 | gap | pass | pass |
| Flex | layer1 | e2e-l-magazine | 6/9 | gap | pass | pass |
| Flexible | layer1 | e2e-l-magazine | 1/2 | gap | pass | pass |
| FloatingActionButton | layer1 | e2e-l-tea | 22/22 | gap | pass | pass |
| ForEach | layer1 | e2e-a2-todo, e2e-a2-chat, e2e-b3-bank | 0/1 | gap | pass | pass |
| FormScope | layer1 | e2e-a2-todo, e2e-a2-chat, e2e-a2-signup | 0/1 | gap | pass | pass |
| FractionallySizedBox | layer1 | e2e-l-magazine | 3/3 | gap | pass | pass |
| GestureDetector | layer1 | e2e-a1-habits | 3/5 | gap | pass | pass |
| GridView | layer1 | e2e-a1-shop | 11/23 | gap | pass | pass |
| Hero | layer1 | e2e-a1-habits | 2/4 | gap | pass | pass |
| Icon | layer1 | e2e-l-tea, e2e-l-barber, e2e-l-magazine, e2e-l-coffee-shop, e2e-a2-todo, e2e-a2-signup, e2e-a2-dashboard, e2e-a3-quiz, e2e-a3-routine, e2e-b2-invoices, e2e-b2-habits, e2e-release | 8/13 | gap | pass | pass |
| IconButton | layer1 | e2e-a1-shop, e2e-l-tea, e2e-l-coffee-shop, e2e-a2-dashboard | 18/18 | gap | pass | pass |
| If | layer1 | e2e-a2-todo, e2e-b3-bank | 1/1 | gap | pass | pass |
| Image | layer1 | e2e-a1-shop | 13/17 | 60 | pass | pass |
| IndexedStack | layer1 | e2e-l-magazine | 3/5 | gap | pass | pass |
| InkWell | layer1 | e2e-a1-shop, e2e-l-coffee-shop | 13/13 | gap | pass | pass |
| InputChip | layer1 | e2e-l-tea | 28/28 | gap | pass | pass |
| InteractiveViewer | layer1 | e2e-l-magazine | 0/12 | gap | pass | pass |
| LimitedBox | layer1 | e2e-l-magazine | 1/2 | gap | pass | pass |
| LinearProgressIndicator | layer1 | e2e-a1-habits, e2e-a2-dashboard, e2e-a3-quiz, e2e-a3-routine, e2e-b2-habits | 10/10 | gap | pass | pass |
| ListTile | layer1 | e2e-a1-habits, e2e-a1-shop, e2e-l-tea, e2e-l-coffee-shop, e2e-a2-todo, e2e-a2-chat, e2e-a2-dashboard, e2e-a3-quiz, e2e-a3-routine, e2e-a3-clinic, e2e-a3-native, e2e-functions, e2e-b2-invoices, e2e-b2-habits, e2e-release | 26/26 | gap | pass | pass |
| ListView | layer1 | e2e-l-coffee-shop, e2e-b3-bank | 13/18 | gap | pass | pass |
| Match | layer1 | e2e-a2-todo | 2/2 | gap | pass | pass |
| MaterialBanner | layer1 | e2e-l-tea | 12/12 | gap | pass | pass |
| MenuAnchor | layer1 | e2e-l-tea | 2/2 | gap | pass | pass |
| NativeSlot | layer1 | e2e-a3-native | 1/1 | gap | gap | built, not run on the device |
| NavigationBar | layer1 | e2e-a3-routine | 9/9 | gap | pass | pass |
| NavigationDrawer | layer1 | e2e-a3-routine | 7/7 | gap | pass | pass |
| NavigationRail | layer1 | e2e-a3-routine | 11/11 | gap | pass | pass |
| NestedScrollView | layer1 | e2e-l-coffee-shop | 3/7 | gap | pass | pass |
| Opacity | layer1 | e2e-l-magazine | 2/2 | gap | pass | pass |
| OutlinedButton | layer1 | e2e-a1-habits, e2e-a1-shop, e2e-l-tea, e2e-l-magazine, e2e-a2-todo, e2e-a2-flows, e2e-a2-signup, e2e-a3-quiz, e2e-a3-routine, e2e-a3-clinic, e2e-a3-native, e2e-b3-bank, e2e-b2-invoices, e2e-b2-habits, e2e-release | 4/4 | gap | pass | pass |
| Padding | layer1 | e2e-a1-habits, e2e-a1-shop, e2e-l-tea, e2e-l-barber, e2e-l-magazine, e2e-l-coffee-shop, e2e-a2-todo, e2e-a2-chat, e2e-a2-flows, e2e-a2-signup, e2e-a2-dashboard, e2e-a3-quiz, e2e-a3-routine, e2e-a3-clinic, e2e-a3-native, e2e-b3-bank, e2e-b2-invoices, e2e-b2-habits, e2e-release | 1/1 | gap | pass | pass |
| PageView | layer1 | e2e-l-coffee-shop | 5/12 | gap | pass | pass |
| PopupMenuButton | layer1 | e2e-l-tea | 9/9 | gap | pass | pass |
| Positioned | layer1 | e2e-l-magazine | 6/6 | gap | pass | pass |
| PositionedDirectional | layer1 | e2e-l-magazine | 6/6 | gap | pass | pass |
| Radio | layer1 | e2e-a2-signup | 18/18 | gap | pass | pass |
| RadioListTile | layer1 | e2e-a2-signup | 32/32 | gap | pass | pass |
| RangeSlider | layer1 | e2e-a2-signup | 8/9 | gap | pass | pass |
| RefreshIndicator | layer1 | e2e-l-coffee-shop | 9/9 | gap | pass | pass |
| ReorderableListView | layer1 | e2e-a1-habits | 6/14 | gap | pass | pass |
| Responsive | layer1 | e2e-l-magazine | 0/0 | gap | pass | pass |
| RichText | layer1 | e2e-l-magazine | 9/12 | gap | pass | pass |
| RotationTransition | layer1 | e2e-a1-habits | 1/4 | gap | pass | pass |
| Row | layer1 | e2e-l-tea, e2e-l-barber, e2e-l-magazine, e2e-a2-flows, e2e-a2-signup, e2e-a2-dashboard, e2e-a3-routine, e2e-b3-bank | 5/7 | 22 | pass | pass |
| SafeArea | layer1 | e2e-a1-habits, e2e-a1-shop, e2e-l-tea, e2e-l-barber, e2e-l-magazine, e2e-l-coffee-shop, e2e-a2-flows, e2e-a2-signup, e2e-a2-dashboard, e2e-a3-quiz, e2e-a3-routine, e2e-a3-native, e2e-b2-invoices, e2e-b2-habits, e2e-release | 6/6 | gap | pass | pass |
| Scaffold | layer1 | e2e-a1-habits, e2e-a1-shop, e2e-l-tea, e2e-l-barber, e2e-l-magazine, e2e-l-coffee-shop, e2e-a2-todo, e2e-a2-chat, e2e-a2-flows, e2e-a2-signup, e2e-a2-dashboard, e2e-a3-quiz, e2e-a3-routine, e2e-a3-clinic, e2e-a3-native, e2e-b3-bank, e2e-functions, e2e-b2-invoices, e2e-b2-habits, e2e-release | 11/14 | gap | pass | pass |
| ScaleTransition | layer1 | e2e-a1-habits | 1/4 | gap | pass | pass |
| Scrollbar | layer1 | e2e-l-coffee-shop | 0/6 | gap | pass | pass |
| SearchAnchor | layer1 | e2e-l-tea | 4/4 | gap | pass | pass |
| SearchBar | layer1 | e2e-l-tea | 2/2 | gap | pass | pass |
| SegmentedButton | layer1 | e2e-l-tea, e2e-a2-dashboard | 8/8 | gap | pass | pass |
| SelectableText | layer1 | e2e-l-magazine | 15/20 | gap | pass | pass |
| SingleChildScrollView | layer1 | e2e-a1-habits, e2e-a1-shop, e2e-l-tea, e2e-l-barber, e2e-l-magazine, e2e-l-coffee-shop, e2e-a2-chat, e2e-a2-signup, e2e-a2-dashboard, e2e-a3-quiz, e2e-a3-routine, e2e-a3-clinic, e2e-a3-native, e2e-b3-bank, e2e-b2-invoices, e2e-b2-habits, e2e-release | 7/9 | gap | pass | pass |
| SizedBox | layer1 | e2e-a1-habits, e2e-l-tea, e2e-l-barber, e2e-l-magazine, e2e-l-coffee-shop, e2e-a2-signup, e2e-b3-bank | 2/2 | gap | pass | pass |
| SlideTransition | layer1 | e2e-a1-habits | 1/5 | gap | pass | pass |
| Slider | layer1 | e2e-a1-habits, e2e-a2-flows | 14/16 | gap | pass | pass |
| SliverAppBar | layer1 | e2e-l-coffee-shop | 29/29 | gap | pass | pass |
| SliverFillRemaining | layer1 | e2e-l-coffee-shop | 0/2 | gap | pass | pass |
| SliverGrid | layer1 | e2e-l-coffee-shop | 6/13 | gap | pass | pass |
| SliverList | layer1 | e2e-l-coffee-shop | 4/7 | gap | pass | pass |
| SliverPadding | layer1 | e2e-l-coffee-shop | 1/1 | gap | pass | pass |
| SliverPersistentHeader | layer1 | e2e-l-coffee-shop | 2/4 | gap | pass | pass |
| SliverToBoxAdapter | layer1 | e2e-l-coffee-shop | 0/0 | gap | pass | pass |
| Slot | layer1 | e2e-l-magazine | 0/1 | gap | pass | pass |
| Spacer | layer1 | e2e-l-magazine | 1/1 | gap | pass | pass |
| Stack | layer1 | e2e-a1-habits, e2e-l-magazine | 2/4 | 180 | pass | pass |
| Stepper | layer1 | e2e-a2-signup | 5/15 | gap | pass | pass |
| Switch | layer1 | e2e-a2-flows | 21/21 | gap | pass | pass |
| SwitchListTile | layer1 | e2e-a1-habits, e2e-l-tea, e2e-a2-todo, e2e-a2-flows, e2e-a2-signup, e2e-a3-routine, e2e-a3-clinic, e2e-release | 32/32 | gap | pass | pass |
| TabBar | layer1 | e2e-l-coffee-shop | 8/8 | gap | pass | pass |
| TabBarView | layer1 | e2e-l-coffee-shop | 1/2 | gap | pass | pass |
| Table | layer1 | e2e-l-magazine | 2/7 | gap | pass | pass |
| Text | layer1 | e2e-a1-habits, e2e-a1-shop, e2e-l-tea, e2e-l-barber, e2e-l-magazine, e2e-l-coffee-shop, e2e-a2-todo, e2e-a2-chat, e2e-a2-flows, e2e-a2-signup, e2e-a2-dashboard, e2e-a3-quiz, e2e-a3-routine, e2e-a3-clinic, e2e-a3-native, e2e-b3-bank, e2e-functions, e2e-b2-invoices, e2e-b2-habits, e2e-release | 8/12 | 10 | pass | pass |
| TextButton | layer1 | e2e-a1-habits, e2e-a1-shop, e2e-l-tea, e2e-l-magazine, e2e-a2-todo, e2e-a2-signup, e2e-a2-dashboard, e2e-a3-quiz, e2e-a3-routine, e2e-a3-clinic, e2e-a3-native, e2e-b3-bank, e2e-functions, e2e-b2-invoices | 5/5 | gap | pass | pass |
| TextField | layer1 | e2e-a1-habits, e2e-a1-shop, e2e-l-tea, e2e-l-coffee-shop, e2e-a2-todo, e2e-a2-chat, e2e-a3-routine, e2e-a3-clinic, e2e-b2-invoices | 43/47 | 248 | pass | pass |
| TextFormField | layer1 | e2e-a2-signup, e2e-b3-bank | 45/49 | gap | pass | pass |
| Timeline | layer1 | e2e-a1-habits | 0/3 | gap | pass | pass |
| Tooltip | layer1 | e2e-l-tea | 18/18 | gap | pass | pass |
| Transform | layer1 | e2e-l-magazine | 11/11 | gap | pass | pass |
| VerticalDivider | layer1 | e2e-l-tea | 6/6 | gap | pass | pass |
| Wrap | layer1 | e2e-a1-shop | 7/9 | gap | pass | pass |
| AccountCard | layer2 | e2e-b3-bank | 4/5 | gap | gap | built, not run on the device |
| AmountInput | layer2 | e2e-a2-signup, e2e-b3-bank | 1/6 | gap | pass | pass |
| AudioPlayer | layer2 | e2e-b2-habits | 1/7 | gap | pass | pass |
| BarChart | layer2 | e2e-a1-habits, e2e-a2-dashboard | 3/5 | gap | pass | pass |
| BarcodeScanner | layer2 | e2e-a3-native | 2/7 | gap | gap | built, not run on the device |
| BiometricButton | layer2 | e2e-b3-bank | 1/2 | gap | gap | built, not run on the device |
| Carousel | layer2 | e2e-a1-shop | 1/4 | gap | pass | pass |
| CartSummary | layer2 | e2e-a1-shop | 6/8 | gap | pass | pass |
| ConsentCheckbox | layer2 | e2e-a2-signup | 2/4 | gap | pass | pass |
| CountdownTimer | layer2 | e2e-a2-dashboard | 1/2 | gap | pass | pass |
| CountryPicker | layer2 | e2e-a2-signup | 1/2 | gap | pass | pass |
| CurrencyPicker | layer2 | e2e-a2-signup | 3/3 | gap | pass | pass |
| DualCalendarDatePicker | layer2 | e2e-a2-signup, e2e-b3-bank | 4/5 | gap | pass | pass |
| EmptyState | layer2 | e2e-a2-todo, e2e-a2-chat, e2e-a2-dashboard | 3/3 | gap | pass | pass |
| ErrorState | layer2 | e2e-a2-todo, e2e-a2-chat, e2e-a2-dashboard | 4/4 | gap | pass | pass |
| FileUploader | layer2 | e2e-a2-signup | 1/6 | gap | pass | pass |
| FilterBar | layer2 | e2e-a1-shop | 1/1 | gap | pass | pass |
| IbanInput | layer2 | e2e-a2-signup | 1/3 | gap | pass | pass |
| ImageGallery | layer2 | e2e-a1-shop | 2/4 | gap | pass | pass |
| InfiniteList | layer2 | e2e-l-coffee-shop | 1/4 | gap | pass | pass |
| KycCameraCapture | layer2 | e2e-a3-native | 1/1 | gap | gap | built, not run on the device |
| LineChart | layer2 | e2e-a2-dashboard | 3/5 | gap | pass | pass |
| LiveEtaCard | layer2 | e2e-b2-invoices | 4/5 | gap | pass | pass |
| LottieView | layer2 | e2e-b2-habits | 1/10 | gap | pass | pass |
| MapView | layer2 | e2e-b2-invoices | 1/11 | gap | pass | pass |
| MarkdownView | layer2 | e2e-l-magazine | 1/1 | gap | pass | pass |
| MaskedText | layer2 | e2e-a2-signup | 3/5 | gap | pass | pass |
| MoneyText | layer2 | e2e-a1-shop, e2e-b3-bank | 1/4 | gap | pass | pass |
| OfflineBanner | layer2 | e2e-a2-chat | 0/2 | gap | pass | pass |
| OnboardingPager | layer2 | e2e-a2-signup | 2/3 | gap | pass | pass |
| OrderTrackerMap | layer2 | e2e-b2-invoices | 1/12 | gap | pass | pass |
| OtpInput | layer2 | e2e-a2-signup, e2e-b3-bank | 0/3 | gap | pass | pass |
| PaymentCard | layer2 | e2e-b3-bank | 5/6 | gap | gap | built, not run on the device |
| PhoneInput | layer2 | e2e-a2-signup | 1/4 | gap | pass | pass |
| PieChart | layer2 | e2e-a2-dashboard | 2/4 | gap | pass | pass |
| PriceTag | layer2 | e2e-a1-shop | 2/3 | gap | pass | pass |
| ProductCard | layer2 | e2e-a1-shop | 4/6 | gap | pass | pass |
| ProfileHeader | layer2 | e2e-release | 3/4 | gap | pass | pass |
| PromoBanner | layer2 | e2e-a1-shop | 4/5 | gap | pass | pass |
| QrCodeView | layer2 | e2e-a3-native | 2/7 | gap | gap | built, not run on the device |
| QrScanner | layer2 | e2e-a3-native | 2/6 | gap | gap | built, not run on the device |
| QuantityStepper | layer2 | e2e-a1-shop, e2e-l-coffee-shop | 6/6 | gap | pass | pass |
| RatingBar | layer2 | e2e-a1-habits, e2e-a1-shop | 4/4 | gap | pass | pass |
| RatingInput | layer2 | e2e-a1-shop | 3/3 | gap | pass | pass |
| RiveView | layer2 | e2e-b2-habits | 1/9 | gap | pass | pass |
| SearchField | layer2 | e2e-a1-shop | 2/4 | gap | pass | pass |
| SecurePinPad | layer2 | e2e-a2-signup, e2e-b3-bank | 1/3 | gap | pass | pass |
| SecureTextField | layer2 | e2e-a2-signup | 3/4 | gap | pass | pass |
| SettingsList | layer2 | e2e-release | 1/1 | gap | pass | pass |
| SignaturePad | layer2 | e2e-a2-signup | 3/5 | gap | pass | pass |
| SkeletonLoader | layer2 | e2e-a2-todo, e2e-a2-chat, e2e-a2-dashboard | 1/3 | gap | pass | pass |
| SortSheet | layer2 | e2e-a1-shop | 2/3 | gap | pass | pass |
| Sparkline | layer2 | e2e-a2-dashboard | 2/3 | gap | pass | pass |
| StatusTimeline | layer2 | e2e-a2-dashboard | 1/1 | gap | pass | pass |
| TermsViewer | layer2 | e2e-a2-signup | 3/4 | gap | pass | pass |
| TransactionListItem | layer2 | e2e-b3-bank | 5/6 | gap | gap | built, not run on the device |
| VideoPlayer | layer2 | e2e-b2-habits | 2/10 | gap | pass | pass |
| WizardForm | layer2 | e2e-a2-signup | 3/6 | gap | pass | pass |


## Actions

| Action | Apps | Tests | Device | Result |
|---|---|---|---|---|
| announce | e2e-a1-habits, e2e-b3-bank | - | pass | pass |
| apiCall | e2e-a2-chat, e2e-a2-dashboard, e2e-b3-bank | - | pass | pass |
| biometricAuth | e2e-b3-bank | - | gap | built, not run on the device |
| callFlow | e2e-a2-flows | - | pass | pass |
| callNative | e2e-a3-native | apps/e2e_native/test/mixed_test (action scan): pass | gap | built, not run on the device |
| capturePhoto | e2e-a3-native, e2e-b3-bank | - | gap | built, not run on the device |
| condition | e2e-a2-todo, e2e-a2-flows, e2e-a2-signup, e2e-a3-routine | - | pass | pass |
| controlAnimation | e2e-a1-habits | - | pass | pass |
| copyToClipboard | e2e-l-tea | - | pass | pass |
| dbDelete | e2e-a2-todo | - | pass | pass |
| dbInsert | e2e-a2-todo | - | pass | pass |
| dbQuery | e2e-a2-todo | - | pass | pass |
| dbUpdate | e2e-a2-todo | - | pass | pass |
| dbUpsert | e2e-a2-todo | - | pass | pass |
| delay | e2e-l-barber, e2e-a2-flows | - | pass | pass |
| emitEvent | none | - | gap | gap |
| emitHostEvent | e2e-a3-native | apps/e2e_native/test/mixed_test: pass | gap | built, not run on the device |
| forEach | e2e-a2-flows | - | pass | pass |
| getLocation | e2e-a3-native | - | gap | built, not run on the device |
| haptic | e2e-a1-habits, e2e-a2-signup | - | pass | pass |
| invokeFunction | e2e-b3-bank | - | gap | built, not run on the device |
| kvGet | e2e-a2-todo | - | pass | pass |
| kvRemove | e2e-a2-todo | - | pass | pass |
| kvSet | e2e-a2-todo | - | pass | pass |
| logout | e2e-a3-clinic | -: gap; e2e-a3-clinic: partial | pass | pass |
| navigate | e2e-a1-habits, e2e-a1-shop, e2e-l-tea, e2e-l-barber, e2e-l-magazine, e2e-l-coffee-shop, e2e-a2-todo, e2e-a2-chat, e2e-a2-flows, e2e-a2-signup, e2e-a2-dashboard, e2e-a3-quiz, e2e-a3-routine, e2e-a3-clinic, e2e-a3-native, e2e-b3-bank, e2e-functions, e2e-b2-invoices, e2e-b2-habits, e2e-release | apps/e2e_native/test/navigation_test; e2e-a3-routine: pass | pass | pass |
| openBottomSheet | e2e-a3-quiz, e2e-a3-routine | apps/e2e_native/test/navigation_test; e2e-a3-routine: pass; e2e-a3-quiz: partial | pass | pass |
| openDialog | e2e-a3-quiz, e2e-a3-routine, e2e-a3-clinic | apps/e2e_native/test/navigation_test; e2e-a3-routine: pass | pass | pass |
| openUrl | e2e-l-tea, e2e-l-magazine | -: gap | pass | pass |
| parallel | e2e-a2-flows | - | pass | pass |
| patchState | e2e-a1-shop | - | pass | pass |
| pickFile | e2e-a2-signup | - | pass | pass |
| pickImage | e2e-a2-signup | - | pass | pass |
| pop | e2e-a1-habits, e2e-a1-shop, e2e-l-tea, e2e-l-barber, e2e-l-magazine, e2e-a2-todo, e2e-a3-quiz, e2e-a3-routine, e2e-a3-clinic, e2e-a3-native, e2e-functions, e2e-b2-invoices, e2e-b2-habits | apps/e2e_native/test/navigation_test: pass | pass | pass |
| readConfig | e2e-a2-flows | - | pass | pass |
| refreshData | e2e-l-coffee-shop, e2e-a2-dashboard, e2e-b3-bank | - | pass | pass |
| requestPermission | e2e-a3-native | - | gap | built, not run on the device |
| resetForm | e2e-a2-todo, e2e-a2-chat, e2e-a2-signup | - | pass | pass |
| resetState | e2e-a1-habits | - | pass | pass |
| scanCode | e2e-a3-native | - | gap | built, not run on the device |
| setLocale | e2e-l-barber, e2e-l-magazine | - | pass | pass |
| setState | e2e-a1-habits, e2e-a1-shop, e2e-l-tea, e2e-l-barber, e2e-l-coffee-shop, e2e-a2-todo, e2e-a2-flows, e2e-a2-signup, e2e-a2-dashboard, e2e-b3-bank | - | pass | pass |
| setThemeMode | e2e-l-barber | - | pass | pass |
| share | e2e-a1-shop | - | pass | pass |
| showSnackbar | e2e-a1-habits, e2e-a1-shop, e2e-a2-todo, e2e-a2-chat, e2e-a2-flows, e2e-a2-signup, e2e-a2-dashboard, e2e-a3-quiz, e2e-a3-routine, e2e-a3-clinic, e2e-a3-native, e2e-b3-bank, e2e-functions, e2e-b2-invoices, e2e-b2-habits, e2e-release | - | pass | pass |
| showToast | e2e-l-tea, e2e-l-barber, e2e-l-coffee-shop | - | pass | pass |
| signTransaction | e2e-b3-bank | - | gap | built, not run on the device |
| startAnimation | e2e-a1-habits | - | pass | pass |
| startPayment | e2e-b3-bank | - | gap | built, not run on the device |
| stop | e2e-a2-flows, e2e-b3-bank | - | pass | pass |
| submitForm | e2e-a2-signup, e2e-b3-bank | - | pass | pass |
| subscribe | e2e-a2-chat, e2e-b3-bank | - | pass | pass |
| switch | e2e-a2-flows | - | pass | pass |
| switchTab | e2e-a3-routine | apps/e2e_native/test/navigation_test: pass; -: gap | pass | pass |
| sync | e2e-a2-chat | - | pass | pass |
| trackEvent | e2e-a2-flows | - | pass | pass |
| unsubscribe | e2e-a2-chat | - | pass | pass |
| validateForm | e2e-a2-signup | - | pass | pass |


## Data sources and state

A result is the one of the day the row was tested. Most findings it names were fixed afterwards; [findings.md](findings.md) has their current status.

| Row | Spec | Where | Result | Device | Performance | Security | Note |
|---|---|---|---|---|---|---|---|
| REST source | DAT-001 | e2e-a2-chat (plugin main: chat, thread); e2e-l-coffee-shop (main: beans); e2e-a2-signup (main: papers); e2e-b3-bank (banking: api, payments) | pass | pass: chat list and send (POST); paged list in the coffee shop | - | - | signup and bank sources not run on a device |
| GraphQL source | DAT-001 | e2e-a2-dashboard (main: sales); e2e-b3-bank (banking: accounts, transactions); e2e-a2-chat (main: profile) | pass | pass: dashboard release 3, a query with a parameter (week, month, year) | - | - | the other two apps' GraphQL sources not run on a device |
| WebSocket source | DAT-012 | e2e-a2-chat (main: presence; page conversation subscribes) | partial | pass: connected | - | - | only the connection was checked, not messages arriving |
| Server-Sent Events source | DAT-012 | e2e-a2-chat (main: live; page home subscribes); e2e-b3-bank (banking: notifications) | partial | pass: connected (chat) | - | - | only the connection was checked; the bank's stream not run |
| Plux Function source | DAT-001 | none | gap | not run | - | - | a source of kind function compiles but never loads (E-A-f1-01) |
| Local database query | DB-006 | e2e-a2-todo (main: collection tasks, page home) | built | not checked for this row | - | - | the app's own device run (table Apps) added and deleted tasks and kept them after a restart |
| Static data | DAT-001 | e2e-a2-flows (main: scenes); e2e-l-coffee-shop (main: menu, offers, visits); e2e-a2-chat (main: replies, recent) | built | not checked for this row | - | - | the apps' device runs show these lists (table Apps) |
| OpenAPI or GraphQL import | DAT-002 | e2e-a2-dashboard (main: sales, imported from a GraphQL schema) | fixed E-A-L22 | pass after the response path was corrected by hand (release 3) | - | - | an imported GraphQL query found no data until the path was corrected by hand; fixed in the importer |
| Base URLs per environment | DAT-003 | e2e-a2-chat, e2e-a2-dashboard, e2e-a2-signup, e2e-l-coffee-shop, e2e-b3-bank (app.json environments; sources name a variable) | partial | pass for one environment (chat, coffee shop, dashboard) | - | - | switching between environments not run |
| Selectors and typed mapping | DAT-004 | e2e-a2-dashboard (main: sales, select); e2e-b3-bank (banking: api, accounts, transactions) | partial | pass for the dashboard's selector | - | - | typed mapping beyond a response path not checked |
| Caching policies | DAT-010 | e2e-a2-chat (main: chat, stale while revalidate); e2e-a2-dashboard (main: sales, network first) | built | not run | - | - | no caching behaviour was observed |
| Pagination and infinite scroll | DAT-011 | e2e-l-coffee-shop (main: beans, page beans-and-visits); e2e-b3-bank (banking: transactions, cursor) | pass | pass: page 2 loads at the end of the list | - | - | cursor paging (bank) not run on a device |
| Offline mutations and outbox | DAT-020 | e2e-a2-chat, sendMessage with "Queue while offline" | pass | pass: sent with the server gone, delivered 2 s after it came back | - | - | one message; order and conflicts of several not tried in an app |
| Undeclared network domain refused | DAT-030, SEC-080 | e2e-l-tea, openUrl | partial | not run | - | - | Studio refused an address outside the declared domains (PLX-1232) until the domain was allowed on the Plugin requests page; the refusal on the device is covered by runtime tests only |
| File upload with progress and cancel | DAT-031 | e2e-a2-signup (main: papers.sendPaper, page documents, FileUploader) | built | not run | - | - | progress and cancel not observed |
| Design-time mock states | DAT-080 | e2e-a2-chat, e2e-l-coffee-shop, e2e-a2-dashboard (also an error mock), e2e-b3-bank (plugin.json) | built | not run | - | - | design-time data; the mock states were not checked one by one |
| Optimistic update, error and retry | ACT | e2e-a2-chat (conversation: error state with retry); e2e-a2-dashboard (order: failed change shows a message) | partial | not run | - | - | no optimistic update is built in any app |
| Sensitive fields | SCH-012 | e2e-a2-signup (main: two state entries); e2e-b3-bank (app.json types) | built | not run | - | - | masking and redaction were not checked in these apps |
| Key-value store | DB-009 | e2e-a2-todo (main, page home: kvGet, kvSet, kvRemove) | built | not checked for this row | - | - | the app's own device run (table Apps) showed its tip |
| Collections and migrations | DB-004, DB-005 | e2e-a2-todo (main: collection tasks, version 1) | partial | not checked for this row | - | - | no migration to a second version was built or run |
| Start with no connection | SYN | e2e-l-coffee-shop (main: beans) | partial | pass: error screen when offline | - | - | offline start of a release is in the row on sync |
| Live configuration values | DAT-094 | e2e-a2-flows (main, page settings: readConfig) | built | not run | - | - | a changed value reaching a running app was not tried |
| Page lifecycle handlers | ACT-002 | e2e-a2-chat (pages home and conversation); e2e-a2-todo (page home); e2e-b3-bank (banking: dashboard, transfer) | pass | pass: opening and closing steps (chat connects and disconnects) | - | - | closing steps failed before E-A-L21 |


## Navigation

| Row | Spec | Where | Result | Device | Performance | Security | Note |
|---|---|---|---|---|---|---|---|
| Typed page parameters, missing or wrong | NAV-001, NAV-007 | e2e-a3-clinic (page pick-a-time); apps/e2e_native/test/navigation_test | partial | not run | - | - | a missing parameter from the host was refused in a test (PLX-4101); wrong types not reachable from the UI |
| Push, replace, pop with result, pop until, clear | NAV-005 | e2e-a3-quiz, e2e-a3-routine; e2e-b3-bank (popUntil); apps/e2e_native/test/navigation_test | pass | pass: push, replace, clear, Back, and a page that returns a result (the host app apps/e2e_native on the desktop, outside a dev session); push and Back also in quiz, clinic, routine | - | - | popUntil (e2e-b3-bank) not run on a device |
| Dialog and full-screen dialog | NAV-005 | e2e-a3-quiz (rules, full screen), e2e-a3-routine, e2e-a3-clinic | pass | pass: quiz rules dialog, clinic and routine dialogs | - | - | - |
| Bottom sheet | NAV-005 | e2e-a3-quiz (hint), e2e-a3-routine (new habit) | pass | pass: quiz hint sheet, routine sheet | - | - | - |
| Tabs and shell with own stacks | NAV-005 | e2e-a3-routine (app.json shell help with two tabs, switchTab on page tips); apps/e2e_native/test/navigation_test | pass | pass: two tabs, each keeps its page (the host app apps/e2e_native on the desktop, outside a dev session) | - | - | tabbed shells could not be built in Studio until afe1500e (E-A-n1-04) |
| Drawer and rail | NAV-005 | e2e-a3-routine (NavigationDrawer, Drawer, NavigationRail) | built | not run | - | - | - |
| System Back at every depth | NAV-010 | e2e-a3-quiz, e2e-a3-clinic, e2e-a3-routine; apps/e2e_native/test/navigation_test | pass | pass: Back in routine, shop, clinic (twice) | - | - | predictive back not run |
| Deep links | NAV-008 | a Plux module with typed links in the host app apps/e2e_native on the desktop, outside a dev session | pass | pass: a cold start with a link to an item and to a guarded page | - | - | through the desktop start link; app links of Android and iOS need a phone |
| Sign-in guard with fallback | NAV-009 | page account in the host app apps/e2e_native on the desktop, outside a dev session | pass | pass: signed out it shows Login, signed in the page | - | - | no Studio-built app has a guard; Studio could not create one until 67ac11d7 (E-A-n1-07) |
| Guards run again on sign-in change | NAV-013 | page account in the host app apps/e2e_native on the desktop, outside a dev session | pass | pass: signing out and in changes the open page at once | - | - | embedded view only; no Studio-built app has a guard (E-A-n1-07) |
| Assurance, flag, kill switch and PXL guards | NAV-009 | apps/e2e_native/test/navigation_test | tests only | not run | - | - | flag guard only; assurance, kill switch and PXL guards not run |
| Page transitions per route | NAV-010 | e2e-a3-routine (progress: fade), e2e-a3-clinic (your-details: slide) | built | not run | - | - | how the transitions look was not checked on a device |
| Unknown route | NAV-011 | the host app apps/e2e_native on the desktop, outside a dev session | pass | pass: an unmapped link is refused with PLX-4103 and the app stays on its start page | - | - | a not-found page made in Studio not tried on a device |
| Navigation between two plugins | NAV-001 | e2e-release: Settings to the offers plugin | pass | pass: opened and Back | - | - | - |
| Experiments and variants on screens | EXP | e2e-b4-harbour (experiment greetingTest, plugin main, page home) | built | not run | - | - | see E-B4-09 |
| screen_view events | NAV-012 | e2e-a3-quiz, e2e-a3-routine, e2e-a3-clinic | partial | not run | - | - | screen_view on every screen; the events themselves were not checked |


## Native interop

| Row | Spec | Where | Result | Device | Performance | Security | Note |
|---|---|---|---|---|---|---|---|
| Native screen opens a Plux page, with params and result | NAV-003 | apps/e2e_native/test/navigation_test | pass | pass: opened with a parameter, the result came back | - | - | - |
| Plux page opens a native screen, with params and result | NAV-002 | apps/e2e_native/test/navigation_test | pass | not run | - | - | - |
| PluxView inside a native screen | NAV-004 | apps/e2e_native/test/mixed_test | pass | pass | - | - | - |
| Native widget inside a Plux page | HST-021 | apps/e2e_native/test/mixed_test | pass | pass: a native counter keeps its count | - | - | - |
| Back stack across the boundary | NAV-006 | apps/e2e_native/test/navigation_test | pass | pass: Back crosses from Plux pages to the native screen | - | - | - |
| Auth delegate and notifyAuthChanged | HST-010, NAV-013 | apps/e2e_native/test/mixed_test | pass | pass: sign in and out change the open page | - | - | - |
| Typed events both ways | HST-013 | apps/e2e_native/test/mixed_test, codegen_test | partial | pass: plugin to host | - | - | plugin to host only; host sendEvent not run |
| Exposed state both ways | HST-021 | apps/e2e_native/test/mixed_test, codegen_test | pass | partial: shown, not changed from both sides | - | - | - |
| Host action called from Plux | HST-001 | apps/e2e_native/test/mixed_test | pass | not run | - | - | - |
| Background, resume and kill | SYN | apps/e2e_native/test/lifecycle_test | pass | not run | - | - | - |
| Deep link into the host app | NAV-008 | apps/e2e_native/test/navigation_test | pass | pass: start with a link | - | - | - |
| Plugin update while the app runs | SYN | apps/e2e_native/test/lifecycle_test | pass | not run | - | - | - |
| plux codegen and init | HST-030, HST-032 | apps/e2e_native/test/codegen_test | partial | not run | - | - | codegen pass, E-A3-04; plux init not run |
| Wipe on logout | DB-008 | apps/e2e_native/test/codegen_test | pass | not run | - | - | state defaults only |


## Identity, access and tenancy

| Row | Spec | Where | Result | Device | Performance | Security | Note |
|---|---|---|---|---|---|---|---|
| Sign-up, sign-in and passwords | IAM | Studio as invited people: accept, password rules, sign-in; internal/auth TestBootstrapInviteAndSignIn, TestPasswordHashing, TestPasswordLoginPolicy_GOV_004 | partial E-B1-03, E-B1-08 | not run | not measured | reused invitation, short password and invalid address refused | a Viewer's first sign-in failed once and was not tried again; sign-up by oneself not tried |
| Passkeys, TOTP and step-up | IAM | Studio Profile, Phones, Restrictions, audit export as people without a key; internal/auth TestTOTP, TestSessionStepUp_SEC_103, TestStepUpCeremonyIsBounded_SEC_103 | partial E-B1-01 (fixed) | not run | not measured | - | not every way of signing in was walked in Studio |
| Sessions, expiry and CSRF | SEC | internal/api and internal/auth: TestSessionSecurity, TestSessionWithoutStepUpIsRefused_GOV_005, TestStudioEventsEndsWithRevokedSession_GOV_005; BFF read | partial | not run | not measured | existing tests pass; BFF read only | no CSRF or expiry test of my own against the running Studio |
| SSO (local) | GOV | internal/auth TestOIDCSignIn, TestOIDCConfiguration and the federation tests | partial | not run | not measured | existing tests pass | not tried in Studio or with an identity provider |
| SCIM (local) | GOV | internal/auth TestSCIMUsers_GOV_004, TestSCIMGroupsAreTeams_GOV_004, TestSCIMTokenRotation_GOV_004 | partial | not run | not measured | existing tests pass | not tried in Studio; the feature needs a licence |
| Organisations and teams | GOV | Studio: new organisation, members, invite, remove, invite again | partial E-B1-03 | not run | not measured | bad and taken keys refused; removal asks for the email address | teams only through tests |
| Roles and custom roles | GOV | Studio as Admin, Developer, Auditor; internal/api TestAuthorisationMatrix_QA_008 | partial E-B1-04, E-B1-05 | not run | not measured | - | custom roles need a licence, so not tried in Studio; Designer, Translator, Reviewer, Release Manager and Viewer not walked |
| API tokens | GOV | internal/auth TestPersonalAccessTokens, TestResolveTokenScopes_GOV_003, TestOwnerFloorAndTokenScopes_GOV_006 | partial | not run | not measured | existing tests pass | creating, using and revoking a token in Studio or the CLI not tried |
| Isolation between organisations on every RPC | SEC | a throwaway test of the RPCs with identifiers of another organisation and another app, 1183 and 595 calls | partial | not run | not measured | no foreign data read or changed | GetReplay, GetTemplate, Instantiate, DeleteAsset, RevokeAccessToken, streams and other routes not proved |
| Role checks on every RPC | SEC | internal/api TestAuthorisationMatrix_QA_008 (whole package, after the merge) | pass (these tests) | not run | not measured | every RPC against the roles of the matrix | - |
| Audit log completeness and export | SEC | Studio: the audit log page as Admin and Auditor; Studio Administration > Audit log; plux-server audit verify (SEC-140, SEC-141) | gap; partial E-B-x6-01, E-B-x6-02 | not run | not measured | - | completeness per RPC, chain verification and export not tested; internal/auth TestIdentityEventsAreAudited passes; changes shown with actor, action, target; action filter and its export match; verify ok: 2 organisations, 17711 entries, 22 checkpoints; export destinations, tamper detection, completeness per RPC and audit reconstruct not tested |
| Administration area | STU | Studio: administration pages as Admin, Developer and Auditor; admin.test.tsx | partial E-B1-04 to E-B1-06 | not run | not measured | pages outside a role are refused | not walked as Owner to the end, in German or Arabic, or by keyboard |
| Installation area | STU | Studio: /installation as Developer, Admin and Auditor; /installation (all 7 pages) as dev (users.installation_admin=true); admin.b1 and auditor.b1 (STU-116) | gap; partial E-B-x6-03, E-B-x6-04 | not run | not measured | refused to people who are not installation administrators; admin and auditor refused on /installation, /jobs, /audit (You do not have access) | the area was not walked as an administrator; health, organisations (acme 54 apps), backups, issuers, chain page open with values; API refusal not called directly |


## Releases and delivery

| Row | Spec | Where | Result | Device | Performance | Security | Note |
|---|---|---|---|---|---|---|---|
| Compiler determinism | CMP-002 | go internal/compiler/... (existing tests); plux build of plux_bank and plux_express with the compiler before and after 94e8f23b | pass | not run | - | - | same bytes from both builds; a compile with shuffled input order was not written |
| Signing and key handling (review) | SEC | code reading of release/manifest.go, metadata.go, publish.go; river_job and manifests tables of e2e-release | partial E-B2-12 | not run | - | file backend refuses production (SEC-056) as documented | review only; key rotation, Vault and PKCS11 not reviewed |
| Publish | SRV | e2e-release v1 in Studio, all 9 steps, Development; publish.test.tsx | partial E-B2-13 | not run | - | step-up asked (SEC-103) | second publish (delta), two publishes at once and crash recovery not run |
| Approvals | GOV | e2e-release release 1 to Production in Studio with a second account; approvals.test.tsx | partial E-B2-14, E-B2-15 | not run | - | own approval refused with PLX-8003; decision audited | Standard policy only; Strict (two approvers), Maximum, reject, break-glass not run |
| Staged rollout, pause, resume, abort | GOV | harbour at 50 %, then advanced to 100 % in Studio | fixed E-B4-02, E-B4-04 | pass: at 50 % one of three devices got the release; after advancing, the other two got it too | - | - | - |
| Deltas | BND | harbour release 7 to 8, e2e-a1-habits release 1 to 2 | pass | pass | delta 1,434 B of 18,936 B; 1,280 B of 22,216 B | - | - |
| Device sync outside a dev session | SYN | app e2e-b4-harbour, releases 1 to 8, and 12 apps of this audit installed from their release on the development environment | pass | pass: first start loads the release, a second start 0 bytes, two releases in one sync, offline start shows the last release and syncs again when the network is back | - | - | desktop test devices outside a dev session, debug builds under load, so no times; phones and background sync not run |
| Rollback | REL | harbour, during a rollout | fixed E-B4-03 | pass: old content back with 0 bytes to load | - | - | - |
| Kill switch | GOV | harbour, plugin tickets | fixed E-A-L17, E-B4-09 open | pass: content unavailable 19 s after switching off, back 27 s after switching on | - | Studio asks for the security key both ways | before E-A-L17 the running app followed only at its next start |
| Confidential releases | SEC | CreateRelease with confidential while off: PLX-8033; internal/release Confidential tests | gap; partial E-B4-08 | not run | - | refused while off, as documented | no live confidential release: the setting needs a CLI step-up this browser cannot give |
| Environments | GOV | e2e-release: Development, Staging, Production in Studio; plux keys, config list, security config show per environment | partial E-B2-05, E-B2-12 | not run | - | unknown environment refused | creating, renaming and deleting an environment not run |
| Secrets never shown or logged | SEC-092 | Studio set, change, short value, wrong key, delete; ListSecrets answer; audit page; server log; e2e-l-sweep Development secret set and deleted with a made-up marker (SEC-092) | gap; pass, E-B4-07 open; pass | not run; not needed | - | no secret was set or searched for in logs, traces or audit; value in no answer, no audit row and no server log line; a short value shows no hint; marker in no log of 12 containers, no row of a data dump (audit included), not in the API answers or the page; page shows last 4 characters only | use of a secret by a function not run; audit entry does not name the key (E-B-x6-02); secrets used by a function or gateway, and trace backends, not tested |
| Experiments and flags | EXP | Studio wizard from a Text, start, stop, reload, double click; experiments.test; e2e-l-sweep: segment a3-beta, flag a3NewCheckout, experiment a3Headline start and stop (ABT-006, STU-103) | gap; fixed E-B4-05, E-B4-09 open; partial E-B-x6-05, E-B-x6-06 | not run | - | - | only plux experiment and flags list/get on an app without any; changing a running experiment and shipping a variant not done; flags page only opened; CLI reads flag and state; start and stop each publish a new control document without a release; CLI get shows only id, key, state; on a device, results with data, promote and holdout not tested; flag and segment deleted after, stopped experiment remains |
| plux CLI end to end | CLI | plux: about 70 calls, most groups, right and wrong input; go cmd/plux | partial E-B2-01, E-B2-02, E-B2-16 | not run | - | no token seen in any output | writing subcommands, login and logout not run; restrictions list and sessions list need a step-up and were not confirmed |
| Limits from the registry | LIM-001 | static scan of backend/internal and packages/plux_flutter/lib for constants outside schema/limits.json | fail E-B2-17, E-B2-18 | not run | - | - | scan by name pattern; both findings by code reading |
| Quotas | LIM | app settings, Administration limits; app.plugins at 2 of 2, then back to 200 | gap; fixed E-B4-06 | not run; not needed | - | - | one limit tried live |
| Storage garbage collection | SRV | maintenance.sweep in river_job; docker logs; internal/release Manifest; TestMaintenanceSweep | partial E-B2-12; fixed E-B4-01, rest is E-B2-12 | not run; not needed | - | - | seen failing every hour on this stack; what it deletes was not checked; objects of purged releases: not confirmed |
| Backup and restore | OPS | make helm-lint: 7 values files with backup and restore rendered and validated | gap | not run; not needed | - | - | make restore-drill (kind, Docker) not run; no database was restored |


## Device trust, functions and operations

| Row | Spec | Where | Result | Device | Performance | Security | Note |
|---|---|---|---|---|---|---|---|
| DPoP | SEC | local server, black-box client with 54 cases | pass | not run | bench-dpop not run (machine too loaded) | replay, claims, algorithm, keys, nonce, foreign key and token faults refused with their PLX codes | review and black box only, no code changed |
| Attestation and assurance levels | SEC-007 | local server, black-box client; go internal/function TestInvokeAssurance_FN_020, TestInvokeAttestation_FN_020 | partial | not run | - | development evidence refused in production; levels of a function enforced at invoke in the Go tests | live levels above AL0 not reached (software keys); live invoke is a gap (blocked by E-B3-08/09 until Studio is rebuilt) |
| Device registry and revocation | SEC | e2e-functions, Studio Devices (list, search, detail, revoke); black-box client | partial E-B3-06 | not run | - | a revoked device is refused for its old token, refresh and re-attestation | key storage, release and time of revocation are missing on the page |
| Function authoring and build | FN-030 | e2e-functions, e2e-b3-bank; plux fn new, build, deploy, one failing build (PLX-7200); Studio Functions pages | fail E-B3-01 (E-B3-03, E-B3-10 fixed) | not run | - | crates outside the allowlist refused (PLX-7202) | Studio cannot create or deploy a function; roll back and aliases in Studio not run |
| WebAssembly sandbox | FN | go internal/fnhost, internal/fnrunner (all tests), internal/function -run Invoke/Runner/Pin/Assurance | partial E-B3-14 | not run | TestFunctionInvocationOverhead_NFR_022 skipped by default; bench-fn not run (load) | time, memory, input, output, HTTP and log limits and fresh instances hold in the tests | live check: gap (blocked by E-B3-08/09) |
| Egress allowlist | FN-012 | go internal/egress, internal/httpx (all tests) | partial | not run | - | - | live check: gap (blocked by E-B3-08/09) |
| Functions on the device | FN | packages/plux_functions, flutter test: 147 of 147 tests, on the host | partial | not run | - | - | no app with a device function was built; no run on a device |
| Runner, builder and egress hold no credentials (L-4) | L-4 | docker inspect of every plux container, names of variables only | pass | - | - | fnrunner, builder and egress hold no database or signing variable | no memory, CPU or process limit on these containers (observation) |
| Secure gateway | DAT-091 | e2e-functions and e2e-b3-bank, upstream form in Studio; black-box client; Studio gateway.test.tsx 15 of 15; go internal/gateway | partial E-B3-11 (E-B3-07, E-B3-09 fixed) | not run | timeout of 3 s held | header, path, method and size cases tried | the new forms were not seen in the running Studio (not rebuilt) |
| Analytics | ANL | e2e-functions: events sent by a black-box client, then Studio Overview, Usage, Errors, Performance | partial (E-B3-04, E-B3-05 fixed) | not run | - | events of another device, without consent or over the limits refused | 6 screen views and 1 error shown as sent; Performance has no data; funnels, replays, alerts and export not run |
| Crash reports and symbolication | OBS | e2e-functions, Studio Errors list (1 group, PLX-5001); go internal/analytics/symbolicate (all tests) | partial | not run | - | - | detail page, symbol upload and a real crash with a symbol file not run |
| Logs, traces and metrics free of tokens and secrets | SEC-092, SCH-012 | docker logs of 13 plux containers (last 2,000 lines each), Prometheus labels, span attributes in the code | pass | - | - | no token, proof, secret, e-mail or card pattern found; only a masked Grafana variable name | trace contents were not seen (the debug exporter prints summaries) |
| Server performance against its budgets | PERF | make bench-pxl, bench-dpop, bench-fn in wt-e2e-a3 at b4e087d2 | partial | not run | load average about 21 on 4 cores: PXL p95 0.2-8.0 us (NFR-010 2 us; 1 of 6 over); DPoP p95 3.1 ms platform-style sign, 29.4 ms pure-Dart (NFR-012 15 ms, mid-tier device); bench-fn killed at 230 s limit, no result | - | host debug runs on a shared loaded machine: not evidence against the budgets; bench-pxl and bench-dpop measure device code, so no server benchmark produced a number; devloop, control, sync, runtime, db not run |
| Studio performance against its budgets | STU | make studio-size | partial | - | 519,011 bytes gzip of 1,572,864 (build of a46cd9a7, load about 15; a size, so the load does not matter) | - | canvas, overlay and LCP benchmarks not run (load) |


## Decisions for the maintainer

Each needs a change that `AGENTS.md` §3 and §7 reserve for you. Security findings that are not fixed yet were given to the maintainer directly.

| # | Finding | Conflict | Option A | Option B | Recommendation |
|---|---|---|---|---|---|
| 1 | E-B3-01 | FN-033 and STU-110 are `DONE`, and the functions guide says the Rust editor opens the uploaded source. Studio cannot create, save, build or deploy a function, and the editor always opens a starter template. | The documents say that Studio only inspects functions; the editor shows the function's own source read-only. | The editor loads, saves, builds and deploys. | B for loading the source and testing the text on screen; A for the deploy until it exists. |
| 2 | E-A2-02 | ACT-003 to ACT-006 give a step a timeout and a retry, and a trigger a concurrency and `detached`. The action graph editor offers none of them. | Document them as JSON-only. | Add "Run policy" fields to the step card and the event bar. | B. It is a feature, so it was not built. |
| 3 | E-B1-04 | The P9 plan says search is implicit with read (SRV-061, STU-013). `auth/roles.json` gives `search.read` to neither Admin, Developer, Viewer nor Translator, so search answers 403. | Change the plan. | Add `search.read` to every role that reads; results stay scoped by permission. | B. |
| 4 | E-B1-05 | Admin "may do everything except manage members and keys", but lacks 27 permissions, among them `sessions.manage` (GOV-005) and `analytics.read`. | List in the description what is missing. | Add the missing permissions. | B for `sessions.manage` and `analytics.read`, A for the rest. |
| 5 | E-A3-04 | `plux codegen` names a class `PluxComponents`, like the class of `plux_components` (HST-030, HST-031): a host that uses both has an ambiguous import. | Document `import … as`. | Rename the generated class, for example `PluxExports`. | B, before 0.0.1. |
| 6 | E-B2-17 | LIM-001: `telemetry.fieldsPerEvent` can be raised to 256, but the runtime always keeps 32; the text size and the batches per flush have no registry entry. | Say in the registry that the device keeps 32. | Deliver the limit to the runtime, and add keys for the other two. | B. |
| 7 | E-B2-18 | LIM-001: `gateway.userTokenBytes` goes up to 64 KiB, but a function grant holds 16 KiB of claims. Read in the code, not reproduced. | Cap the limit at what a grant can carry. | Derive the grant's bound from the limit. | B. |
| 8 | E-A-L7 | ADR-0013 describes how the canvas draws list tiles and controls today; the spec (STU-005) asks for the device's look. Agents correct that text in the commits that change the drawing. | Keep the ADR as history and add a new one. | Correct the text in place, as done. | B: the decision itself does not change. |
| 9 | E-B4-02 | GOV-020, STU-100: a release request is approved and its staged plan is now carried out, but the rollout asks for an approval of its own, so one staged release takes two approvals. | Keep both approvals (as it is now). | The request's approval also covers the rollout that its approved plan describes, and nothing else. | B: the approver has seen the plan. Until you decide, the stricter A stays. |
| 10 | E-B4-04 | STU-101: two people who press "Advance" at the same time move a rollout two stages. Studio now blocks a double click, but the API cannot tell. | Leave it. | Add an optional `expected_stage` to `AdvanceRollout` in `proto/`. | B, before 0.0.1. |
| 11 | E-B4-01, E-B2-12 | SRV-052, REL-031: the hourly maintenance job fails for as long as one channel cannot be signed on the installation. | It keeps failing, so that nobody misses it. | It skips such a channel and shows a warning on the environment. | B. |
| 12 | E-B4-08 | Confidential bundles can be asked for through the API only; no requirement asks for a switch in Studio. | API and CLI only, and the guide says so. | A switch on the environment and on the release. | A until 0.0.1. |
| 13 | E-B4-09 | Flags, experiments and forced updates travel in the control document, which is signed only after the environment has an uploaded root. Studio shows "Running" although no device gets it. | Say so in the guide. | Also show it on the flag, experiment and kill switch pages. | Both. |
| 14 | E-A-f1-01 | DAT-001 (`WIP`): a data source of kind `function` compiles, but the runtime never loads it; no document defines its configuration. | Define it in the spec, the compiler and the runtime. | The compiler refuses the kind until that is done. | B now, A as its own change. |
| 15 | E-A-L16 | Two dependency advisories need more than a patch release: `ws` 8.22 to 8.23 (only the tests use it) and `dompurify` 3.4.15 to 3.5 inside Monaco (chosen on 2026-11-29 to wait). | Override both now. | Wait for happy-dom and Monaco. | A for `ws`; B for `dompurify`: Monaco never uses SAFE_FOR_TEMPLATES and carries its own copy, so an override would only quiet the alert. |
| 16 | E-A-L20, E-A-L19 | The runtime loads media, pictures and map tiles only from the domains a plugin declares (SEC-080), and `setLocale` takes only the app's locales (I18N-005). A literal that breaks either rule compiles without a word and then does nothing on the device. A warning needs two new error codes, and the generated `schema/errors.json` changes with every new code. | Add two warnings, one for the undeclared domain and one for the unknown locale; the change of `schema/errors.json` is generated and only adds. | Reuse `PLX-1232` and `PLX-4400`, which are errors, so apps that publish today would be refused. | A |
| 17 | E-A-f10-01 | STU-084: "Extract component" saves the component to the library only, so no document of the app holds it and the compiler reports that it does not exist (read in the code, not run). ADR-0098 says nothing about it. | Extracting (and adopting a version) also writes the component into the plugin through the edit session; the copy and the library's version can drift apart. | The server adds the adopted library versions to the project it compiles; this keeps one store, but it is backend work, and events are then edited as a new library version. | A for now, with adoption rewriting the copy. |
| 18 | E-A-x3-02 | SCH-032, ACT-060: a blank app has no way in Studio to declare native routes, slots or actions (host events now have a form). | A form in Studio for native routes, slots and actions. | An upload of the host build's declarations. | A. |
| 19 | E-A-w1-10 | Writing a checkbox's new value to a bool state entry is refused (`PLX-1106`, the value is `bool?`) unless it is written as `event ?? false`, even with the third state off; switches and sliders accept `event`. | A compiler rule that lets a checkbox's new value be written to a bool entry. | A schema change. | A. |
| 20 | E-A-f1-03 | STU-063: a page's own data sources have no form; the designer edits the plugin's sources only. | One designer that lists the sources of the plugin and of every page. | The page's Data section opens the same designer for that page. | B: it extends what the draft already does, and shows the source where `params.*` can be read. |
| 21 | E-A-x5-02 | SCH-030: `emitEvent` runs only inside a component, yet Studio offers it in a page's graph, where it never compiles; no requirement asks for events between pages. | Keep it so, and do not offer the action outside a component. | Add events between pages. | A. |
| 22 | E-A-L24 | `deploy/compose/README.md` says a device can use `https://10.0.2.2:8080`. A Flutter app cannot: its TLS library does not support the IP limits of the development authority. `adb reverse` with `localhost` works. | Correct the sentence. | A development authority without IP limits. | A: B would weaken a security control. |
| 23 | E-A-a2-F14-02 | STU-005: a `CountdownTimer` shows 00:00:00 on the canvas, because a design-time screen has no clock. | Show a fixed sample time. | Give the canvas a clock; every drawing then differs. | A. |
| 24 | E-A-O1-01 | STU-005: a widget that a page timeline drives is drawn without the timeline's value. | Show the first keyframe, as the device's first frame, and the scrubbed moment while the timeline is open. | Show the last keyframe. | A. |

Incompatible changes to call out before 0.0.1: a `GridView` or `SliverGrid` with neither `crossAxisCount` nor `maxCrossAxisExtent` no longer compiles (`PLX-1107`). It could not be drawn on a device before either. A tab or a not-found page that opens a page with a required parameter no longer compiles (`PLX-1203`); it could not open before either.
