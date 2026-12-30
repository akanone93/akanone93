# Security Centre and Protection from Fraud (`TRS`)

A person sees in one place how well access and money are protected, stops everything with one action, is warned before a payment that looks like a known fraud, and reports a fraud with steps that act at once. The module decides about no payment: `risk` decides, the guard and every other part enforce.

| | |
|---|---|
| Module | `trust` · prefix `TRS` · risk High |
| Depends on | `identity`, `risk`, `movement`, `cards`, `transfers`, `parties`, `support`, `messages`, `configuration`, `watch` |
| Used by | `reach` (USSD), `agents`, `operations`; `risk` and `messages` through events |
| Package and schema | `wallet/backend/modules/trust`, package `trust`, schema `trust` in `core` |
| Errors | `WLT-2400` to `WLT-2449` |

## 1. Scope

**In:** overview of the own security; emergency stop with its steps, its lift and the stop code; trusted person; waiting time or ban for first payments; warnings before a payment and the answers to them; reports of fraud, their immediate steps and what is kept at a receiver meanwhile; notices about current frauds; hints of the phone.
**Out:** decisions, rules, cases and lists (`risk`); phones, sessions, PIN and block of access (`identity`); controls of a card (`cards`); own limits (`pricing-limits`); recall of a payment (`transfers`); claims for money (`support`); calls of the institution and the answer to "is this call genuine" (`support`, `SUP-033`); the list of staff who opened a record (`operations`); stop orders (`watch`).

## 2. Data

No field is personal data. What a person writes about a fraud is a private text (`nte_`) in the vault.

### 2.1 `protection`

One row per party, also for companies.

| Field | Type | Notes |
|---|---|---|
| `party_id` | `pty_` | |
| `stop_state` | state of §3.1 | |
| `stop_by`, `stop_channel`, `stop_device_id` | code of §4.2, channel, `dev_` or empty | Who, where |
| `stop_at`, `stop_reason` | instant, code | `phone_lost`, `payment_unknown`, `code_told`, `pressure`, `other` |
| `order_id`, `order` | `stp_`, bytes | Stop order with the signature of the watch; the app checks and shows it |
| `lift_at`, `lift_device_id`, `lift_approval_id` | instant, `dev_`, `apr_` | Filled while `lifting` |
| `first_payment` | `at_once`, `wait`, `off` | First payment to a payee: at once, after a waiting time, not possible |
| `first_payment_wait` | duration | For `wait` |
| `pending`, `pending_from` | object, instant | A looser choice that has been confirmed and not yet started |

`stop_step`: `party_id`, `stop_at`, `step` (§4.1), `state` (`done`, `repeating`, `not_needed`), `done_at`, `count`.

### 2.2 `stop_code`

| Field | Type | Notes |
|---|---|---|
| `party_id` | `pty_` | At most one code per party |
| `code_mac` | bytes | `secret`; keyed hash of the 8 digits, key of this module |
| `created_at`, `last_used_at`, `wrong_tries` | instants, count of 24 h | |

### 2.3 `trusted_person`

| Field | Type | Notes |
|---|---|---|
| `relation_id` | `rel_` | Relation `trusted_person_of` in `parties` with the only right `confirm_payment` |
| `party_id`, `trusted_party_id` | `pty_` | |
| `above` | `Money` | From this amount the trusted person confirms |
| `also` | set of `first_payment`, `cash_out`, `abroad` | Kinds that always need the confirmation, whatever the amount |
| `state` | state of §3.2 | |
| `invited_at`, `active_at`, `ends_at` | instants | |

### 2.4 `warning_answer`

| Field | Type | Notes |
|---|---|---|
| `quote_id`, `party_id` | `qte_`, `pty_` | One row per quote and warning |
| `warning`, `text_version`, `language`, `channel` | codes | §16; `text_version` is the digest of the plugin release that showed the text |
| `shown_at`, `answered_at` | instants | |
| `answer` | `stopped`, `told_by_someone`, `goes_on` | Empty when the person left without an answer |
| `pass_hash` | bytes | Hash of the pass of the request that carried the answer |

### 2.5 `fraud_report`

| Field | Type | Notes |
|---|---|---|
| `id` | `frp_` | |
| `number` | text | Shown to the person, for calls and the police |
| `party_id`, `reported_by` | `pty_`, principal | The person, a guardian, an administrator, staff for a caller |
| `kind` | §17 | |
| `movement_ids` | list of `mov_`, at most 20 | |
| `answers`, `note_id` | codes, `nte_` or empty | Answers to the questions of the kind |
| `state`, `result` | state of §3.3; `confirmed`, `not_confirmed`, `false_report` | |
| `case_id`, `dispute_ids`, `recall_ids` | `cas_`, `dsp_`, IDs | Work in the other modules |
| `created_at`, `decide_by` | instants | |

`report_step`: `report_id`, `step` (§17), `target_id`, `state` (`done`, `offered`, `declined`, `repeating`, `not_possible`), `reason_code`, `at`.

`kept_amount`: `report_id`, `movement_id`, `wallet_id` of the receiver, `amount`, `restriction_id`, `ends_at`, `state` (`kept`, `released`, `returned`).

### 2.6 `fraud_notice`

| Field | Type | Notes |
|---|---|---|
| `id`, `state` | UUID; `draft`, `active`, `over` | |
| `texts` | language → title, text | Title and at most 60 words in every active language, written by staff and approved with the notice |
| `warnings` | codes of §16 | Shown also inside these warnings |
| `from`, `until` | instants | At most `trust.noticeLife` |

## 3. States

### 3.1 Emergency stop

```mermaid
stateDiagram-v2
  [*] --> none
  none --> active
  active --> lifting
  lifting --> active
  lifting --> none
  active --> none
```

| From | To | When |
|---|---|---|
| `none` | `active` | `trust.SetEmergencyStop` |
| `active` | `none` | The phone that set the stop takes it back within `trust.undoTime`; or two staff lift it after a check in person |
| `active` | `lifting` | The person confirmed the lift with `approve+` (§4.3) |
| `lifting` | `active` | Any way of §4.2 says "keep the stop", or a new stop is set |
| `lifting` | `none` | `trust.liftWait` has passed |

A stop never ends by itself.

### 3.2 Trusted person

| From | To | When |
|---|---|---|
| — | `invited` | The person confirmed the invitation with `approve+` |
| `invited` | `active` | The other person accepted on the own phone |
| `invited` | `ended` | Declined, withdrawn, or older than 7 d |
| `active` | `leaving` | The person confirmed the removal, or a looser scope, with `approve+` |
| `leaving` | `active` | The person withdrew the removal |
| `leaving` | `ended` | `trust.loosenWait` has passed |
| `active`, `leaving` | `ended` | The trusted person resigned, died, closed the relationship or is `restricted`; two staff after a check in person |

`ended` is final. A smaller scope during `leaving` starts as a new row when the old one ends.

### 3.3 Report

| From | To | When |
|---|---|---|
| — | `open` | `trust.ReportFraud` or `ReportFor`; the immediate steps start |
| `open` | `decided` | `risk.caseClosed` for the case of this report |
| `open` | `withdrawn` | The person says that it was a mistake, and no other report names the payee |
| `decided` | `open` | New facts within 30 d open a linked case |
| `decided` | `closed` | Money, disputes and recalls of the report have an end |

Final: `withdrawn`, `closed`.

## 4. How it works

### 4.1 What a stop does

| Step | Owner and operation | Effect |
|---|---|---|
| `payments` | `risk.SetProtection` | Every outgoing movement, new payee, change of phone number, raise of a limit and online card payment is refused on every channel. So are confirmations that this person gives for others |
| `exits` | `watch.RequestStop` with the scope `party:<id>` | The guard gives no permit for this person, whatever the cell says |
| `sessions` | `identity.EndSession`, end of the payer code | Every session ends except the one that set the stop |
| `cards` | `card.Freeze` | All cards |
| `waiting` | `movement.Cancel` | Outgoing movements that were started in the last `trust.stopCancelAge` and have not left |
| `message` | `trust.emergencyStopSet` | Every known address and every other phone, with "keep the stop" and "this was not me" |

- `payments` and `exits` start together and do not depend on each other. One of them is enough to keep the money in.
- Incoming money, reading, reports, messages and the agreed repayment of loans of this institution go on.
- Runs of schedules and automatic payments that fall into the stop are skipped, and the person sees which.
- For a company the stop covers its accounts. For an agent or merchant it covers float, payout and refunds of all outlets and shops.

### 4.2 Who may stop

A stop costs time but no money, so it asks for little.

| `stop_by` | Way | Needed |
|---|---|---|
| `person` | Own phone, signed in or not | One confirmation on the page. The request is signed by the phone key |
| `person` | USSD from the own number | Choice 1 in the menu. The operator confirms the number |
| `helper` | Another phone, website, help line, agent | Phone number and stop code; or phone number, date of birth and the last four characters of the identity document |
| `guardian`, `company` | Own session | Relation with the right `manage` |
| `staff` | Operations portal | Reason |
| `software` | A report or dispute of the kinds `not_me` and `phone_stolen` | The person chose it there |

The answer to a way without proof is always "The request was received", so that nobody learns whether a number is a customer.

### 4.3 Who may lift

| Way | Needed | Acts |
|---|---|---|
| Undo | The phone that set the stop, `approve+` | At once, within `trust.undoTime` |
| Own phone | `approve+` on a phone that was registered before the stop and is not in its cooling-off | After `trust.liftWait` |
| Own phone with face | As before, and a face check of `identity` | At once |
| Branch or agent of the class for identity checks | Check in person, then two staff signatures (`S2`) | At once |

`risk`, the guard and the watch each check the evidence of the person or both staff signatures themselves ([proofs](../contracts/proofs.md) §10). The word of this module is not enough. The lift frees payments and exits. Cards stay frozen and sessions stay ended until the person changes them.

### 4.4 Warning before a payment

```mermaid
sequenceDiagram
  participant A as App
  participant S as transfers
  participant M as movement
  participant R as risk
  participant T as trust
  A->>S: Prepare, with hints of the phone
  S->>M: Quote
  M->>R: Decide (preview)
  R-->>M: challenge, warning fake_bank_employee
  M-->>A: quote with content, code of the warning
  A->>T: GetWarning (quote)
  T-->>A: codes of warning and question, notices
  A->>T: AnswerWarning (goes_on), signed by the phone key
  T->>R: RecordWarningAnswer with this pass
  A->>M: Submit with the confirmation
  M->>R: Decide
  R-->>M: allow
```

`risk` checks the pass of the answer itself and compares quote, warning and person. If the answer is `told_by_someone`, then the payment is not refused by this module: the rules of `risk` decide, and the delivered rule holds it. If the answer is `stopped`, then the quote ends and the page offers a report.

### 4.5 Report of a fraud

1. The person chooses the kind and the payments. The first page asks nothing else.
2. The steps marked "at once" in §17 run before any further question. Each has a result that the page shows.
3. Questions, note and files follow. They can be left out and added later.
4. The module opens one case `customer_report` in `risk` and, for a payment that was lost, one dispute per movement in `support`.
5. A payment to another institution: `transfer.RequestRecall` with the reason `fraud` goes out at once, and the institution of the receiver is told within `complaints.fraudNotifyMinutes` of the country pack.
6. A payment inside the system: where the country permits it, the amount is kept at the receiver (§4.6).
7. When `risk` has decided, the person reads result and reason, money returns through dispute or recall, and the payee is blocked for further payments of this person.

### 4.6 Amount kept at the receiver

A fraudster empties the wallet within minutes. While `trust.keepAtReceiver` is on, a report keeps what is still there for a short time. It never takes money.

All conditions must hold: the payment was completed within `trust.keepWindow`; it was the first payment of this person to this receiver; the receiver is a person and no shop, outlet, company or institution; the report is confirmed with `approve`; the person has caused at most `trust.keepPerReporter` other kept amounts in 90 d.

`risk.KeepAmount` sets a restriction for this amount on the wallet, at most the amount of the payment and at most what is available, for `trust.keepTime`. The receiver is told the amount, the end and how to explain the payment, and nothing about the reporter. Without a decision until the end the amount is free again.

### 4.7 If this part is taken

| It could | Bound by |
|---|---|
| Stop persons | Stops without the signature of the person's phone count towards `watch.autoStopLimit` |
| Swallow a stop | The app shows a stop only as confirmed with the order signed by the watch; without it, it takes the second way (`TRS-013`) |
| Lift a stop or loosen a protection | Every enforcing part checks the evidence of the person itself |
| Hide or answer warnings | `risk` counts an answer only with the pass of the person's phone |
| Keep amounts of many receivers | `risk.KeepAmount` checks the report's confirmation and the conditions of §4.6 itself |
| Learn about persons | IDs, kinds and amounts of reports; no names and no texts |

## 5. Requirements

### 5.1 Overview

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `TRS-001` | `trust.GetSecurityOverview` **MUST** return the points of §18 that need attention, most important first, each as a code with its values, one action and the page where it is done; the page shows one sentence for each. If nothing needs attention, then it **MUST** say so. It **MUST NOT** return a score. | U, E | Medium | WIP |
| `TRS-002` | If a module that gives a point does not answer within 500 ms, then the overview **MUST** come without this point and say that it is incomplete. | F, L | Low | WIP |
| `TRS-003` | A person **MUST** be able to put off a point for 90 days; points marked "always" in §18 **MUST** stay. | U, E | Low | WIP |
| `TRS-004` | Emergency stop and report of a fraud **MUST** be the first two actions of the page and **MUST** work while every other part of the page fails. | F, E, A | High | SPEC |

### 5.2 Emergency stop

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `TRS-010` | When a stop is requested in a way of §4.2, the module **MUST** start `payments` and `exits` at the same moment. From 5 s afterwards no new outgoing movement and no permit of this person **MUST** be possible on any channel. | E, F, L | High | WIP |
| `TRS-011` | Each step of §4.1 **MUST** be recorded with its result. A step that fails **MUST** be repeated until it is done, also after a restart, and **MUST NOT** keep another step waiting. | F, I | High | WIP |
| `TRS-012` | A second request while a stop is active **MUST** succeed, change nothing and answer with the present state; while it is being lifted, it **MUST** set the stop back to `active`. | P, I | High | WIP |
| `TRS-013` | The app **MUST** show a stop as confirmed only after it has checked the order of the watch for this person ([proofs](../contracts/proofs.md) §10). Without the order after 10 s it **MUST** call `identity.BlockAccess`, repeat the stop, and show the number of the help line. | E, F, S | High | SPEC |
| `TRS-014` | A stop **MUST NOT** need a PIN, finger, face or code on a phone of the person or on USSD from the person's number, and **MUST** be possible on the start page of the app without sign-in and without loading anything: the plugin `access` is part of the installed app. | E, A | High | WIP |
| `TRS-015` | A request of a helper **MUST** be answered with the same text in the same time whether the number, code and data are right or not. After `trust.stopCodeTries` wrong attempts for one number in 24 h, only the other ways of §4.2 **MUST** work. | S, U | High | WIP |
| `TRS-016` | The stop code **MUST** be able to do one thing: set a stop. It **MUST** be shown once, stored as a keyed hash, and end when the person makes a new one or ends it. | S, U | Medium | WIP |
| `TRS-017` | A lift **MUST** act only with the evidence of §4.3. The module **MUST** hand this evidence to `risk` and `watch`, which check it themselves; without it they **MUST** refuse. | S, E | High | WIP |
| `TRS-018` | When a lift is confirmed, every known address and every phone **MUST** be told at once with the time at which it acts and the choice "keep the stop", which **MUST** work without sign-in and end the lift. | E, F | High | WIP |
| `TRS-019` | A phone that was registered after the stop, or is in its cooling-off or in the quiet period of the guard, **MUST NOT** be able to lift the stop, take it back or remove another protection (`WLT-2404`). | S, E | High | WIP |
| `TRS-020` | A stop **MUST NOT** cancel a movement that has left, destroy a schedule or delete data. After the lift, schedules continue with their next run; skipped runs **MUST NOT** be made up for without a new confirmation. | I, E | High | SPEC |
| `TRS-021` | When a stop starts, the person **MUST** see within one page: that it works and since when, what still works, the payments of the last 24 h with "this was not me", and how to end it. | E, A | High | SPEC |
| `TRS-022` | When staff or a helper have set the stop, the person **MUST** be told who, without a name: "staff", "a person with the stop code". | E | Medium | WIP |

### 5.3 Own protections

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `TRS-030` | A stricter choice **MUST** act at once with `session`. A looser one **MUST** need `approve+`, act after `trust.loosenWait`, be told to every known address and to the trusted person, and be withdrawable until then. | U, I, E | High | WIP |
| `TRS-031` | A person **MUST** be able to name up to two trusted persons. Each **MUST** be another verified person of at least the level `trust.trustedMinLevel`, accept on the own phone, and serve at most `trust.trustedFor` persons; otherwise `WLT-2410`. | I, S | High | WIP |
| `TRS-032` | Where a payment needs a trusted person, `movement` **MUST** wait for the confirmation of one of them for at most `trust.trustedAnswerTime` and then let it expire. The person who pays **MUST NOT** be able to confirm in this role, also not after a change of role. | I, S, F | High | WIP |
| `TRS-033` | The trusted person **MUST** see the name of the person who pays, amount, payee, warnings and time, and nothing else: no balance, no history, no other payment. | S, E | High | WIP |
| `TRS-034` | When the trusted person declines, the person **MUST** read "declined by the trusted person" and the note, and a payment with the same payee within 24 h **MUST** need the confirmation again. | E | Medium | WIP |
| `TRS-035` | A trusted person **MUST** be able to resign at any time. The person **MUST** be told, and **MUST** decide within 7 d on another one; until then the scope stays and payments in it need `approve+` and `trust.liftWait`. | I, E | Medium | WIP |
| `TRS-036` | The institution **MUST** be able to set a waiting time for first payments for groups of customers by age or level, never for all without a release of `configuration`. The person **MUST** be able to choose a longer one and, after `trust.loosenWait`, a shorter one down to that of the country pack. | U, I | Medium | WIP |
| `TRS-037` | With `first_payment` `wait`, the review page **MUST** name the time at which the money leaves and offer to cancel until then. With `off`, a new payee **MUST** be refused with `WLT-2412` and the way to change the choice. | E | Medium | WIP |

### 5.4 Warnings

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `TRS-040` | When a quote carries a warning, the module **MUST** return for this quote the codes of the warning and of its question (§16) and the active notices that belong to it. The page **MUST** show their texts in the language of the person, on USSD in a form of at most 140 characters. | U, C, E | High | WIP |
| `TRS-041` | The page of a warning **MUST** cover the whole screen and name what may be happening in the first line. "Stop this payment" **MUST** be the main button; the way on **MUST** be a plain button that works only after `trust.warningPause` and after the question is answered. | E, A | High | WIP |
| `TRS-042` | An answer **MUST** count only when it arrives as a request with a pass of the person's phone for this quote and this warning, or from the person's USSD session. `risk` **MUST** check this itself; an answer that only the app or this module states **MUST NOT** count. | S, P | High | WIP |
| `TRS-043` | An answer **MUST** be valid for one quote. A new quote **MUST** ask again, also for the same payee and amount. | P | Medium | WIP |
| `TRS-044` | A warning **MUST NOT** contain a name, blame the person, mention rules or lists, or promise that a payment is safe. A payment without a warning **MUST NOT** be described as checked. | U, R | High | WIP |
| `TRS-045` | The module **MUST** report per warning and week: shown, stopped, told by someone, gone on, later reported as fraud. If more than `trust.warningShare` of all payments of a day carry a warning, then staff **MUST** be told, because a warning that is seen often is not read. | I, U | Medium | WIP |
| `TRS-046` | Texts of warnings **MUST** exist in every active language and be readable aloud. A quote in a language without the text **MUST** use the first language of the institution, never none. | U, E, A | High | WIP |
| `TRS-047` | On USSD the question of the warning **MUST** be a step of its own before the PIN, with "Stop" as choice 1. | E | High | WIP |

### 5.5 Reports

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `TRS-050` | A report **MUST** be possible from every movement, card, payee, message and call page, from the overview, through the help line and at a branch, and **MUST** be accepted while the emergency stop is active. | E | High | WIP |
| `TRS-051` | The steps "at once" of §17 **MUST** start within 2 s after the kind and the payments were chosen, before any other question. Each result **MUST** be shown; a step that fails **MUST** be repeated and shown as not yet done. | E, F, L | High | WIP |
| `TRS-052` | For each reported payment to another institution, the recall with the reason `fraud` **MUST** leave within 60 s, and the notice to the receiving institution within `complaints.fraudNotifyMinutes`. | E, C, L | High | WIP |
| `TRS-053` | A report **MUST** open exactly one case in `risk` with the deadline `trust.reportDeadline` and, for each lost payment, one dispute in `support`, also when it is sent twice or two persons of a company report the same payment. | P, I | High | WIP |
| `TRS-054` | The person **MUST** receive a number, the time of the next answer and what is being done, at once in the app and as a message. Every step and the result **MUST** be told. | E | High | WIP |
| `TRS-055` | The page **MUST** state that the return of the money is not certain and **MUST NOT** ask for a PIN, code or payment in connection with a report. | E, R | High | WIP |
| `TRS-056` | An amount **MUST** be kept at a receiver only while `trust.keepAtReceiver` is on and all conditions of §4.6 hold, at most for `trust.keepTime`, unless staff prolong it with a decision. `risk` **MUST** check the conditions itself. | S, P, I | High | WIP |
| `TRS-057` | The receiver **MUST** be told at once: the amount, the end, that an explanation is possible, and that the rest of the money is free. The receiver **MUST NOT** learn who reported. | E, S | High | WIP |
| `TRS-058` | When a case ends as `false_report`, a kept amount **MUST** be free within 1 min and the receiver told. After two such results in 12 months, reports of this person **MUST NOT** keep amounts any more; they **MUST** still be worked on. | I, E | High | WIP |
| `TRS-059` | If two or more persons report the same receiver within 7 days, then the module **MUST** join the cases, raise their priority and tell the fraud desk at once. | I | High | WIP |
| `TRS-060` | A member of staff who enters a report for a caller **MUST** first prove the caller with `support`; without proof only the emergency stop and a report without payments **MUST** be possible. | S, E | High | WIP |
| `TRS-061` | When the result is `confirmed`, the module **MUST** block the payee for this person, offer new secrets where the kind was `secret_told`, and publish `trust.fraudReportDecided`, so that `risk` counts it. | I, E | Medium | WIP |

### 5.6 Notices and hints

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `TRS-070` | Staff with the right **MUST** be able to publish a notice about a current fraud, with a second person, in every active language, for at most `trust.noticeLife`. At most `trust.noticeMax` **MUST** be active at a time. | E, S | Medium | WIP |
| `TRS-071` | An active notice **MUST** appear on the start page once per person until it is read, and inside the warnings it names. | E | Low | WIP |
| `TRS-075` | The app **MUST** send the hints of §15 with every preparation of a payment and every confirmation as `yes`, `no` or `unknown` with their time. A hint older than `trust.hintMaxAge` **MUST** count as `unknown`. | U, E | High | WIP |
| `TRS-076` | A hint **MUST** be used only to make a decision stricter. A missing, false or contradicting hint **MUST NOT** lower what is asked. | P, S | High | WIP |
| `TRS-077` | The app **MUST NOT** ask for a permission of the phone for a hint, read the names of other apps out of it, or send more than the values of §15. The privacy notice **MUST** name them. | S, R | High | SPEC |
| `TRS-078` | While `remote_control` or `screen_shared` is `yes`, the pages for PIN, codes and payer codes **MUST NOT** open, and the page **MUST** say why and how to end the sharing. | E | High | SPEC |

### 5.7 Abuse, privacy and faults

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `TRS-080` | A person **MUST** see and change only the own protection and reports, those of a ward, and those of a company with the right `manage`; everything else **MUST** be answered with `WLT-0004`. | S | High | WIP |
| `TRS-081` | More than `trust.stopsPerNetwork` stops without a signed request from one network address, outlet or member of staff in an hour **MUST** be refused with the text of §4.2 and reported to `risk`. | S, U | High | WIP |
| `TRS-082` | If this module does not work, then `watch`, `identity.BlockAccess`, `card.Freeze` and USSD **MUST** still be able to stop access and money, and an active stop **MUST** stay in force. | F, E | High | WIP |
| `TRS-083` | If a warning cannot be loaded, then the payment **MUST NOT** go on without it; the page **MUST** offer to try again and to call the institution. | F, E | High | WIP |
| `TRS-084` | At the service levels `safe` and `read_only`, stop, "keep the stop" and reports **MUST** work, and a lift or looser choice **MUST** be refused with `WLT-0017`. | F, E | High | WIP |
| `TRS-085` | As a `ClosureParticipant` the module **MUST** list open reports and kept amounts as obligations, and at closing end relations of trusted persons and the stop code. | I | Medium | WIP |

## 6. Operations

| Operation | Caller | Purpose | Approval |
|---|---|---|---|
| `trust.GetSecurityOverview`, `PutOffPoint` | `customer`, `business` | Points that need attention; put one off | `session` |
| `trust.SetEmergencyStop` | `customer`, `business`, `agent`, `staff` | Start a stop | `none`, `permission+reason` |
| `trust.GetEmergencyStop` | `customer`, `business`, `staff` | State, steps, signed order | `session`, `permission` |
| `trust.KeepStop` | `customer`, `business` | End a running lift, or undo within `trust.undoTime` | `none`, `approve+` for the undo |
| `trust.LiftEmergencyStop` | `customer`, `business`, `staff` | Lift | `approve+`, `four-eyes+reason` |
| `trust.CreateStopCode` | `customer` | New stop code, shown once | `approve` |
| `trust.EndStopCode` | `customer` | End the stop code | `session` |
| `trust.GetProtection` | `customer`, `business`, `staff` | Stop, trusted persons, choice for first payments; for staff also the answers to warnings | `session`, `permission` |
| `trust.SetProtection` | `customer`, `business` | Choose for first payments | `session`, `approve+` when looser |
| `trust.InviteTrustedPerson`, `RemoveTrustedPerson` | `customer` | Name, change or remove a trusted person | `approve+` |
| `trust.AnswerInvitation` | `customer` | The trusted person accepts or declines | `approve` |
| `trust.Resign` | `customer` | The trusted person resigns | `session` |
| `trust.GetWarning`, `AnswerWarning` | `customer`, `agent`, `business` | Codes and notices for a quote; answer | `session` |
| `trust.ReportFraud`, `AddToReport`, `WithdrawReport` | `customer`, `business`, `agent`, `merchant` | Report, later facts, withdrawal | `session`, `approve` to keep an amount |
| `trust.GetReport`, `ListReports` | `customer`, `business`, `agent`, `merchant`, `staff` | State with steps | `session`, `permission` |
| `trust.GetReportNote` | `staff` | The sealed note of one fraud report; each reading recorded | `permission+reason` |
| `trust.ReportFor` | `staff` | Report for a caller or visitor | `permission+reason` |
| `trust.PublishFraudNotice` | `staff` | Notice about a current fraud | `four-eyes` |
| `trust.EndFraudNotice` | `staff` | End the notice | `permission+reason` |
| `trust.GetWarningReport` | `staff` | Effect of warnings | `permission` |
| `trust.ListObligations`, `CloseAll` | `system` | `ClosureParticipant` | `none` |

Staff decide the case of a report with `risk.DecideCase`.

## 7. Events

| Event | When | Content |
|---|---|---|
| `trust.emergencyStopSet` | A stop started | Party ID, who set it, channel, reason code, order ID |
| `trust.stopLiftRequested` | A lift was confirmed | Party ID, device ID, time at which it acts |
| `trust.emergencyStopLifted` | A stop ended | Party ID, way of §4.3 |
| `trust.protectionChanged` | A choice acts or waits | Party ID, kind, stricter or looser, start |
| `trust.trustedPersonChanged` | A state of §3.2 changed | Relation ID, both party IDs, state |
| `trust.warningShown` | A warning was answered or left | Quote ID, party ID, warning, answer |
| `trust.fraudReported` | A report was opened | Report ID, party ID, kind, movement IDs, party ID of the payee where inside |
| `trust.fraudReportDecided` | The case was decided | Report ID, party ID, result |
| `trust.amountKept`, `trust.amountReleased` | An amount at a receiver was kept, or is free | Report ID, party ID of the receiver, amount, end |

## 8. Errors

| Code | Reason | When | Customer sees |
|---|---|---|---|
| `WLT-2400` | `STOP_NOT_CONFIRMED` | `payments` or `exits` not done after 10 s | The stop is not confirmed yet. It is being repeated. Help line: the number |
| `WLT-2401` | `NO_STOP` | Lift or "keep" without a stop | No emergency stop is active |
| `WLT-2402` | `UNDO_OVER` | `trust.undoTime` has passed or other phone | The stop can be ended with a confirmation |
| `WLT-2403` | `LIFT_WAITING` | A lift is already running | The stop ends at the time shown |
| `WLT-2404` | `DEVICE_TOO_NEW` | `TRS-019` | This phone was registered too recently. An older phone or a branch can do this |
| `WLT-2405` | `HELPER_REFUSED` | `TRS-015`, `TRS-081` | The request was received |
| `WLT-2410` | `TRUSTED_NOT_POSSIBLE` | `TRS-031`: level, number, same person | This person cannot be a trusted person |
| `WLT-2411` | `TRUSTED_NEEDED` | Payment in the scope of a trusted person | The trusted person has to confirm this payment |
| `WLT-2412` | `NEW_PAYEES_OFF` | `first_payment` is `off` | Payments to new receivers are switched off in the security centre |
| `WLT-2413` | `LOOSENING_WAITS` | A looser choice before its time | This change starts at the time shown |
| `WLT-2420` | `WARNING_NOT_ANSWERED` | Submission without an answer | Please read the warning first |
| `WLT-2421` | `WARNING_TOO_EARLY` | Answer `goes_on` before `trust.warningPause` | — (the button is not active yet) |
| `WLT-2422` | `WARNING_NOT_FOR_QUOTE` | Answer for another quote, warning or person | Please start the payment again |
| `WLT-2430` | `REPORT_NOT_POSSIBLE` | Movement of another person, or older than `trust.reportWindow` | This payment cannot be reported here. The help line can assist |
| `WLT-2431` | `ALREADY_REPORTED` | An open report names the payment | This payment has been reported. The report is shown |
| `WLT-2432` | `REPORT_IN_WORK` | Withdrawal while others report the same receiver | The report stays open because others have reported the same receiver |
| `WLT-2440` | `NOTICE_LIMIT` | More than `trust.noticeMax` notices | — (staff) |

## 9. Settings

| Key | Default | Bounds | Set by | Change |
|---|---|---|---|---|
| `trust.undoTime` | 5 min | 0–15 min | Institution | Four-eyes |
| `trust.liftWait` | 4 h | 0–72 h | Country, Institution | Four-eyes |
| `trust.stopCancelAge` | 24 h | 1–72 h | Institution | Four-eyes |
| `trust.stopCodeTries` | 5 | 3–10 | Institution | Four-eyes |
| `trust.stopsPerNetwork` | 5 | 1–50 | Institution | Four-eyes |
| `trust.loosenWait` | 24 h | 4–168 h | Country, Institution | Four-eyes |
| `trust.firstPaymentWait` | 0 | 0–72 h | Country, Institution by age or level, Customer | Four-eyes |
| `trust.trustedMinLevel` | 2 | 1–3 | Institution | Four-eyes |
| `trust.trustedFor` | 5 | 1–20 | Institution | Live |
| `trust.trustedAnswerTime` | 24 h | 1–72 h | Institution | Live |
| `trust.warningPause` | 10 s | 3–60 s | Institution, by warning | Live |
| `trust.warningShare` | 2% | 0.5–10% | Institution | Live |
| `trust.reportWindow` | 400 d | 30–800 d | Country, Institution | Four-eyes |
| `trust.reportDeadline` | 2 h | 15 min–24 h | Country, Institution | Four-eyes |
| `trust.keepAtReceiver` | off | on, off | Country | Four-eyes |
| `trust.keepWindow` | 24 h | 1–72 h | Country, Institution | Four-eyes |
| `trust.keepTime` | 24 h | 1–72 h | Country, Institution | Four-eyes |
| `trust.keepPerReporter` | 2 | 1–5 | Institution | Four-eyes |
| `trust.noticeMax`, `trust.noticeLife` | 2, 30 d | 1–5, 1–90 d | Institution | Live |
| `trust.hintMaxAge` | 60 s | 10–300 s | Installation | Live |
| `trust.outdatedAfter` | 365 d | 90–1,095 d | Institution | Live |

## 10. Permissions

| Permission | Allows | Operations |
|---|---|---|
| `wallet.trust.view` | Read protection, stops, reports and answers to warnings of a customer | `trust.GetEmergencyStop`, `GetProtection`, `GetReport`, `ListReports`, `GetWarningReport` |
| `wallet.trust.stop` | Set an emergency stop for a customer | `trust.SetEmergencyStop` |
| `wallet.trust.lift` | Sign a lift after a check in person | `trust.LiftEmergencyStop` |
| `wallet.trust.note` | Read the note of a fraud report | `trust.GetReportNote` |
| `wallet.trust.report` | Enter a report for a caller or visitor | `trust.ReportFor` |
| `wallet.trust.notice` | Prepare, sign or end a notice about a fraud | `trust.PublishFraudNotice`, `EndFraudNotice` |

## 11. App pages

| Plugin / page | Purpose | Guard | Special states |
|---|---|---|---|
| `security` / `overview` | Stop, report, points that need attention, links | signed in | Stop active: §5.2; incomplete; nothing to do |
| `security` / `stop` | Set, follow and end the stop; stop code | signed in | Not confirmed; lift running with its time |
| `security` / `protections` | First payments, trusted persons, limits, cards | signed in, `approve+` when looser | Change waiting with cancel; trusted person has resigned |
| `security` / `trusted_person` | Invite, scope; page of the trusted person with open requests | signed in | Invitation open; person cannot be chosen |
| `security` / `warning` | Warning before a payment | signed in, quote | Could not be loaded; read aloud |
| `security` / `report` | Kind, payments, steps, questions | signed in | Already reported; a step not done yet |
| `security` / `report_state` | Number, steps, result | signed in | More facts asked; closed |

**`security` / `overview`.** Top to bottom: the button "Stop everything" in the full width and "Report a fraud" below it; one sentence on the state; at most three points as cards with one action each, the rest behind "Show all"; links as a `SettingsList`: phones and sessions, sign-in methods, limits, protections, cards, consents and partners, who has looked at the data, own data, "Is the bank calling?"; the text "The bank never asks for a PIN, a code or a payment" always at the end. With an active stop, the top shows since when it works, what still works, and "End the stop".

**`security` / `stop`.** Before: what stops and what goes on, in two short lists, and one button. The start page and the lock page of the plugin `access` carry the same button. This plugin is part of the installed app, so that the button works without sign-in and without loading anything. After: a `StatusTimeline` with each step and its time, "Confirmed by the safety service" with the time of the signed order, payments of the last 24 h with "This was not me", then "Report a fraud" and "End the stop".

**`security` / `warning`.** Whole screen in the warning colour, no way back by gesture. Large first line (§16), two or three sentences, active notice, a speaker button; the question with two equal choices; then "Stop this payment" as main button and, after `trust.warningPause` with a visible countdown, "Go on anyway" as plain text button. The amount and the name of the receiver stand at the top. After "Somebody told me to": the text changes to "Hang up now. The bank, the police and authorities never do this", with "Call the bank" and "Stop this payment"; "Go on anyway" stays, and the payment is checked by staff.

**`security` / `report`.** First page: kinds as large cards in plain words ("I did not make this payment", "I was tricked"), then the payments with check marks. Second page: the steps as they are done, each with a tick or a repeat sign, and buttons for the offered ones. Third page: questions, note, files (`FileUploader`), "Send later" possible. End: number, next answer, the number of the police or authority from the contact list, what to do and not to do now.

**`security` / `trusted_person`.** Explanation with an example, choice from known payees or by phone number, amount (`AmountInput`), kinds as switches, confirmation. The trusted person sees invitation and requests with `StatusTimeline`; each request opens the confirmation of the platform.

**USSD.** Emergency stop, keep the stop, warning before a payment, trusted person's answer. Report and lift need the app, the help line or a branch.

## 12. Portal pages

Reports with steps, kept amounts and case; stop and lift for a customer; effect of warnings per week; notices about frauds: [operations portal](../ui/operations-portal.md).

## 13. Acceptance examples

| ID | Given | When | Then |
|---|---|---|---|
| `TRS-010/a` | A customer with two phones, a card and a transfer of ETB 900 that waits for the guard | "Stop everything" is pressed on the second phone at 14:02:00 | By 14:02:05 a transfer in the app, on USSD and with the card is refused; the ETB 900 are cancelled and available; the first phone is signed out |
| `TRS-011/a` | `cards` does not answer | A stop is set | Payments and exits are stopped within 5 s; the page shows "Cards: being repeated"; after the return of `cards` the card is frozen without a further action |
| `TRS-013/a` | A taken-over `trust` answers "stopped" and does nothing | The app receives no signed order for 10 s | The app blocks access through `identity`, shows "not confirmed" and the number of the help line |
| `TRS-012/a` | A lift confirmed at 09:00 acts at 13:00 | At 11:00 the owner chooses "keep the stop" on USSD | The stop is `active`; at 13:00 nothing changes |
| `TRS-015/a` | A stranger tries stop codes for a number | The sixth attempt within 24 h is the right code | "The request was received"; no stop; the owner can still stop on the own phone |
| `TRS-019/a` | A thief with the PIN registers a new phone while a stop is active | He asks for the lift | `WLT-2404`; the owner is told on the old phone |
| `TRS-017/a` | A taken-over `trust` tells `risk` that a stop was lifted, without evidence | A payment is submitted | `refuse` with `OWN_STOP`; the watch opens a finding |
| `TRS-030/a` | Trusted person for payments from ETB 5,000 | At 10:00 the person removes the trusted person and at 15:00 sends ETB 8,000 | The payment waits for the trusted person; the removal acts the next day at 10:00; the trusted person was told at 10:00 |
| `TRS-032/a` | A payment of ETB 8,000 needs the trusted person, who does not answer | 24 h pass | The movement is `expired`, the hold released, both persons told |
| `TRS-041/a` | A first payment of ETB 20,000 during a phone call | The review page is confirmed | The warning `fake_bank_employee` covers the screen; "Go on anyway" is not active for 10 s and before the question is answered |
| `TRS-042/a` | A changed app reports "answered" without a request to the module | The payment is submitted | `challenge`, naming the warning; no money moves |
| `TRS-044/a` | A new text says "This payment was checked and is safe" | The text is checked | Refused by the rule on forbidden statements |
| `TRS-047/a` | A payment by USSD with the warning `wrong_transfer` | The session continues | One step "Money came by mistake? Use Send back. 1 Stop 2 Go on" before the PIN |
| `TRS-052/a` | A person reports an instant payment of ETB 12,000 to another bank, made 6 min ago | The kind "I was tricked" is chosen | The recall leaves within 60 s, the other bank is told within 30 min, one case and one dispute exist |
| `TRS-056/a` | Keeping is on; a first payment of ETB 3,000 to a person, 40 min ago; the receiver has ETB 1,200 left | It is reported and confirmed | ETB 1,200 are kept until the same time of the next day; later incoming money is free |
| `TRS-056/b` | The same payment to a shop | It is reported | Nothing is kept; the case goes to staff |
| `TRS-058/a` | Staff decide `false_report` at 16:00 | — | At 16:01 the amount is free and the receiver told |
| `TRS-053/a` | The report is sent twice because of a lost answer | Both arrive | One report, one case, one dispute |
| `TRS-078/a` | A program for remote control shows the screen | The person opens the payer code | The page does not open and names the reason |
| `TRS-082/a` | `trust` is down for 1 h | An owner presses "Stop everything" on the start screen | Access is blocked through `identity`; the page says that cards and payments follow; an earlier stop stays in force |

## 14. Decisions taken here

| Decision | Reason | How to change it |
|---|---|---|
| No PIN and no proof for a stop | Seconds count, and a false stop costs only time | `TRS-014` |
| A stop code on paper | A person without a phone has no other proof at hand; the code can do no harm | `trust.CreateStopCode` |
| `trust.firstPaymentWait` and `trust.warningPause` have one value for the institution, whatever the age, level or warning | Values by age, level or warning have no written format yet | A format in §15 of configuration.md |
| A lift waits 4 h | A thief with phone and PIN could otherwise lift it at once | `trust.liftWait` |
| The app checks the signature of the watch | A stop that is only claimed is worse than none | `TRS-013` |
| No score for security | A number invites comparison and hides what has to be done | — |
| No page to check whether a number was reported | It would tell fraudsters which accounts are burnt, and accuse people without a decision | ADR |
| No second PIN for use under threat | It is widely known, so a robber asks for it. Hidden amounts, waiting times and the trusted person help more | ADR |
| Warnings are rare, large and slow | Short hints beside the button are not read | `trust.warningPause`, `trust.warningShare` |
| Keeping an amount at the receiver is off until a country switches it on | It touches the money of a person who has not been heard | `trust.keepAtReceiver` |
| Hints only make things stricter | A phone under foreign control can lie | `TRS-076` |
| Every lift passes through `lifting`, the immediate ones too, and ends only with the yes of `risk` and of `watch`; a refusal returns to `active` and sends `payments` and `exits` again | One way to `none`, checked by the database | `TRS-017` |
| While a call of a lift may still arrive (twice the step limit), no `payments` or `exits` counts as done | A late lift must not undo a new stop | `TRS-012` |
| The phone that set a stop can take it back also when it set it without sign-in; the undo asks for `approve+` | `TRS-014` lets it stop without sign-in | `TRS-019` |
| `keep` never ends a stop; only `undo` does | Keeping must work without sign-in | `TRS-018` |
| A guardian does not lift with an own phone | The document does not say so: refused | `trust.LiftEmergencyStop` |
| Without settings a stop uses the defaults and a lift is refused; at an unknown service level a lift is refused | Unknown is never a yes | `TRS-084` |
| Wrong tries of a helper are counted per number over both ways; a source that is not known is refused | Else guessing is not limited | `TRS-015`, `TRS-081` |
| A repeat of `CreateStopCode` answers without the code | The code is shown once | `TRS-016` |
| A phone that may not lift may neither make nor end a stop code | Both remove a protection | `TRS-019` |
| Steps are not sent any more after the stop has ended | A late step would stop a person who was let go | `TRS-011` |
| A trusted person is a person of the level, of age and not restricted; no answer of the register is a refusal | `TRS-031` names the level; the stricter reading for minors | `TRS-031` |
| Invitations count to the two of a person; only accepted ones count to `trust.trustedFor` | Else anybody could use up the places of another | `trust.trustedFor` |
| One looser choice for first payments waits at a time (`WLT-2413`); choosing the present or a stricter one withdraws it | A second request must not move the first | `trust.SetProtection` |
| The scope of a trusted person who resigned stays until a new one asks no less, or the person releases it with `approve+` and `trust.loosenWait` | `TRS-035`: the scope stays | `TRS-035` |
| Every confirmation of a change is checked by `identity` over the request and used once | The list of change subjects in proofs has no `trust_*` | proofs §10 |
| `movement` also asks `trust` what a trusted person is shown, hands over the refusal of one, and asks what a first payment to a new payee does | `TRS-033`, `TRS-034`, `TRS-037`; ADR W-0022 (typed function) | `trusted_view`, `decline_payment`, `first_payment_rule` |
| After a refusal, every payment of this payer to that payee needs the confirmation for 24 hours, whatever the amount; the note is kept sealed | `TRS-034` | — |
| The start page asks `trust` for the unread notices and says which was read | `TRS-071`; §6 has no operation for it | `start_page_notices`, `note_notice_read` |
| The texts of warnings are checked before a release against words for each language from the text pack; a language without them releases nothing, and every text needs a recording | `TRS-044`, `TRS-046`; what is not known is refused | `check_warning_texts`, `warning_language` |
| A hint without a time, older than `trust.hintMaxAge` or dated later counts as `unknown` | `TRS-075` | `counted_hint` |
| The report of warnings counts for each week of the range; "later reported as fraud" comes from the quotes that the program names for the reported payments, and the report is refused while it does not | `TRS-045`; `trust` keeps movements, not quotes | `quotes_of` |
| A guardian chooses for a ward only what is as strict or stricter for first payments, and names no trusted person | ADR W-0022: stricter protections yes; a confirmation by the guardian shows no wish of the ward to be looser | `trust.SetProtection` |
| The signed evidence of staff stands with the request layer; `trust` hands on who signed, and the program adds the signatures for `risk` and the watch to check | A module is given no signatures | `LiftProof` |
| `movement` asks `trust` whether a payment waits, is held or is free, and records the confirmation of the trusted person there, once, over the same amount, payee and kinds, within `trust.trustedAnswerTime` | ADR W-0022 (typed function); `TRS-032` | `trusted_rule`, `confirm_payment` |
| Amounts in another currency than that of the scope need the confirmation, and a confirmation counts only while its relation lives and the trusted person has no stop | Unknown is never less strict | `trusted_rule` |
| A warning that the module does not know refuses the whole answer of `GetWarning` | It could not be shown, and leaving it out would hide it | `trust.GetWarning` |
| Where `trust.warningPause` is not known it is 60 s; an answer in a language that is not active is refused | Unknown never makes the way shorter; a text that does not exist was not read | `TRS-041`, `TRS-046` |
| An answer is final; the same answer is handed to `risk` again until it has taken it, and counts only then | `TRS-042`, `TRS-043` | `trust.AnswerWarning` |
| A notice counts against `trust.noticeMax` from its publishing until its end, also before it begins; its texts cannot be added to later | The second person signed what stands there | `trust.PublishFraudNotice` |
| A payment of somebody else is answered with `WLT-0004`; one of the future, too old or already returned, and a change to a withdrawn or closed report, with `WLT-2430` | `TRS-080` is a `MUST`; the text of `WLT-2430` fits the rest | §8 |
| A payment stays named by a decided or closed report (`WLT-2431`); only a withdrawal frees it | One case and one dispute for each lost payment | `TRS-053` |
| Every report opens one case, also `suspicious_contact`, which names no payment | `TRS-053` | §17 |
| Without the answer of `movement` a report with payments is refused (`WLT-0010`) | Who paid is not known | `TRS-053` |
| A withdrawal ends neither the emergency stop nor what was already sent; steps not yet done are dropped | The document names no way to take them back | §3.3 |
| For a caller who is not proved, staff get the stop and the case; no other step acts | `TRS-060` | `TRS-060` |
| Staff read and enter no report whose reporter or receiver is themselves or a relative | The receiver never learns who reported | `TRS-057` |
| An amount is kept only for the kinds `not_me` and `tricked`, and not for a report that staff entered | §17 names the kept amount for these two; staff have no confirmation of the person | §17 |
| Where keeping is off or `identity` does not answer, the report is taken, nothing is kept and the step says why | A report is urgent; unknown is never a yes | `TRS-056` |
| Withdrawing a report that keeps an amount needs `approve` | §6 names `approve` for keeping; giving it up is as strong | `trust.WithdrawReport` |
| At its end a kept amount is marked free only when `risk` says that it holds nothing | Staff may have prolonged it | `TRS-056` |
| A looser choice is a looser choice for first payments, a removal or a looser scope of a trusted person; making and ending a stop code are not | `TRS-084` names lifts and looser choices | `TRS-084` |
| Closing ends relations on both sides and the stop code, and leaves reports and kept amounts as they are; a receiver's kept amount is an obligation without a reference | Work on a fraud goes on; the receiver never learns who reported | `TRS-085` |
| An addition to an open report with nothing new answers with the report and changes nothing | The sample of the interface asks it; a phone that sends again after a lost answer gets no refusal | `trust.AddToReport` |
| The key of `ReportFor` belongs to the staff member, so the same key for another caller is `WLT-0007` | One key is one intention of one caller of the operation | `trust.ReportFor` |
| The note of a report (ADR W-0022) is read one report at a time, with a reason; each reading writes a record that nobody changes before the words leave; not by the party, a receiver or a declared relative of one of them | ADR W-0022, `STF-015`: a receiver must not learn who reported | `trust.note_read` |
| The warning page shows one general first line, no speaker, no block of the back gesture; the pause is 10 s and fixed in the page | The words by warning code and the setting are not given to the page | Give the page the texts and `trust.warningPause` |
| At the door of every program a stop of a person refuses every change except the list in `kit/program/src/stopped.rs` (session, keep, set and lift the stop, report, the steps that only stop, inbox read); answering a question of another stays refused | §4.1, §4.3, `TRS-012`, `TRS-050` | A line in the table, with its test |

## 15. Hints of the phone

Read from the runtime of the platform, which gives them to a page on request, without a permission that the person has to give. They are neither complete nor certain. A hint that the runtime does not give counts as `unknown`.

| Hint | Android | iOS | `yes` when |
|---|---|---|---|
| `phone_call` | `AudioManager.getMode()` | `CXCallObserver.calls` | A phone or internet call is active |
| `screen_shared` | `WindowManager.addScreenRecordingCallback` (from version 15); active displays of the kind presentation before | `UITraitCollection.sceneCaptureState`, `UIScreen.isCaptured` | The picture is recorded, mirrored or shared |
| `remote_control` | Enabled accessibility services that may perform gestures and are not on the list of known aids; input that does not come from the touch screen | `unknown` | Another program can operate the app |
| `covered` | Touch events with the mark "obscured" | `unknown` | Another window lies over the app |
| `system_outdated` | `Build.VERSION.SECURITY_PATCH` | Version of the system | Older than `trust.outdatedAfter` |

- The list of known aids (screen readers, switch control) is part of the release. A person who uses one is not disturbed.
- Secret input, confirmation and pages with codes hide themselves from pictures and refuse covered touches in any case; the hints do not replace this.

## 16. Warnings

The module sends the code. The texts below are the English base of the translations, which belong to the plugins that show a payment. The call with the answer names release and language, and so the text that was read. The question is always "Did somebody ask for this payment or explain how to do it?" with "Nobody" and "Somebody told me to", unless the table names another.

| Code | First line | Text | Question of its own |
|---|---|---|---|
| `fake_bank_employee` | The bank never calls to ask for a payment | Whoever calls and speaks of a danger to the money is a fraudster, also when the number on the screen looks right. There is no "safe account". The right step is to hang up | — |
| `fake_police` | Police and authorities never ask for a transfer | Fines, taxes and investigations are never settled by moving money to a private account or by a payment on the phone. The right step is to hang up and to ask the authority itself | — |
| `remote_access` | Somebody else may see or control this phone | A program is sharing the screen. Nobody from the bank needs that. The right step is to end the program and to remove it | Is somebody helping with this payment right now? |
| `investment` | High profit without risk does not exist | Fraudsters show false profits and pay small sums back first, so that people send more. A licensed provider can be found in the list of the authority | Was the offer found through a message, an advertisement or a new acquaintance? |
| `family_emergency` | Is it really the person? | Fraudsters write "I have a new number" or copy a voice and ask for quick help. The right step is to call the person on the old number | Has the person been called on the known number? |
| `job_or_prize` | Nobody pays to receive a job, a loan or a prize | Fees for a job, a loan, a prize or a visa that have to be paid first are a fraud | Is this payment a fee for something that comes later? |
| `romance` | Never send money to somebody who was never met | Fraudsters build a friendship for weeks and then need money for a journey, a hospital or customs | Has the person been met in real life? |
| `marketplace_goods` | Goods paid before they are seen often never arrive | The payment is final. A payment on delivery or through the shop with buyer protection is safer | Have the goods been seen? |
| `wrong_transfer` | Money came by mistake? | Fraudsters invent a message about money that never arrived. The list of entries shows what has really arrived. "Send back" on the received payment is the safe way | Is the received amount in the list of entries? |
| `unusual_payment` | This payment is unusual | It is much larger than other payments, or goes to a new receiver at an unusual time. A payment cannot be taken back | — |

## 17. Kinds of report

"At once" means without a further question. "Offered" means one button each.

| Kind | Plain words | At once | Offered | Questions |
|---|---|---|---|---|
| `not_me` | I did not make this payment | Emergency stop, recall or kept amount, dispute | Remove a phone, new PIN, replace the card | When noticed; phone or card in the own hands; code or PIN told to somebody |
| `tricked` | I made this payment and was tricked | Recall or kept amount, dispute, payee blocked | Emergency stop, own waiting time for first payments | How the contact began; what was promised; where the account came from |
| `secret_told` | I told somebody a PIN, a code or card details | Sessions on other phones end, payer code ends | New PIN, freeze cards, emergency stop | Which secret; when |
| `phone_stolen` | My phone or SIM is gone, or has no service | Emergency stop, phone blocked | Recovery on another phone, new number | Since when; PIN written down somewhere |
| `remote_access` | Somebody had access to my phone | Emergency stop | Remove the phone, new PIN from another phone | Which program; how long |
| `false_shop` | Goods or service never came | Dispute | Block the shop for own payments | What was ordered; promise of the shop |
| `suspicious_contact` | Strange call, message or website, nothing lost | — | Text of the message, number, address as a note | How; what was asked for |
| `outlet_or_staff` | An agent, shop or member of staff did something wrong | Case for the group that checks its own people, not visible to the outlet or team | Emergency stop | Place, time, amount |

Reports of the kind `suspicious_contact` go to the list for notices and need no single decision.

## 18. Points of the overview

For a person. For a company the page adds the points of [business](business.md) `BUS-116`.

| Point | Attention when | Action | Put off |
|---|---|---|---|
| Open report or stop | A report is `open`, or a stop is active | Show it | always |
| New phone or recovery | Less than 7 d ago and not confirmed as own | "This was me" or stop | always |
| Finger or face | Possible on the phone and not used | Switch on | yes |
| Second proof | No second phone and no trusted person | Add one | yes |
| PIN | Older than 730 d, or reported as told | Change it | yes |
| Old phones | A phone not used for 90 d | Remove it | yes |
| Stop code | None made | Make one | yes |
| Address for messages | Only one known address | Add an email address | yes |
| Notifications | Switched off on this phone | Open the settings of the phone | yes |
| System of the phone | `system_outdated` is `yes` | How to update | yes |
| Partners | A partner with access not used for 90 d | Review | yes |
| Limits | Own limit at the maximum and never used above a tenth of it in 180 d | Lower it | yes |
