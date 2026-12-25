# Portal UI Extensions (`UIX`)

| | |
|---|---|
| Applies to | Operations portal, business portal, safety console |
| Base | [portal-ui-standard.md](portal-ui-standard.md), an unchanged copy of the supplied standard |
| Working source | [reference/](reference/README.md): every part of this document as tested code, with sample pages |
| Implemented in | `wallet/portal/kit/` |
| Requirements | `UIX-001` to `UIX-066` (§17) |
| Decisions | [W-0009](../adr/w-0009-portals.md), [W-0017](../adr/w-0017-neutral-platform.md) |

## 1. How to use this document

The standard decides about colour, type, space, corners, focus, motion, icons and the basic components. This document adds what a system for money and for work of many hours needs: amounts, journals, queues, decisions, signatures, proofs, and frames for three portals. Pages are described in [operations-portal.md](operations-portal.md) with the files of [pages/](pages/), and in [business-portal.md](business-portal.md).

1. Read §2, §3 and the layout of the page (§6) before the first line of code.
2. Take the parts from the kit. A page has no style, colour or size of its own.
3. If a part is missing, follow §16.

When documents disagree, the order is: the standard, then this document, then the page. A deviation from the standard is valid only if §3.2 names it.

## 2. The idea: light and hatching carry a meaning

In the standard, light is the only ornament. Here it is also a statement. **A still line of light says "this has been proven". Hatching says "this is not final".** Everything else follows from these two signs, so a page can be judged from a distance and still be checked in detail.

| Sign | Meaning | Parts that use it |
|---|---|---|
| Still line of light | Proven: books agree, a journal balances, signatures are complete, a period fits | `ProofLine`, `Journal`, `ProofStrip`, `Quorum`, `Rekey`, `TraceLanes` |
| Line broken in red, with the amount beside it | Does not fit, at this place | `ProofLine`, `ProofStrip` |
| Dashed line | Expected, not there yet | `ProofStrip`, `StateTrack`, `MoneyPath` |
| Hatching | Money that is held or under way; time without service; a view of the past; a part in foreign hands | `BalanceBar`, `LimitRows`, `MoneyPath`, `DayRail`, `AsOfBar`, `LevelScale`, `TraceLanes`, frame of the safety console |
| A light that travels once (0.7 s) | A step was completed while somebody was watching | `MoneyPath`, `ProofLine` |
| Filled and outlined | Money in, money out. Neither is good or bad, so neither is green or red | `Waterfall`, `MoneyStreams` |
| Circle, square, hollow square, diamond | Customer or user of a company, staff, software, something that needs a look | `History`, `LinkWheel`, `TraceLanes`, counts in the side bar |
| Start of the line, end of the line | Debit, credit | `Journal`, `AccountTree` |

Rules:

- A sign never stands alone. A word or an amount beside it says the same.
- A sign is never used as decoration, for "new", "active" or "important".
- At rest, a page has at most one breathing flare. In a frame for work it is the light of the complete proof line on the page Today, and nowhere else.
- Light and hatching keep their meaning in print, with reduced motion and for colour-blind readers, because both are shapes.

## 3. Relation to the standard

### 3.1 What stays

Tokens (§3), type (§4), space and heights (§5), corners, lines and shadows (§6), states and focus (§7), easing and durations (§9), icons (§10), components (§14), chart rules (§15), voice (§16), accessibility (§17), responsive rules (§18), and the header of 48 px. The files of the appendices are used as printed.

### 3.2 What differs, and why

| Subject | Standard | Here | Reason |
|---|---|---|---|
| Middle of the header | §12.1: two main actions, one glowing | The box "Find or do" (§5.2) | The next action of staff depends on the record, not on the portal |
| Breathing flare | §8.2: always one, at the header action | Only in the proof line on Today | The header has no main action; light has a meaning (§2) |
| Side bar | §13.2: rows of 48 px with a hint | Rows of 40 px in named groups with counts; folds to 48 px | Up to 40 entries, of which one role sees 8 to 20; counts are more useful than hints for people who work here daily |
| Series that touch | §3.8: colours 1, 2, 3, 4 | Same colours for the same series, drawn in the order 1, 3, 2, 4, each with a shape | Colours 1 and 2 are hard to tell apart for colour-blind readers when they touch |
| First visit and guided tour | §13.9, §13.10 | Not in the operations portal and the console; the business portal shows the first-visit card once | Staff are trained in the test environment; each page has help (`OPS-093`) |
| Day rail on a phone | §18: no sideways scrolling | The rail scrolls sideways inside its card; the same times stand below as a list | Twenty-four hours do not fit into 390 px |
| Type sizes | §4.2 | The wall uses 72/80 px figures and 24 px text | It is read from 4 m |
| `Select` | §14.2 | One more property, `ariaLabel` | In a filter bar the visible text is the value; the field needs a name for screen readers |
| Landing page, live map, device mock-ups | §13.1, §13.7, §14.6 | Not used | No such pages |

## 4. Files

| File in the kit | Content | Origin |
|---|---|---|
| `src/ui/index.css`, `primitives.tsx`, `kit.tsx`, `patterns.tsx`, `charts.tsx`; `src/app/shell.tsx`, `welcome.tsx`, `coach.tsx`, `Logo.tsx` | Files of the standard | Taken from its appendices by program (`UIX-002`) |
| `src/ui/extensions.css` | Hatching, line of light, sweep, comet, drain, keys, right-to-left and print rules | [reference/src/ui](reference/src/ui/extensions.css) |
| `src/ui/money.tsx` | Amounts, balances, journals, proof line, limits | [source](reference/src/ui/money.tsx) |
| `src/ui/flow.tsx` | Road of the money, business day | [source](reference/src/ui/flow.tsx) |
| `src/ui/work.tsx` | Queue, workbench, decision, signatures, difference, history, reveal | [source](reference/src/ui/work.tsx) |
| `src/ui/sign.tsx`, `proof.tsx` | Signing with a security key; proofs, fingerprint, traces | [sign](reference/src/ui/sign.tsx), [proof](reference/src/ui/proof.tsx) |
| `src/ui/phone.tsx` | Asking the phone, for the business portal | [source](reference/src/ui/phone.tsx) |
| `src/ui/table.tsx` | One table for every list; account tree | [source](reference/src/ui/table.tsx) |
| `src/ui/forms.tsx` | Money field, second entry, long text, tick, choice from long lists, file | [source](reference/src/ui/forms.tsx) |
| `src/ui/viz.tsx` | Charts for money and operations | [source](reference/src/ui/viz.tsx) |
| `src/ui/evidence.tsx` | Comparison, documents, links, source of a figure, view of the past, emergency stop, USSD screen, checklist | [source](reference/src/ui/evidence.tsx) |
| `src/ui/states.ts` | Word and colour of every state of every module | [source](reference/src/ui/states.ts) |
| `src/app/workspace.tsx` | Frame of the operations and business portal, find box, subject bar | [source](reference/src/app/workspace.tsx) |
| `src/app/safety.tsx` | Frame of the safety console, service level | [source](reference/src/app/safety.tsx) |

`wallet/portal/operations` and `wallet/portal/business` import the kit. The safety console, `wallet/watch/console`, builds from a **copy** of the kit at a fixed version, made by `make wallet-gen` and reviewed like a dependency: a change of the kit reaches the console only through its own review (`UIX-060`).

## 5. Frames

### 5.1 Three frames

| Frame | Header | Navigation | Mark of recognition |
|---|---|---|---|
| Operations (`WorkspaceLayout`) | Institution, link to Studio, find box, environment, messages, account | Side bar 264 px in groups with counts; folds to 48 px | Find box in the middle |
| Business (`WorkspaceLayout`) | Company, find box for its own records, "Stop" for administrators, messages, account | Side bar in groups | Name of the company instead of the workspace switch |
| Safety console (`SafetyFrame`) | "Safety", institution and environment, the button "Stop something", person | Flat list of at most eleven pages, 216 px | Hatched band at the upper edge, no find box, no link to another portal |

The three frames differ on purpose. Somebody who is asked for a second look must see at once that this is the console and not a page that imitates it. The hatched band is a help for the eye, not a protection; the protection is the address, to which the security key is bound (`STF-033`).

`WorkspaceSwitch` shows the own workspace and a plain link to Studio, if the institution uses it. Studio is another system with its own session and rights. Nothing is handed over with the link.

The line under the side bar shows the end of the shift and, in a shared installation, the words "Shared installation" (`ARC-017`).

### 5.2 Find or do

One box for pages, records and actions. It opens with `Ctrl K`, `Cmd K` or `/`.

| Input | Result |
|---|---|
| Words | Pages and actions the person has the right for. Nothing is sent while typing |
| A complete reference, ID, phone number or error code | "Recognised by its form"; `Enter` asks the server |
| A part of a number or a name | An explanation that only complete values open a record. There is no search with parts (`OPS-010`) |

A customer opens only after a reason has been chosen (`OPS-013`): the box leads to the reason, not to the record.

### 5.3 Service level and environment

- `LevelBar` stands under the header of every page while the [service level](../recovery.md) is not `normal`. It names the level, what does not work, since when and why. It cannot be closed.
- Actions that the level does not allow stay visible, disabled, with the reason as their note.
- Outside `live`, the amber badge of the standard (§3.5) names the environment on every page: "Test", "Training: invented customers".

## 6. Layouts

| Layout | For | Structure | On a phone |
|---|---|---|---|
| **Overview** | Today, Overview of a company, dashboards | Title; proof line; day rail; four KPIs; strip of up to six counts; one chart over the full width; two cards; footnote | One column; KPIs two by two; charts scale, streams become bars |
| **List** | Every list of records | Title; `FilterBar`; `DataTable`; number of rows; footnote | Filters in a side sheet; rows become cards |
| **Workbench** | Queues: work item by item | Queue 336 px, case, surroundings 320 px, decision dock at the foot; each part scrolls alone; the side bar is folded | The queue is a page of its own; the case with its dock is the next one |
| **Record** | One movement, journal, batch, card, call | Title with number, state and actions; hero with the main fact; proofs; two columns 1.35 : 1 with facts, checks, history; links onward | One column |
| **Dossier** | Customer, agent, merchant, company, partner | `SubjectBar` that stays under the header; tabs; sections with their own right | Subject bar in two lines; tabs scroll |
| **Change** | Everything that needs a signature | Title with `NeedNote` and state; `StateTrack`; what changes; what it would have done; checks; signatures; reason; dock | One column; signatures before the trial run |
| **Editor** | Configuration documents, releases and their texts, message rules | Standard §13.4: list of sections 200 px, sticky bar with the number of changes, rows with origin and default; result beside it from 1280 px | Sections as a rail; result as a tab |
| **Steps** | Long forms: application, new institution, import, restore | List of steps on the left with their state; one step per page; a step can be left and continued | Step as "2 of 6" above the title |
| **Wall** | Large screen in the operations room | No navigation, no person, no action, no personal data; 1920 × 1080 without scrolling | Not offered |
| **Safety** | Pages of the console | `SafetyFrame`; otherwise Overview, Record or Change | Works from 360 px; stopping and looking must be possible from a phone |

Every page starts with the title block of the standard (`PageTitle`): breadcrumb, one `h1`, one line that says what the page shows, actions at the end. `Actions` holds more than one action, so that they wrap on narrow phones.

The page Today shows the proof line first, because every other figure on the page is worth something only if the books agree.

## 7. Components

Properties are in the source files. This table says which part to use for what.

### 7.1 Money

| Part | Shows | Rules |
|---|---|---|
| `Amount` | One amount: code, whole units, smaller units one step quieter | Whole minor units in, text out. Sizes `row`, `tile`, `hero`. A sign only with `direction` |
| `Exchange` | What leaves, what arrives, rate, margin, validity | Rate as a decimal text from the quote, never computed in the browser |
| `BalanceBar` | Available (solid) and held (hatched) | Opens the holds |
| `Journal` | Debit and credit with account, name, owner | The line of light under the totals appears only when both sides are equal |
| `ProofLine` | One part per proof: ledger, safeguarded money, networks, cards, float | Order fixed. Each part says when it was checked and opens its evidence. Complete: light and one flare. A difference: the line breaks at that part, with amount and link |
| `LimitRows` | Used, this payment, left, for each limit | From 100 % on, the part above the limit is red with the words "above by" |

### 7.2 Movement and time

| Part | Shows | Rules |
|---|---|---|
| `MoneyPath` | Stops and legs from sender to receiver | A held stop is hatched, an open leg flows, a failed leg is broken. Upright on phones |
| `DayRail` | One business day: what ran, what is next, windows without service | Times of the institution. A missed mark is red with a word |
| `StateTrack` | The states of one thing with times | At most six steps |
| `CheckLadder` | Checks in the order in which they ran | The one that stopped stands out; later ones are "Not run". A check that stops nothing and needs a person says "Look at this" |
| `History` | Who did what, newest first | The shape says who: customer or user of a company, staff, software, outside |

### 7.3 Work

| Part | Shows | Rules |
|---|---|---|
| `Workbench`, `QueueList` | §6 | Arrow keys or `J`, `K` move; the case follows. The list keeps its order while somebody works in it |
| `Deadline` | Time left in words with a clock, a triangle or a filled triangle | Limits from `ops.deadlineAmber`. Never only a colour |
| `DecisionDock`, `DockAction` | The question, what will happen, the answers with their keys | One question per case. While `signing` is set, the dock shows the sentence that is signed and waits for the key (§9) |
| `Quorum` | How many have signed, who may, who may not and why | The ring closes with the last signature |
| `Diff` | Only what changes, old and new value | The page computes both values from the content (`UIX-031`). Unchanged values are counted |
| `Impact` | What the change would have done in the last 30 days | Three or four figures from the trial of `config` |
| `Reveal` | A masked value, opened for a reason and a time | One field at a time; a line shows the time left; then the value leaves the page |
| `Facts`, `Ref` | Label and value; an ID that can be copied | IDs short in lists and heads, always copied complete |

### 7.4 Signing and proofs

| Part | Shows | Rules |
|---|---|---|
| `NeedNote` | The class of an action in words: "Needs a second person, who signs in the safety console" | The codes `S0` to `S4` never appear on a page |
| `SignSheet` | The complete content, its fingerprint, the effect, one button | §9 |
| `PhoneSheet` | The content that the phone has to show, the state of the question, the time left | §9.2. Only in the business portal |
| `Digest` | The first 80 bits of the content's digest as 16 characters of Crockford Base32 in groups of four | Same characters on every page that shows this content |
| `ProofStrip` | The signatures of one movement: confirmed, ordered, permitted, answered, second check | Each opens the signed content, the key and the time. "Expected" is dashed; "Does not fit" is broken and names the finding |
| `TraceLanes` | Parts of the system over time after an attack | The line is lit up to the last trusted minute |
| `LevelScale`, `LevelBar` | The five service levels; the present one | §5.3 |

### 7.5 Evidence

| Part | Shows | Rules |
|---|---|---|
| `MatchTable` | The same facts from two or three sources | Each row has a sign and, unless equal, a reason in words. For screening, reconciliation, name checks |
| `DocumentView` | Pictures of a document | Watermark with staff number and time over every picture; no download; zoom inside the frame |
| `LinkWheel` | What a customer shares with others | At most eight things; the list beside it says the same |
| `Explain` | What a figure counts, from where, as of when | On every KPI and every line of a report |
| `AsOfBar` | The page shows an earlier day | Hatched edge until the present is back. No action works meanwhile |
| `EmergencyStop` | One service with its state, what a stop does, what keeps working | Second press within 15 s. Stopping needs one person, starting two |
| `UssdScreen` | One USSD screen with its length | Red when the text is longer than the network allows |
| `Checklist` | Points with the person who confirmed them | A point can be blocked by another; the reason stands beside it |

### 7.6 Lists and fields

| Part | Shows | Rules |
|---|---|---|
| `DataTable` | Every list | Columns name their role: `title`, `amount`, `state`, `detail`, `wide`. `wide` columns appear when the table itself has the room (`from`). Below 768 px each row becomes a card. Above 200 rows only the visible ones are in the page |
| `AccountTree` | Accounts with balances | Debit balances at the start, credit balances at the end |
| `MoneyField` | Entry of an amount | Digits and separator of the currency; refuses what is not an amount; gives whole minor units |
| `Rekey` | The amount typed again by the second person | The amount of the proposal is not on the page and not in the browser; the server compares |
| `Combo` | Choice from more than 12 entries | Type to find |
| `AreaField`, `CheckRow`, `FileCheck` | Long text with counter; one tick with its sentence; a file from choice to result | A file shows its checks one by one |

### 7.7 Charts

| Question | Part | Not |
|---|---|---|
| Where did the money come from and go to? | `MoneyStreams` | Pie, Sankey with more than two stages |
| How did one balance become another? | `Waterfall` | Stacked columns |
| Is this hour normal? | `BandChart` | Two lines with last week's values |
| How does a total divide? | `ShareBar`, up to four parts | Pie, ring |
| How busy is it now? | `MinuteStrip`, `Spark` | Gauge |
| Where do people stop? | `Funnel` | Funnel shape without numbers |
| Which days are special? | `CalendarHeat` | Line over a year |
| How much of a cap is used? | `CapBar` in a table, `LimitRows` on a record | Speedometer |
| Few categories over time | `StackedColumns` of the standard | Area charts |

Each chart has `ChartHead` with a sentence on how to read it, one axis, `role="img"` with a sentence, and a hidden table with the same numbers. Axes keep their direction in right-to-left languages. Values of persons are never compared with each other (`OPS-051`).

## 8. Words

### 8.1 States

Every state of every module has one word and one colour in [`states.ts`](reference/src/ui/states.ts), 94 entities with 514 states. A page writes `states('movement')`, never a word of its own.

| Colour | Meaning | Examples |
|---|---|---|
| Cyan | Waits for somebody | Waits for approval, Asked, Document missing |
| Purple | Somebody is looking at it | Held for review, With a person, In work |
| Yellow | In motion | Being checked, Sent out, Being paid |
| Orange | Unsure or limited | Outcome open, Restricted, Not confirmed |
| Green | Done or working | Done, Active, Proven |
| Red | Refused, stopped, broken | Refused, Blocked, Does not fit |
| Gray | Ended without effect, or not started | Cancelled, Expired, Draft |

A new state in a module file needs its word in the same change; `checks/words.mjs` compares the two.

### 8.2 Sentences

| Subject | Rule | Example |
|---|---|---|
| Title of a change | Written by the module from the content, never by the person who asks | "Fees, transfers inside" |
| Request for a signature | Says what is needed. No name with a request, no "urgent", no "please" (`STF-037`) | "4 values, first signature missing" |
| Unknown outcome | Said as it is, with the next step | "The network has not answered. The money stays held. Nothing is sent a second time" |
| Unknown figure | "Not known, last value 13:52: 412" | Never 0, never the old value alone |
| Refusal | What happened, what counts, what is possible. The code small, in mono, at the end | "The limit for today is reached. It is free again at 00:00. `WLT-1201`" |
| Button | Verb and result | "Give back ETB 645.00" |
| Effect | One sentence for each answer, before the decision | "Release: the money leaves at once" |

### 8.3 Numbers, times, IDs

- Money: code, a space, grouped digits, all decimals of the currency. Shortened figures (`1.87 bn`) only in charts and tiles; the exact value opens with a press.
- Times: time zone of the institution, 24 hours; `UTC` in the hint. Dates in the calendar of the person's language, with the Gregorian date in the hint where they differ.
- References as `K7QM-4T2X-9PW`, IDs short as `mov_…t2m4`; both always run left to right.
- Masked values keep their length and show a lock.

## 9. Signing on a page

### 9.1 Staff: the security key

Every action of the classes `S1` to `S4` ends with a touch of the security key ([staff](../modules/staff.md) §4.4). The page has to make sure that the person has seen what the key signs.

| Class | Place | Flow |
|---|---|---|
| `S0` | Dialog with a reason | Reason, then the action. No key: stopping must work at every level |
| `S1` | Decision dock, if the whole content is on the page; otherwise `SignSheet` | Answer → the dock shows the sentence that is signed → touch → next item |
| `S2` | `SignSheet` | Complete content → touch. The second person does the same in an own session |
| `S3` | `SignSheet` in the portal for the person who prepares, the console for the person who approves | The portal says that the second look is missing. It gives no link to the console, only its name |
| `S4` | As `S3` | After the last signature the waiting time is visible to all, with the button "Object" |

1. The page fetches the content and its digest, computes the old and new values itself, and shows all of them. Values that did not change are counted.
2. The fingerprint stands under the content.
3. The button "Sign with your key" has no focus when the sheet opens. `Enter` signs nothing.
4. The browser asks for the key with a check of the person. The signature covers the statement of [proofs](../contracts/proofs.md) §4, never a text of the page.
5. If the content changes while the sheet is open, then the sheet closes and says so.
6. After the answer of the server the sheet shows the time and closes with a press. Without an answer it says "Not known yet" and asks again by itself with the same request.

Failures have words: "The key was not touched in time.", "This key belongs to nobody who may sign here.", "The content has changed. Look at it again.", "You prepared this change. Somebody else has to sign."

### 9.2 Companies: the phone

A user of a company signs with the phone, because the browser holds no key for it ([identity](../modules/identity.md) §4.7). Here the page does not have to be believed: it helps to compare. `PhoneSheet` has three parts, in this order:

1. **"This has to stand on your phone"**: amount, receiver, bank and the last digits of the account, in the size of a headline, as the module has written them. Two or three further facts stand below.
2. **State of the question**: a sentence, what follows from it, and the time left in figures with a thin line. No red, no blinking, no sound: a person who compares needs calm.
3. **What can be done**: "Cancel" while the question is open, "Ask again" after no answer, "That was not me" after a refusal. After 20 s without an answer "No message on the phone?" opens three steps.

The words for each state stand in [business portal](business-portal.md) §2.3. The button that opens the sheet says "Ask my phone" or names the action ("Hand in"), never "Approve": the page does not approve anything.

The line of light appears under "Done", when the module has checked the signature of the phone. If the module does not answer, the sheet says "Not known yet" and keeps the content in sight.

## 10. Live data

- Every figure shows its age when it is older than twice its interval. A page that has lost its connection says so at the top and keeps the last values, marked with their time.
- Rows do not move under the pointer. New rows wait behind a button "12 new".
- An open record refreshes until it is final; at most once per second, slower when the tab is not in sight.
- While a sheet for signing, a reveal or a form is open, nothing under it changes. If the content behind it has changed, the page says so before the next step.
- The result of an action with money is shown only after the answer of the server. There is no assumed success.

## 11. Keyboard

| Key | Does |
|---|---|
| `Ctrl K`, `Cmd K`, `/` | Find or do |
| `J`, `K`, arrows | Next and previous item of a queue |
| `R`, `X`, `C` and others | Answers of a case, printed on the buttons |
| `G` then a letter | Go to a page; the letters stand in the find box |
| `Esc` | Close, stop waiting for the key |
| `?` | All keys of this page |

Single keys do not work while a field has the focus, a modifier is held, or a sheet is open. A person can switch them off in the own profile. No key signs, releases or stops anything without a further step.

## 12. Phone and tablet

Portals work from 360 px. The table of §6 says how each layout changes. A phone is enough to look, to stop, to sign and to answer. Pages that need width (editor, comparison with three sources, account tree with more than three levels) say on a phone that they are easier on a larger screen, and still work.

## 13. Languages and direction

- All words come from the catalogue of [reach](../modules/reach.md); the kit has none of its own except the names of signs, which are in the catalogue as well.
- Components use start and end, not left and right. The CSS of the extension turns the remaining classes of the standard.
- Rails, paths and steps turn with the language. Charts with an axis, numbers, references, phone numbers and accounts do not.
- Texts may be 40 % longer than in English. Buttons then wrap in the dock; they are never cut.

## 14. Paper and files

Pages for paper are journals, statements, letters, checklists, reports of the console. They print black on white, without header and side bar, with name of the page, institution, environment, time, staff number and page number in the margin. Exports are made by the server ([operations](../modules/operations.md) §5.9), never from the browser's table.

## 15. Technical rules

| Subject | Rule |
|---|---|
| Content policy | As in `SCR-070`: no inline script, no inline style element, trusted types without exception, no framing. The reference runs under this policy without one refusal |
| Styles in code | Only through properties of an element (`style={{ … }}`), which the policy allows; no style element made at run time. Base UI gets its `CSPProvider` with `disableStyleElements` |
| HTML from data | Never. Texts of customers and partners are text, also with line breaks, links and pictures in them |
| Memory of the browser | Only display settings: row height, side bar, motion, language. No personal data, no amounts, no filters with values, no session token |
| Address | IDs and filter codes only (`OPS-111`). No referrer to other origins |
| Pictures of documents | From the separate origin of `SCR-061`, removed from memory when the page closes |
| Dependencies | [W-0013](../adr/w-0013-dependencies.md) §4 |
| Size | First page at most 300 KB of compressed script and 60 KB of styles; other pages load their own part. The whole reference with all parts has 242 KB and 16 KB |
| Time | `QLT-009`: main content within 2.5 s, input within 200 ms, 10,000 rows without dropped frames |

## 16. Adding a part

1. Try to compose it from existing parts. Most requests end here.
2. If it is needed on at least two pages, or decides about money, it becomes a part of the kit; otherwise the page is changed.
3. It uses the tokens and heights of the standard, a Base UI part where one exists, and the signs of §2 with their meaning.
4. The same change adds: source and sample in [reference/](reference/README.md), a row in §7, a test in the kit, and the pass of all checks (§16.1).
5. A review session compares the pictures before and after.

### 16.1 Checks

`reference/checks` holds the first version of the kit's tests:

| Check | Proves | Last result, 2026-12-22 |
|---|---|---|
| `widths` | 15 views, 8 widths from 320 to 1800 px, both directions: nothing sticks out, no words on words, no error | 240 combinations, no fault |
| `axe` | WCAG 2.2 AA rules on a computer and a phone | 30 combinations, no fault |
| `policy` | The strict content policy, with three planted violations that must be found | 30 combinations, no refusal; all three found |
| `states` | 24 states after an action: signing, comparing, revealing, stopping, asking the phone | No fault |
| `list` | 10,000 rows | First drawing 0.21 s, jump 29 ms, no empty frame, sorting 67 ms, in the build container |
| `words` | Every state of the module files has a word | 94 entities, no fault |

The measurement on the reference computer with 4 cores (`QLT-009`) and the check with screen readers (`VER-101`) belong to the packages `W3-08` and `W8-04` of the [build plan](../build-plan.md).

## 17. Requirements

### 17.1 Kit

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `UIX-001` | A portal page **MUST** use only tokens, classes and parts of the kit. A colour, font, radius, shadow, easing or icon set from elsewhere **MUST** fail the build. | C, R | Medium | WIP |
| `UIX-002` | The files of the standard's appendices **MUST** be taken from `portal-ui-standard.md` by program, with only the additions of §3.2. A difference **MUST** fail the build. | C | Medium | WIP |
| `UIX-003` | Every part of §7 **MUST** have a sample in the reference and tests for its states, for right-to-left text, for a phone and for reduced motion. | E, A | Medium | SPEC |
| `UIX-004` | The kit **MUST NOT** call an operation or contain a business rule. It receives values and hands back actions. | R, C | Medium | SPEC |

### 17.2 Signs and words

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `UIX-010` | A still line of light **MUST** be shown only when the server has confirmed the proof it stands for, and **MUST** disappear when the proof is older than its interval or has failed. | E, U | High | SPEC |
| `UIX-011` | Money that is held, expected or of unknown outcome **MUST** be hatched and named wherever it is shown beside available money. | E | High | SPEC |
| `UIX-012` | A sign of §2 **MUST** have a word or an amount beside it that says the same, also for a screen reader. | A, R | Medium | SPEC |
| `UIX-013` | Every state **MUST** be shown with the word and colour of `states.ts`. A state without an entry **MUST** fail the build and **MUST** be shown as "Not known" at run time. | U, C | Medium | SPEC |
| `UIX-014` | An amount **MUST** be passed as whole minor units with its currency and be shown with all decimals of the currency. A shortened figure **MUST** open the exact one. | U, P | High | SPEC |
| `UIX-015` | A value that is missing or could not be read **MUST** be shown as "Not known" with the time of the last value, and never as zero, as empty or as healthy. | U, F | High | SPEC |
| `UIX-016` | Every figure **MUST** say what it counts and as of when, and **MUST** open the records behind it if the person has the right. | E | Medium | SPEC |
| `UIX-017` | Money in and money out **MUST NOT** be told apart by green and red. | R | Low | SPEC |

### 17.3 Decisions and signing

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `UIX-030` | Before a signature is asked, the page **MUST** show the complete content, its fingerprint, the effect, and how many people are needed. | E, S | High | SPEC |
| `UIX-031` | The page **MUST** compute the shown values from the content that carries the digest, and **MUST NOT** show a summary text of the server or of the person who asks in their place. | S, U | High | SPEC |
| `UIX-032` | If the content changes while a sheet for signing is open, then the sheet **MUST** close, and the page **MUST** say what changed. | E, F | High | SPEC |
| `UIX-033` | A signature **MUST** need a press on the button and a touch of the key with a check of the person. The button **MUST NOT** have the focus when the sheet opens, and no single key **MUST** start it. | E, S | High | SPEC |
| `UIX-034` | The decision dock **MUST** be used for signing only for class `S1` and only while the whole signed content is on the same page. | R, E | High | SPEC |
| `UIX-035` | An action **MUST** be sent once, however often the button is pressed, and repeated after a lost answer only with the same idempotency key. | E, F | High | SPEC |
| `UIX-036` | The page **MUST NOT** show success before the server has confirmed it. A lost answer **MUST** be shown as "Not known yet". | E, F | High | SPEC |
| `UIX-037` | A list or notice of changes **MUST NOT** contain a control that signs, a text of the person who asks, or a word that urges. | E, R | High | SPEC |
| `UIX-038` | For an action that the person may not take, the page **MUST** leave it out if the right is missing, and **MUST** show it disabled with the reason if the state, the service level or a conflict forbids it. | E | Medium | SPEC |
| `UIX-039` | A second entry of an amount **MUST** be compared by the server. The proposed amount **MUST NOT** be sent to the browser of the second person before the entry is equal or the tries are used up. | S, I | High | SPEC |
| `UIX-047` | `PhoneSheet` **MUST** show the content as the module has written it, **MUST** say "Done" only with the answer of the module, and **MUST** say "Not known yet" while this answer is missing. | E, F | High | SPEC |
| `UIX-048` | Closing `PhoneSheet` in any way while the question is open **MUST** cancel the question. While the request is being sent, the sheet **MUST NOT** close. | E, S | High | SPEC |
| `UIX-049` | A change of state in `PhoneSheet` **MUST** be announced to a screen reader once. The seconds **MUST NOT** be announced, and the time left **MUST NOT** change its colour. | A, E | Medium | SPEC |

### 17.4 Data on the screen

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `UIX-040` | A masked value **MUST NOT** be in the page, in a hidden element or in the answer of the server until it is revealed, and **MUST** be removed from the page after the time set. | S, E | High | SPEC |
| `UIX-041` | When a session is locked or ends, or a customer view expires, the page **MUST** remove all data of the case from the screen and from memory within 1 s. | E, S | High | SPEC |
| `UIX-042` | A portal **MUST NOT** write personal data, amounts, filters with values or tokens into storage, cache, address, title or history of the browser. | S | High | SPEC |
| `UIX-043` | Text from customers, partners and files **MUST** be shown as plain text. An address in it **MUST NOT** become a link. | S | High | SPEC |
| `UIX-044` | A picture of a document **MUST** carry the staff number and the time as a watermark over the whole picture. | E, S | Medium | SPEC |
| `UIX-045` | While a page shows an earlier day, the hatched bar with this day **MUST** stay in sight and every action **MUST** be disabled. | E | Medium | SPEC |
| `UIX-046` | Rows and answers **MUST NOT** move under the pointer or the focus because new data arrived. | E | Medium | SPEC |

### 17.5 Frames

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `UIX-050` | While the service level is not `normal`, every page **MUST** show the level bar with the level, what does not work, since when and why. | E, F | High | SPEC |
| `UIX-051` | Outside `live`, every page and every print **MUST** name the environment. | E | Medium | SPEC |
| `UIX-052` | The find box **MUST NOT** send anything before `Enter`, **MUST** accept only complete values for records, and **MUST** show only pages and actions for which the person has the right. | S, E | High | SPEC |
| `UIX-053` | Single keys **MUST NOT** act while a field has the focus, a modifier is held or a sheet is open, **MUST** be listed with `?`, and **MUST** be possible to switch off. | E, A | Medium | SPEC |
| `UIX-054` | An error of a part of a page **MUST** be shown at this part with "Try again" where repeating is safe, and **MUST NOT** remove the rest of the page. | F, E | Medium | SPEC |

### 17.6 Safety console

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `UIX-060` | The console **MUST** be built from its own copy of the kit at a fixed version and **MUST NOT** load anything from an address of the cell. | C, S | High | SPEC |
| `UIX-061` | The console **MUST** use its own frame. No portal **MUST** use the hatched band at the upper edge or the name "Safety". | R, E | Medium | SPEC |
| `UIX-062` | Stopping **MUST** be possible from every page of the console with at most two presses and a reason, on a phone as well. | E | High | SPEC |

### 17.7 Quality

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `UIX-063` | Every page **MUST** pass the checks of §16.1 at 320, 360, 390, 768, 1024, 1280, 1536 and 1800 px in both directions. | E, A | Medium | SPEC |
| `UIX-064` | Every page **MUST** work under the content policy of `SCR-070` without a refusal. The test **MUST** plant a violation and find it. | S, E | High | SPEC |
| `UIX-065` | The first page of a portal **MUST** need at most 300 KB of compressed script and 60 KB of compressed styles. | C | Medium | SPEC |
| `UIX-066` | A chart **MUST** have one axis, a sentence for screen readers, a hidden table with the same values, and a shape besides the colour for each series. | A, E | Medium | SPEC |

## 18. Acceptance examples

| ID | Given | When | Then |
|---|---|---|---|
| `UIX-010/a` | The page Today with a complete, lit proof line | The proof of the networks finds a difference of ETB 12,000.00 | The line breaks at "Networks", the flare goes out, "ETB 12,000.00 difference" stands there and opens the exception |
| `UIX-010/b` | The last proof is older than its interval because the job stands still | A person opens Today | The part is dashed with "Not known, last proven 13:00"; no light |
| `UIX-011/a` | A balance of ETB 5,000.00, of which ETB 1,200.00 is held | The wallet is shown | The bar is solid for ETB 3,800.00 and hatched for ETB 1,200.00, both with words |
| `UIX-013/a` | A module sends the state `parked`, which has no word | A list shows it | "Not known" in gray, an error goes to telemetry; in the build the missing word is a failure |
| `UIX-031/a` | A taken-over server part sends the title "Small correction" with a content that raises a limit to ETB 5,000,000.00 | The page shows the change | The title comes from kind and subject of the content; the row shows ETB 50,000.00 → ETB 5,000,000.00 |
| `UIX-032/a` | A sheet for signing is open | Somebody corrects one value of the change | The sheet closes with "The content has changed", the changed row is marked, no signature was made |
| `UIX-035/a` | A slow connection | A person presses "Give back" three times | One request; after the answer the button shows the result |
| `UIX-036/a` | The connection breaks after a signature was sent | The page waits | "Not known yet"; after reconnecting the same request is repeated and shows the time of the first signature |
| `UIX-039/a` | An adjustment of ETB 12,000.00 waits for the second person | The person types 1,200.00 | "Not equal, one try left"; the answer does not contain the amount |
| `UIX-040/a` | A phone number is revealed for 60 s | 60 s pass | The page shows the mask again; the number is in no element, no memory of the page and no cache |
| `UIX-041/a` | A customer dossier is open in two tabs | The session ends | Both tabs show the sign-in within 1 s and no data of the customer |
| `UIX-043/a` | A customer's note contains `<img src=x onerror=…>` and an address | The note is shown | Both stand there as text; nothing is loaded and nothing can be pressed |
| `UIX-046/a` | The pointer lies on the fourth row of a live list | Twelve new movements arrive | The row stays under the pointer; "12 new" appears above the list |
| `UIX-047/a` | An approver says yes on the phone, and the answer of `business` is lost | The sheet waits | "Not known yet" with amount and receiver; after the repeat "Done" with the answer; never both |
| `UIX-048/a` | A question is open on the phone | The person presses `Esc` on the page | The phone shows that the question was withdrawn; a yes that arrives later has no effect |
| `UIX-050/a` | The watch sets the level `safe` | Any page is open | Within 5 s the bar shows "Safe, only payments inside" with time and reason; "Pay out at once" is disabled with this reason |
| `UIX-052/a` | A person types the first four digits of a phone number and presses `Enter` | No action has this name | Nothing is sent; the box explains that only complete values open a record |
| `UIX-064/a` | The strict build with a planted inline style | The check runs | It fails and names the directive `style-src-elem` |

## 19. Decisions taken here

| Decision | Reason | How to change it |
|---|---|---|
| Light means proof, hatching means "not final" | One idea that a person learns in a minute and that works without colour | Decision record |
| Parts are delivered as tested source, not only as description | A class string is the design; a description would be built differently by each session | — |
| The console has a frame of its own | A copied portal page must not pass as the console | Decision record |
| Titles of changes are computed | A title written by an attacker is the easiest way to a wrong signature | Decision record |
| The button says "Ask my phone", not "Approve" | People learn where the decision is made, and become suspicious of a page that approves by itself | §9.2 |
| The dock signs decisions of one person | A sheet for each of 200 decisions a day would teach people to press without reading | `UIX-034` |
| No first visit and no tour for staff | Daily users; help is on every page | A page of the business portal may use them |
| Dark look only | The standard has one theme. Print is black on white | A second theme is an own change of the standard with all contrasts measured |
