# Reach (`RCH`)

This module makes the product usable by everyone it is meant for: in their language, script and calendar, with a disability, on a small phone, on a slow or costly connection, without a smartphone, with little reading practice, and under the rules of Islamic finance. It owns rules that every plugin, both portals and USSD follow, the USSD menu, and the checks that prove the rules are kept.

| | |
|---|---|
| Module | `reach` · prefix `RCH` · risk High (USSD) |
| Depends on | `parties`, `configuration` |
| Used by | every plugin, both portals, `messages`, `identity` and every service through USSD, `cards` and `payments` for blocked categories |
| Package and schema | `wallet/backend/modules/reach`, schema `reach` in `core` |
| Errors | `WLT-2450` to `WLT-2499` |

## 1. Scope

**In:** languages and fallback, text rules and their checks, scripts and text direction, calendars and formats, names and addresses as shown, accessibility, reading aloud, simple mode, light mode, small phones, the USSD menu and its sessions, Islamic-finance rules of products, guidance for first-time users, measures of access.
**Out:** storing names and the language of a person (`parties`), message templates (`messages`), PIN and its attempts (`identity`), limits and fees (`pricing`), approval of documents (`configuration`), sales contracts and profit calculation (`lending`, `savings`), size and speed budgets (`quality`).

## 2. Data

### 2.1 Configuration documents (content defined here, life cycle of `configuration`)

| Field | Type | Notes |
|---|---|---|
| `languages.entries` | list | Code (BCP 47), script, direction, parent language, binding for legal texts (yes, no) |
| `texts.entries` | key, language, ICU MessageFormat text | With maximum length, placeholders with types, `source` (`human`, `machine_draft`), `released_by` |
| `texts.audio` | key, language, file reference, `recorded` or `synthetic` | Fixed parts for reading aloud |
| `ussd_menu.nodes` | tree | Path, number, text key, input type, operation, role, approval, direct code |
| `islamic.products` | list | Product code, contract type, window code, approval document reference, its date and expiry, blocked merchant categories, report set |

Contract types: `safekeeping`, `interest_free_loan`, `profit_sharing`, `sale_with_markup`, `lease`, `mutual_insurance`.

### 2.2 `preference`

| Field | Type | Notes |
|---|---|---|
| `party_id` | ID | The language is kept by `parties` |
| `mode` | `standard`, `simple` | |
| `light` | `auto`, `on`, `off` | |
| `calendar` | `local`, `gregorian` | |
| `read_aloud`, `speak_pin_digits` | yes, no | `speak_pin_digits` off by default |
| `window` | code or empty | Islamic window, §3.2 |
| `etag`, `updated_at` | | |

Before sign-in the same values are kept on the device.

### 2.3 `ussd_session`

| Field | Type | Notes |
|---|---|---|
| `key` | keyed hash | Of the platform's session key |
| `party_id` | ID or empty | |
| `language`, `path`, `menu_version` | code, text, integer | |
| `form_ref` | reference | Half-filled form in the storage delegate, encrypted; never a PIN |
| `step` | code | `menu`, `input`, `confirm`, `pin`, `done` |
| `movement_id` | ID or empty | |
| `state` | code | §3.1 |
| `started_at`, `last_at`, `expires_at` | instant | |

### 2.4 `access_measure`

Counts per day by language, mode, channel, screen reader in use and task: started, succeeded, abandoned. No party ID.

## 3. States

### 3.1 USSD session

```mermaid
stateDiagram-v2
  [*] --> active
  active --> finished
  active --> interrupted
  interrupted --> active
  interrupted --> expired
  active --> blocked
  finished --> [*]
  expired --> [*]
  blocked --> [*]
```

| From | To | When |
|---|---|---|
| — | `active` | The operator opened a session |
| `active` | `finished` | Result shown or the user chose end; final |
| `active` | `interrupted` | The network or the operator closed it early |
| `interrupted` | `active` | Same number returned within `reach.ussdResume` |
| `interrupted` | `expired` | That time passed; final |
| `active` | `blocked` | `identity` reports the PIN locked; final |

### 3.2 Window of a customer

| From | To | When |
|---|---|---|
| none | `member` | The customer switched and all conditions held |
| `member` | `leaving` | The customer asked to leave; open products remain |
| `leaving` | none | No product of the window remains open |
| `leaving` | `member` | The request was taken back |

## 4. How a text, a page and a session work

A plugin never holds a sentence; it holds a key. The app asks for the texts of one language, keeps them, and formats them with ICU MessageFormat. A missing text is taken from the parent language (region, then language), then from the first language of the institution. USSD runs the same plugins as text menus: the platform renders each page as a numbered list, the module supplies the tree, keeps the session and checks the lengths. The session begins with the PIN check of the sign-in delegate for a registered number; each payment asks the PIN again as its last step.

## 5. Requirements

### 5.1 Languages and texts

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `RCH-001` | Every text of app, portals, messages, documents, USSD and errors **MUST** exist in each language of the institution; a check in CI and in `config.Validate` **MUST** fail on a missing, untranslated or too long text or a wrong, missing or extra placeholder. | U, C | Medium | SPEC |
| `RCH-002` | If a text is missing at run time, then the module **MUST** use the parent language, then the first language of the institution, **MUST** announce `reach.translationMissing` once per day and key, and **MUST NOT** show a key or an empty label. | U, E | Medium | SPEC |
| `RCH-003` | Texts **MUST** use ICU MessageFormat with plural, ordinal and gender rules; a build check **MUST** fail when a sentence is put together from translated parts or a text is written into a page. | U | Medium | SPEC |
| `RCH-004` | Names of persons, businesses and products **MUST NOT** be translated or transliterated for display; amounts, dates, times and phone numbers **MUST** be formatted by language and region from the institution's currency and formats. | U, P | Medium | SPEC |
| `RCH-005` | A machine translation **MUST** be stored as `machine_draft` and **MUST NOT** reach a `live` release until a person with `wallet.reach.translate` who declared knowledge of the language released it; the author of a draft request **MUST NOT** release it. | U, S | Medium | SPEC |
| `RCH-006` | A change of language **MUST** apply at once without restart, before and after sign-in; after sign-in it **MUST** be saved with `party.Update`, and if that fails the device keeps it and repeats. | E, F | Low | SPEC |
| `RCH-007` | If a language is chosen that the institution does not offer, or one is removed, then the module **MUST** answer `WLT-2450` or fall back to the first language and inform the customer once. | U, E | Low | SPEC |
| `RCH-008` | Every legal document **MUST** state the binding language on its first page; other language versions **MUST** be marked as translations. | E, R | High | SPEC |

### 5.2 Scripts and direction

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `RCH-010` | In right-to-left languages layout, navigation and icons of direction **MUST** be mirrored, but not figures, phone numbers, card numbers, media controls, the order of the PIN pad digits or the time axis of charts. | E, A | Medium | SPEC |
| `RCH-011` | Every value of another direction inserted into a text, including names typed by users, **MUST** be wrapped in isolates, and control characters that override direction **MUST** be removed from user text, also in SMS and documents. | U, S | High | SPEC |
| `RCH-012` | The build **MUST** include fonts for every script of the institution, and a check **MUST** fail for any text with a glyph that no included font has. | U | Medium | SPEC |
| `RCH-013` | Line height and field height **MUST** be set per script so that Ethiopic, Arabic and Devanagari marks are not cut at 100% and 200% text size. | A, E | Medium | SPEC |
| `RCH-014` | Sorting and search **MUST** follow the rules of the language, ignore differences the language treats as equal, and find a name typed in Latin letters for its local-script form and the reverse. | U, P | Low | SPEC |

### 5.3 Calendars, names and addresses

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `RCH-020` | Dates **MUST** be stored in the Gregorian calendar and shown in the customer's calendar; where money, a due date or a contract depends on a date, the Gregorian date **MUST** stand beside it. | U, E | High | SPEC |
| `RCH-021` | Date input **MUST** use `DualCalendarDatePicker` with both calendars, the week start of the country pack, and refuse dates that do not exist in the chosen calendar, including the 13th month rules. | U | Medium | SPEC |
| `RCH-022` | Where a region counts hours differently, times **MUST** be shown in that convention with the international time on contracts, receipts and limits of time. | U, E | Medium | SPEC |
| `RCH-023` | Name and address forms **MUST** use the parts of the country pack, accept a single name and any length from 2 to 200 characters in total, and **MUST NOT** require a family name or a postcode that the country does not use. | U, E | Medium | SPEC |

### 5.4 Accessibility

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `RCH-030` | App and portals **MUST** meet WCAG 2.2 level AA and EN 301 549; every release **MUST** pass automated checks on every page and a recorded screen-reader review of the key flows. | A, R | High | SPEC |
| `RCH-031` | Every function **MUST** work with TalkBack, VoiceOver and switch control in the app and with the keyboard alone in the portals, with a visible focus and a logical order. | A, E | High | SPEC |
| `RCH-032` | Targets **MUST** be at least 48 dp in the app and 24 px in the portals; text **MUST** scale to 200% without loss of content or function; contrast **MUST** be at least 4.5:1 for text and 3:1 for large text and controls. | A | Medium | SPEC |
| `RCH-033` | No information **MUST** be given by colour, sound or movement alone; with reduced motion on, animation **MUST** be replaced by a still state. | A | Medium | SPEC |
| `RCH-034` | A time limit that a person faces **MUST** be extendable or announced 20 s before its end; when a quote or approval expires the app **MUST** get a new quote without any input being entered again. | E, A | High | SPEC |
| `RCH-035` | An error **MUST** be shown at the field and in text, announced by the screen reader, and leave all other input in place; charts **MUST** have a table with the same values. | A, E | Medium | SPEC |
| `RCH-036` | The PIN pad **MUST** be usable with a screen reader that announces position and count and not the digit; digits **MUST** be spoken only if `speak_pin_digits` is on and headphones are connected, else a headphone hint is shown. | S, A | High | SPEC |
| `RCH-037` | Key steps (send, pay, cash, sign-up, complaint) **MUST** use plain words at a reading level of age 12, checked per language by review; spoken help with captions **MUST** have a written form. | R, A | Medium | SPEC |
| `RCH-038` | Before first launch in a country the key flows **MUST** be tested with users with disabilities (blind, low vision, motor, deaf, low literacy), and every failure of a key flow **MUST** be fixed. | R | High | SPEC |

### 5.5 Listening, simple mode, light mode and small phones

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `RCH-040` | Review and result pages **MUST** offer "Read aloud" for amount, payee, fee, total and result, in the local language, with fixed parts available offline; if no voice or audio exists the button **MUST** be hidden, never silent. | E, A | Medium | SPEC |
| `RCH-041` | Every icon **MUST** have a text label, and a payment **MUST NOT** depend on a decision shown as text only without an icon, picture or spoken form. | A, R | Low | SPEC |
| `RCH-042` | Where `reach.simpleMode` is on, the start page **MUST** show four large actions (send, pay, cash, balance), larger text and fewer choices, with the same approvals, warnings and limits as the standard mode, and one tap back. | E | Medium | SPEC |
| `RCH-043` | Simple mode **MUST** be chosen by the customer or offered at sign-up, and **MUST NOT** be switched on without the customer's choice. | E | Low | SPEC |
| `RCH-044` | Where `reach.lightMode` is on, pages **MUST** show no pictures or animation, be smaller, and update plugins only on Wi-Fi or when an update is needed for safety; the data used per month **MUST** be shown. | E, L | Medium | SPEC |
| `RCH-045` | When the connection is slower than `reach.slowSpeed` or metered and light mode is `auto`, the app **MUST** switch it on with a notice and a way to refuse; after a refusal it **MUST NOT** switch it on again for 30 days. | E, F | Low | SPEC |
| `RCH-046` | Every page **MUST** work on 2 GB of memory, from 320 dp width, on the oldest supported system version, within the budgets `QLT-006` to `QLT-008`, tested on the reference phone for each release. | L, E | Medium | SPEC |
| `RCH-047` | A first-time customer **MUST** be offered a guided first payment with test money and pictures that moves no money, creates no movement and is marked "practice" on every screen. | E, S | Medium | SPEC |

### 5.6 USSD

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `RCH-050` | USSD **MUST** run the same plugins and operations as the app, shown by the platform as text menus from the `ussd_menu` document; no behaviour of money **MUST** exist only on USSD. | E, C | High | SPEC |
| `RCH-051` | Every page **MUST** be at most 182 characters in GSM-7 or 70 in UCS-2 including navigation, with at most 6 choices; the check **MUST** test each text in every language with the longest values, also those of `ussd_page` ([proofs](../contracts/proofs.md) §2.5), and fail with `WLT-2470`. | U, P | Medium | SPEC |
| `RCH-052` | Numbers of choices **MUST** stay stable between releases; `0` goes back, `00` to the start and `98` shows more; a removed choice leaves its number unused for 180 days. | U | Medium | SPEC |
| `RCH-053` | The first input of send, pay, cash, balance, airtime and block a card **MUST** be reachable with at most 3 choices from the start menu. | U | Low | SPEC |
| `RCH-054` | A page **MUST** be answered within `reach.ussdPageTime`; if the outcome is not known then, the module **MUST** end the session saying the result follows by SMS, and send it. | L, F | High | SPEC |
| `RCH-055` | A session **MUST** stay within `reach.ussdSessionLimit`; a page near the limit **MUST** save the form and tell the customer how to continue. | F | Medium | SPEC |
| `RCH-056` | If a session is interrupted and the same number returns within `reach.ussdResume`, the module **MUST** offer to continue from the step before the PIN, with a fresh quote and without private pages opened before; later it **MUST** start anew and say so with `WLT-2471`. | E, F | High | SPEC |
| `RCH-057` | If the interruption was after the PIN, then the module **MUST NOT** ask the PIN again for the same movement; it **MUST** show the result and send it by SMS. | F, I | High | SPEC |
| `RCH-058` | If the network delivers one input twice, then the module **MUST** answer with the same page and create at most one movement, using an idempotency key made from session and step. | P, F | High | SPEC |
| `RCH-059` | Every page that asks for a PIN **MUST** have the text that `ussd_page` writes ([proofs](../contracts/proofs.md) §2.5); the document `ussd_menu` **MUST NOT** hold a text for it. A payment, a payer code, a change and a loan offer **MUST** be confirmed on such a page, with the PIN as the last input. Result and SMS **MUST** carry the reference. | E, S | High | SPEC |
| `RCH-060` | A direct code **MUST** only fill amount and receiver and lead to the confirmation page; the module **MUST** refuse a code containing a PIN or with wrong parts with `WLT-2472`, and never execute without confirmation. | S, E | High | SPEC |
| `RCH-061` | Before the PIN, a page **MUST NOT** show a name in full, a balance, a history or an identity number; masked names of payees, the number or account to which the person is about to pay, and the last four digits of a card are the only personal data allowed there. The PIN of a private page **MUST** open private pages for the rest of that session only and **MUST NOT** count as approval of any payment or change. | S | High | SPEC |
| `RCH-062` | When `identity` reports a wrong PIN, the module **MUST** show the tries left and end the session when locked, with the way to recover; it **MUST NOT** count attempts itself. | S, E | High | SPEC |
| `RCH-063` | A PIN **MUST NOT** be stored, logged, put in the form of the session or repeated on a page. | S | High | SPEC |
| `RCH-064` | Where the country pack sets `ussd.channelAllowed` false or requires `ussd.optInRequired` and the customer has not opted in, the module **MUST** refuse with `WLT-2473` and show how to opt in; the limits of channel `ussd` in `pricing` **MUST** apply. | E, S | High | SPEC |
| `RCH-065` | Where the operator charges for a session, the first page **MUST** say the cost; where the operator allows sessions without credit, the menu **MUST** work for a prepaid line without credit. | E, R | Medium | SPEC |
| `RCH-066` | The module **MUST** offer a simulator that runs every path of the tree with network loss, delay and duplicate input, used in CI. | C, F | Medium | SPEC |

### 5.7 Islamic finance

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `RCH-070` | An institution **MUST** be able to offer a whole window or single products, each with one contract type; texts of these products **MUST** use the words of that type in every language, and a check **MUST** fail on a forbidden word such as "interest". | U, C | High | SPEC |
| `RCH-071` | Money of window products **MUST** be held on separate ledger accounts and **MUST NOT** be mixed with, moved by interest to, or earn from interest-bearing products. | I, P | High | SPEC |
| `RCH-072` | A sale with mark-up **MUST** fix the price at signing; a release whose terms or fees raise it later **MUST** be refused, and a late-payment amount **MUST** be booked to `2510` for charity, never to income. | U, I | High | SPEC |
| `RCH-073` | Profit of sharing products **MUST** be shown as expected (marked as not guaranteed) and, once known, actual, with the period. | U, E | High | SPEC |
| `RCH-074` | If a product has no approval document of the board of scholars, or it expired, then `config.Validate` **MUST** refuse the release with `WLT-2460`, new sales **MUST** stop, and the document **MUST** be shown at the product. | U, E | High | SPEC |
| `RCH-075` | For window cards and payments the merchant categories in the product **MUST** be refused with `WLT-2461`; cards and payments ask `reach.CheckMerchantCategory`, and if it does not answer they **MUST** refuse. | I, F | High | SPEC |
| `RCH-076` | A switch to the window **MUST** need an approval of the exact terms; if interest-bearing products are open it **MUST** refuse with `WLT-2462` and list them; a repeated switch **MUST** have no second effect. | E, I | High | SPEC |
| `RCH-077` | A customer **MUST** be able to leave the window; open window products **MUST** run to their end under their contracts. | E | Medium | SPEC |
| `RCH-078` | The module **MUST** give the board a report by period: products, balances, charity amounts, blocked attempts, profit expected and actual, without personal data. | I | Medium | SPEC |

### 5.8 Measures and closing

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `RCH-080` | The module **MUST** count customers by language, mode, channel and screen reader, and success of key tasks per group, without party IDs; a screen reader is counted only with the consent purpose `insights`. | I, S | Medium | SPEC |
| `RCH-081` | If the success rate of a key task in a group is more than `reach.gapThreshold` below the others with at least `reach.gapSample` tries, then the module **MUST** raise a fault for staff. | U | Medium | SPEC |
| `RCH-082` | As `ClosureParticipant` the module **MUST** report no obligations and **MUST** delete the preferences and USSD sessions of a closed customer. | I | Low | SPEC |

## 6. Operations

| Operation | Caller | Purpose | Approval |
|---|---|---|---|
| `reach.GetTexts`, `GetLanguages`, `GetAudio` | anyone | Texts, formats and audio of a language | `none` |
| `reach.GetPreferences`, `SetPreferences` | `customer`, `agent`, `merchant`, `business` | Mode, light mode, calendar, reading aloud | `session` |
| `reach.OpenUssdSession`, `StepUssdSession`, `ResumeUssdSession` | `system` | Sessions for the platform | `none` |
| `reach.CheckMerchantCategory` | `system` | Blocked categories of a customer's window | `none` |
| `reach.GetWindowOffer` | `customer` | Products and terms of the window | `session` |
| `reach.SwitchWindow`, `LeaveWindow` | `customer` | Join or leave | `approve` |
| `reach.ReleaseTranslation` | `staff` | Release a machine draft | `permission` |
| `reach.GetBoardReport`, `GetAccessMeasures` | `staff` | Reports | `permission` |

## 7. Events

| Event | When | Content |
|---|---|---|
| `reach.preferenceChanged` | A preference changed | Party ID, field, value code |
| `reach.windowChanged` | Joined, leaving, left | Party ID, window, state |
| `reach.translationMissing` | A fallback was used | Text key, language |
| `reach.ussdSessionEnded` | Session finished, expired or blocked | Session ID, state, last path, movement ID |
| `reach.accessGapFound` | A group is behind | Task, group code, difference |

## 8. Errors

| Code | Reason | When | Customer sees |
|---|---|---|---|
| `WLT-2450` | `LANGUAGE_NOT_OFFERED` | Unknown or not offered | The languages offered |
| `WLT-2451` | `TEXT_INCOMPLETE` | Missing, too long or wrong placeholder | — (staff) |
| `WLT-2460` | `CONTRACT_APPROVAL_MISSING` | No valid approval document | This product cannot be offered at the moment |
| `WLT-2461` | `CATEGORY_NOT_PERMITTED` | Merchant category blocked in the window | This kind of seller is not allowed with this account |
| `WLT-2462` | `WINDOW_SWITCH_BLOCKED` | Open interest-bearing products | The products to close first |
| `WLT-2470` | `MENU_TOO_LONG` | A page breaks a length or choice rule | — (staff) |
| `WLT-2471` | `USSD_SESSION_EXPIRED` | Resume too late | Session ended; start again |
| `WLT-2472` | `USSD_CODE_INVALID` | Wrong direct code | Code not understood; use the menu |
| `WLT-2473` | `USSD_NOT_ENABLED` | Not allowed or no opt-in | How to switch USSD on |
| `WLT-2474` | `USSD_INPUT_INVALID` | Input not a choice or wrong format | The rule and the same page again |
| `WLT-2475` | `USSD_NOT_AVAILABLE` | A function not possible on USSD | Use the app or an agent |

## 9. Settings

| Key | Default | Bounds | Set by | Change |
|---|---|---|---|---|
| `reach.lightMode` | `auto` | `auto`, `on`, `off` | Institution, Customer | Live |
| `reach.simpleMode` | off | on, off | Institution, Customer | Live |
| `reach.slowSpeed` | 150 kbit/s | 50–1,000 | Installation, Institution | Live |
| `reach.ussdEnabled` | on | on, off; country pack decides | Country, Institution | Four-eyes |
| `reach.ussdSessionLimit` | 120 s | 30–180 s, not above the operator | Institution | Live |
| `reach.ussdPageTime` | 3 s | 1–5 s | Installation | Restart |
| `reach.ussdResume` | 5 min | 1–15 min | Institution | Live |
| `reach.ussdSessionCost` | none | text per language | Institution | Four-eyes |
| `reach.islamicWindow` | off | off, products, window | Institution | Four-eyes |
| `reach.gapThreshold` | 5 points | 2–20 | Institution | Live |
| `reach.gapSample` | 200 | 50–10,000 | Institution | Live |

## 10. Permissions

| Permission | Allows | Operations |
|---|---|---|
| `wallet.reach.view` | Read texts, menu, measures | `reach.GetAccessMeasures` |
| `wallet.reach.edit` | Edit texts, languages, menu | Drafts of `texts`, `languages`, `ussd_menu` |
| `wallet.reach.translate` | Release translations | `reach.ReleaseTranslation` |
| `wallet.reach.islamic` | Edit Islamic products and read board reports | `reach.GetBoardReport`; drafts of `islamic` |

## 11. App pages

| Plugin / page | Purpose | Guard | Special states |
|---|---|---|---|
| `starter` / `language` | Choose language before sign-in | none | Offline: languages kept on the device |
| `security` / `access` | Simple mode, light mode, calendar, reading aloud, data used | signed in | Light mode switched on automatically |
| `home` / `simple` | Four large actions | signed in, simple mode | Feature off: action hidden |
| `home` / `practice` | Guided first payment | signed in | Marked "practice" |
| `home` / `window` | Terms and switch to the Islamic window | signed in, `approve` | Blocked by open products |

**`starter` / `language`.** Each language in its own script with a speaker button; one tap applies.
**`security` / `access`.** `SettingsList`: language, mode, light mode with data used this month, calendar, read aloud, headphone hint.
**`home` / `simple`.** Four large cards with icon and label, balance with `MoneyText` and read aloud, a link back to the standard page.
**`home` / `window`.** `TermsViewer` with the approval document, contract types in plain words, open products that block, `ConsentCheckbox`, approval.

**USSD.** The tree in §15.

## 12. Portal pages

Languages and texts with length preview, USSD menu with simulator, Islamic products and board report, access measures: [operations portal](../ui/operations-portal.md).

## 13. Acceptance examples

| ID | Given | When | Then |
|---|---|---|---|
| `RCH-001/a` | A new text lacks the second language | The check runs | It fails and names key and language |
| `RCH-002/a` | A key is missing in the regional variant | The page opens | The parent language text shows; one event per day |
| `RCH-005/a` | A machine draft is in the release | `config.Validate` runs | It fails with `WLT-2451` |
| `RCH-011/a` | A payee name with a direction override character | An SMS is built | The character is removed and the name isolated |
| `RCH-020/a` | A due date on 2027-09-12 and a 13-month local calendar | The loan page shows it | Local date with 12 September 2027 beside it |
| `RCH-034/a` | A quote expires while a screen reader reads it | The customer continues | A new quote, with all input kept |
| `RCH-036/a` | TalkBack on, no headphones | A digit is entered | "2 of 4" is spoken, not the digit |
| `RCH-045/a` | The customer refused light mode 10 days ago | The connection is slow | It stays off |
| `RCH-051/a` | A UCS-2 page of 75 characters | The check runs | `WLT-2470` naming language and path |
| `RCH-056/a` | Session lost at the confirmation page | The number returns after 3 min, then after 6 min | Continue offered after sign-in; second time `WLT-2471` |
| `RCH-057/a` | The network drops just after the PIN | The customer dials again | The result of the first movement; no PIN, no second movement |
| `RCH-058/a` | The amount input arrives twice | Both are processed | The same page; one quote and at most one movement |
| `RCH-060/a` | The code `*123*1*0911234567*500#` | It is dialled | The confirmation page; nothing moves before the PIN |
| `RCH-060/b` | A code with a PIN as a fourth part | It is dialled | `WLT-2472`, nothing stored |
| `RCH-062/a` | 2 wrong PINs, 3 allowed | The third is wrong | Session ends, state `blocked` |
| `RCH-064/a` | Opt-in required and missing | A customer dials | `WLT-2473` with the way to opt in |
| `RCH-072/a` | A sale at 12,000 with a late payment | An amount of 200 is charged | Price stays 12,000; 200 is on `2510` |
| `RCH-074/a` | The approval document expired yesterday | A customer opens the product | No new sale, `WLT-2460` |
| `RCH-076/a` | An open interest-bearing deposit | The customer switches | `WLT-2462` listing the deposit |
| `RCH-081/a` | 90% success overall, 82% with a screen reader, 300 tries | The daily check runs | `reach.accessGapFound` |

## 14. Decisions taken here

| Decision | Reason | How to change it |
|---|---|---|
| The number given by the operator opens the menu; the PIN opens private pages once per session and ends every payment | Few inputs in a short session, nothing private without the PIN, and a proof of its own for each payment | `PLT-040`, `RCH-059`, `RCH-061` |
| Menu choices are fixed numbers, unused numbers stay unused | People learn codes by heart | `RCH-052` |
| The module counts no PIN attempts and sets no limits | `identity` and `pricing` own them | — |
| Islamic rules are product content with checks, not a separate product engine | The same services run both, with contract rules added | New contract type in §2.1 |
| Kind `islamic` is a document of `configuration` | Approval and history are needed | Add it to the list of kinds |
| Preferences are kept here, the language by `parties` | One store for personal data | — |

## 15. USSD menu tree

The menu opens without a PIN for a registered number. Pages marked ● show private data: page `P` comes before the first of them in a session. Page `W` comes before the page with the PIN when the quote carries a warning (`TRS-047`). Pages that block or stop something need no PIN. Every page also offers `0` back and `00` start. Texts are the first-language defaults in English; `{…}` are values. Pages with "Enter PIN" end an action and ask for it every time. Pages marked ▲ are written by `ussd_page` ([proofs](../contracts/proofs.md) §2.5); their text stands here only as an example.

| Path | Text (first language, English) | Input | Module operation | Role |
|---|---|---|---|---|
| `0` (unregistered) | 1 Register 2 Fees and rates 3 Find an agent 4 Language | choice | — | customer |
| `0.1` | Enter identity number | digits | `onboarding.Start` | customer |
| `0.1.1` | Enter date of birth DDMMYYYY | digits | `onboarding.SubmitStep` | customer |
| `0.1.2` | {masked name}? Terms by SMS. 1 Yes, I accept 2 No | choice | `onboarding.SubmitStep` | customer |
| `0.1.3`, `N` ▲ | Choose a new PIN; next page: Enter the new PIN again | PIN | `identity.SetPin`, `identity.CompleteRecovery` | customer |
| `0.2` | Fees and rates: {list} | choice | `pricing.GetFeeList` | customer |
| `0.3` | Enter area name | text | `agent.FindOutlets` | customer |
| `0.4` | Choose language: {list} | choice | `reach.GetLanguages` | customer |
| `P` ▲ | Enter PIN to see this page | PIN | `identity.VerifyUssdPin` | customer, agent |
| `W` | {warning}. 1 Stop 2 Go on | choice | `trust.AnswerWarning` | customer |
| `1` | 1 Send 2 Pay 3 Cash 4 Balance 5 Airtime 98 More | choice | `reach.StepUssdSession` | customer |
| `1.1` | Send to: 1 Saved 2 Phone 3 Bank account | choice | `transfer.ListPayees` | customer |
| `1.1.1` | Choose receiver: {list} | choice | `transfer.ListPayees` | customer |
| `1.1.2` | Enter phone number | phone | `transfer.CheckPayee` | customer |
| `1.1.3` | Enter account number | text | `transfer.CheckPayee` | customer |
| `1.1.A` | Enter amount | amount | `transfer.Prepare` | customer |
| `1.1.C` ▲ | Send {amount} to {number} {masked name}. Fee {fee}. Total {total}. Enter PIN | PIN | `movement.ApproveWithPin` | customer |
| `1.1.R` | Sent. Ref {reference} | end | `movement.Get` | customer |
| `1.2` | 1 Bill 2 Merchant code 3 Saved billers | choice | `payment.ListBillers` | customer |
| `1.2.1` | Enter bill number | text | `payment.GetBill` | customer |
| `1.2.2` | Enter merchant code | digits | `payment.PrepareMerchant` | customer |
| `1.2.C` ▲ | Pay {amount} to {number of the till or biller} {name}. Fee {fee}. Total {total}. Enter PIN | PIN | `movement.ApproveWithPin` | customer |
| `1.2.T` | Prepaid token: {token} | end | `payment.GetToken` | customer |
| `1.3` | 1 Take cash 2 Code for cash 3 Find agent | choice | — | customer |
| `1.3.1` | Enter agent number, then amount | digits | `agent.PrepareCashOut` | customer |
| `1.3.C` ▲ | Take {amount} at {number of the outlet} {name}. Fee {fee}. Total {total}. Enter PIN | PIN | `movement.ApproveWithPin` | customer |
| `1.3.2` | Enter largest amount, then agent number or 0 for any | amount, digits | `identity.PrepareApproval` | customer |
| `1.3.2.C` ▲ | Code for cash, up to {amount}, at {number of the outlet}. Enter PIN | PIN | `identity.CreatePayerCode` | customer |
| `1.4` ● | Balance {amount}. 1 Last movements 2 Statement by SMS | choice | `account.List` | customer |
| `1.4.1` ● | {last movements} | choice | `account.ListEntries` | customer |
| `1.4.2` ● | Statement sent by SMS | end | `account.RequestStatement` | customer |
| `1.5` | 1 My number 2 Other number | choice | `payment.PrepareAirtime` | customer |
| `1.5.C` ▲ | Airtime {amount} for {number}. Enter PIN | PIN | `movement.ApproveWithPin` | customer |
| `1.98` | 1 Waiting approvals 2 Cards 3 Loans 4 Savings 5 Security 6 Help | choice | `reach.StepUssdSession` | customer |
| `1.98.1` ● | {waiting requests}. Choose one | choice | `identity.ListOpenApprovals`, `business.ListWaiting` | customer |
| `1.98.1.C` ▲ | Pay {amount} to {number} {name}. Fee {fee}. Total {total}. Enter PIN | PIN | `movement.ApproveWithPin`, `business.DecideApproval` | customer |
| `1.98.2` | Block card: {list} | choice | `card.Freeze` | customer |
| `1.98.3` ● | 1 Loan balance 2 Repay 3 Small loan | choice | `lending.GetLoan` | customer |
| `1.98.3.2` | Enter amount to repay | amount | `lending.PrepareRepayment` | customer |
| `1.98.3.2.C` ▲ | Repay {amount} for {number of the loan}. Enter PIN | PIN | `movement.ApproveWithPin` | customer |
| `1.98.3.3` ▲ | Loan {amount}. Pay back {total} by {date}. Terms by SMS. Enter PIN | PIN | `lending.AcceptOffer` | customer |
| `1.98.4` ● | 1 Goals 2 Groups | choice | `savings.ListHoldings` | customer |
| `1.98.4.1`, `1.98.4.2` | Enter amount for {goal or group} | amount | `savings.PrepareContribution` | customer |
| `1.98.4.C` ▲ | Save {amount} to {number} {goal or group}. Enter PIN | PIN | `movement.ApproveWithPin` | customer |
| `1.98.5` | 1 Change PIN 2 Stop all 3 Limits 4 Language | choice | — | customer |
| `1.98.5.1` ▲ | Choose a new PIN; Enter the new PIN again; Enter the present PIN, one page each | PIN | `identity.ChangePin` | customer |
| `1.98.5.2` | Stop all payments now? 1 Yes. With an active stop: Stopped since {time}. 1 Keep the stop | choice | `trust.SetEmergencyStop`, `trust.KeepStop` | customer |
| `1.98.5.3` ● | {remaining limits} | end | `pricing.GetRemainingLimits` | customer |
| `1.98.5.4` | Choose language: {list} | choice | `party.Update` | customer |
| `1.98.6` | 1 Complaint state 2 Call me back 3 Messages 4 Points | choice | `support.GetServiceState` | customer |
| `1.98.6.1` ● | {complaint number}: {state}, answer by {date} | choice | `support.GetComplaint` | customer |
| `1.98.6.2` | Call back: 1 Morning 2 Afternoon | choice | `support.RequestCallback` | customer |
| `1.98.6.3` ● | {last messages} | choice | `message.ListInbox` | customer |
| `1.98.6.4` ● | Points {points} | end | `market.ListOffers` | customer |
| `2` (agent start) | 1 Cash in 2 Cash out 3 Float 4 Register 5 Commission 98 More | choice | `reach.StepUssdSession` | agent |
| `2.1` | Customer number, then amount | phone, amount | `agent.PrepareCashIn` | agent |
| `2.1.C` ▲ | Cash in {amount} for {number} {masked name}. Enter PIN | PIN | `movement.ApproveWithPin` | agent |
| `2.2` | 1 Customer confirms on own phone 2 Customer has a code | choice | `reach.StepUssdSession` | agent |
| `2.2.1` | Customer number, then amount | phone, amount | `agent.PrepareCashOut` | agent |
| `2.2.2` | Customer number, amount, then code | phone, amount, digits | `agent.PrepareCashOut` | agent |
| `2.2.2.C` ▲ | Hand over cash {amount} to {number} {masked name}. Enter PIN | PIN | `movement.ApproveWithPin` | agent |
| `2.2.W` | Waiting. Do not give cash until confirmed | end | `movement.Get` | agent |
| `2.2.R` | Confirmed. Hand over {amount}. Ref {reference} | end | `movement.Get` | agent |
| `2.3` ● | 1 Balance 2 Send float 3 Ask for float | choice | `agent.GetFloat` | agent |
| `2.3.2` | Agent number, then amount | digits, amount | `agent.PrepareFloatTransfer` | agent |
| `2.3.2.C` ▲ | Send float {amount} to {number of the outlet} {name}. Enter PIN | PIN | `movement.ApproveWithPin` | agent |
| `2.3.3` | Amount needed | amount | `agent.RequestFloat` | agent |
| `2.4` | Customer number; customer continues on own phone | phone | `onboarding.StartAssisted` | agent |
| `2.5` ● | Commission this month {amount} | end | `agent.GetCommission` | agent |
| `2.98` | 1 Add assistant 2 Complaint for customer 3 Find payment 4 Help | choice | `reach.StepUssdSession` | agent |
| `2.98.1` | Enter phone number of the assistant | phone | `identity.PrepareApproval` | agent |
| `2.98.1.C` ▲ | New assistant {number}. Enter PIN | PIN | `agent.AddAssistant` | agent |
| `2.98.2` | Customer number; customer confirms on own phone | phone | `support.OpenComplaintFor` | agent |
| `2.98.3` ● | Enter reference | text | `movement.GetByReference` | agent |
