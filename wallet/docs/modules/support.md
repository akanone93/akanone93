# Help, Complaints and Disputes (`SUP`)

One place answers people who need help. It holds the help articles, the conversations with staff, the calls, the complaints with their legal deadlines, the disputes about single movements, and the public state of the services. It never books money: it decides, and the module that owns the money carries out the decision.

| | |
|---|---|
| Module | `support` · prefix `SUP` · risk High |
| Depends on | `movement`, `accounts`, `parties`, `messages`, `risk`, `connectors` (`support_desk`), `configuration` |
| Used by | `operations`, `messages`, every plugin through help links; `cards` announces card disputes to it |
| Package and schema | `wallet/backend/modules/support`, schema `support` in `core` |
| Errors | `WLT-2300` to `WLT-2349` |

## 1. Scope

**In:** help articles and their search, conversations, attached files and voice messages, the automatic assistant, calls and proof of the caller, call-back requests, complaints, disputes about movements, the service state page, the satisfaction question, case work of staff, access for agents, branches, letters and USSD, measures.
**Out:** booking money (`movement`, `ops`), card scheme processing (`cards`), fraud cases and risk rules (`risk`, `trust`), delivery of messages (`messages`), planned maintenance notices (`configuration`), the staff queue pages (`operations`), retention periods (`consent`).

## 2. Data

Free text written by any person is stored in the vault with `party.PutNote`; the tables hold only the reference (`nte_`). Files are in object storage, encrypted per object; the tables hold the reference.

### 2.1 Help content (documents of `configuration`, kind `help`)

| Field | Type | Notes |
|---|---|---|
| `code` | text | Stable identifier of the article |
| `title`, `body`, `audio` | per language | Markdown; `audio` is optional short spoken help |
| `links` | list | Page names, error codes, movement types |
| `audience` | list of roles | customer, agent, merchant, business |
| `public` | yes, no | Readable before sign-in |
| `offline_rank` | integer or empty | Order among the articles kept on the device |

The same kind holds the category tree of complaints, the answer templates and the questions of each dispute kind.

### 2.2 `article_feedback` and `search_miss`

| Field | Type | Notes |
|---|---|---|
| `article_code`, `version`, `language` | | |
| `helped` | yes, no | One per party and version; a later answer replaces it |
| `query`, `language`, `count`, `day` | text, code, integer, date | Searches without result; digits and addresses are removed before storing |

### 2.3 `conversation`

| Field | Type | Notes |
|---|---|---|
| `id` | `cnv_` | |
| `party_id` | ID | |
| `context` | page, movement, card, error code | Only what the customer confirmed |
| `state` | code | §3.1 |
| `team`, `assignee` | code, staff ID | |
| `language` | code | |
| `channel` | `app`, `ussd`, `business` | |
| `external_ref` | text | Ticket of the connector `support_desk` |
| `quality`, `satisfaction` | integer | Staff mark; answer of the customer |

`conversation_message`: `conversation_id`, `seq`, `author` (`customer`, `staff`, `assistant`, `system`), `note_ref`, `attachment` references, `created_at`. `attachment`: `id`, `kind` (`file`, `voice`), object reference, size, type, hash, `scan` (`checking`, `clean`, `rejected`).

### 2.4 `call` and `callback`

| Field | Type | Notes |
|---|---|---|
| `call_code` | digits, keyed hash, `secret` | One per call from the app, used once |
| `party_id`, `direction`, `staff_id` | | `in` or `out` |
| `confirmation` | `none`, `asked`, `confirmed`, `declined`, `expired` | With `approval_id` when confirmed |
| `callback.wanted_from`, `.wanted_to`, `.topic`, `.state` | instant, code | `requested`, `done`, `missed`, `cancelled` |

### 2.5 `complaint`

| Field | Type | Notes |
|---|---|---|
| `id`, `number` | `cmp_`, text | The number is ten characters and a check character, built as a movement reference |
| `party_id` | ID | |
| `source` | `app`, `ussd`, `ops`, `agent`, `branch`, `letter`, `business` | |
| `category`, `movement_id` | code, ID or empty | |
| `note_ref`, `files` | references | |
| `about_staff`, `about_team` | ID or empty | Excluded from handling |
| `state`, `level` | code, 1 or 2 | §3.2 |
| `received_at`, `due_at`, `unit` | instant, instant, `business_days` or `calendar_days` | |
| `team`, `assignee` | | |
| `outcome` | `upheld`, `partly`, `rejected`, `withdrawn` | |
| `answer_note_ref`, `answer_document` | references | |
| `root_cause` | code | Required to close |
| `compensation_movement_id` | ID or empty | |

`case_step`: subject ID, step, actor, time, reason code. It is append-only and measures the time per step.

### 2.6 `dispute`

| Field | Type | Notes |
|---|---|---|
| `id`, `number` | `dsp_`, text | |
| `movement_id`, `party_id`, `other_party_id` | IDs | |
| `kind` | code | §15 |
| `answers` | codes and amounts, `note_ref` | |
| `evidence` | list | Kind, source, time, reference; never changed |
| `state`, `due_at` | code, instant | §3.3 |
| `provisional_movement_id` | ID or empty | |
| `result` | `reversal`, `refund`, `return`, `chargeback`, `adjustment`, `delivered`, `refused`, `withdrawn` | `delivered`: what was missing has come, and no money goes back |
| `result_amount`, `result_movement_id`, `reason_code` | | |
| `card_dispute_ref` | text | For card disputes |

### 2.7 `service_notice`

| Field | Type | Notes |
|---|---|---|
| `id` | `ntc_` | |
| `services`, `channels` | lists | Capability names |
| `text` | per language | One text for app, USSD and portals |
| `from`, `expected_until`, `state` | instant, code | §3.4 |

`notice_watch`: `notice_id`, `party_id`.

## 3. States

### 3.1 Conversation

```mermaid
stateDiagram-v2
  [*] --> open
  open --> waiting_staff
  waiting_staff --> waiting_customer
  waiting_customer --> waiting_staff
  waiting_staff --> solved
  waiting_customer --> solved
  solved --> waiting_staff
  solved --> closed
  closed --> [*]
```

| From | To | When |
|---|---|---|
| — | `open` | Started, or with the assistant |
| `open` | `waiting_staff` | A message needs a person |
| `waiting_staff` | `waiting_customer` | Staff or assistant answered |
| `waiting_customer` | `waiting_staff` | The customer wrote |
| `waiting_staff`, `waiting_customer` | `solved` | Staff or the customer marked it solved |
| `waiting_customer` | `solved` | No answer for `support.conversationIdle` |
| `solved` | `waiting_staff` | The customer wrote within `support.conversationReopen` |
| `solved` | `closed` | That time passed; `closed` is final |

### 3.2 Complaint

```mermaid
stateDiagram-v2
  [*] --> received
  received --> checking
  checking --> waiting_customer
  waiting_customer --> checking
  checking --> answered
  checking --> escalated
  escalated --> answered
  answered --> reopened
  reopened --> checking
  answered --> closed
  closed --> [*]
```

| From | To | When |
|---|---|---|
| — | `received` | Registered; number given |
| `received`, `reopened` | `checking` | A person claimed it |
| `checking`, `escalated` | `waiting_customer` | A question was sent |
| `waiting_customer` | `checking` | An answer arrived, or `support.customerReplyTime` passed |
| `received`, `checking`, `waiting_customer`, `reopened` | `escalated` | The whole time passed, or staff or the customer raised it to the second level |
| `checking`, `escalated`, `received` | `answered` | The written answer was released |
| `answered` | `reopened` | The customer disagreed within `support.reopenWindow` |
| `answered` | `closed` | The window passed or the customer accepted |
| any but `closed` | `closed` | The customer withdrew it; outcome `withdrawn` |

`closed` is final.

### 3.3 Dispute

```mermaid
stateDiagram-v2
  [*] --> opened
  opened --> collecting
  collecting --> waiting_other_side
  collecting --> deciding
  waiting_other_side --> deciding
  deciding --> decided
  decided --> appealed
  appealed --> deciding
  decided --> closed
  closed --> [*]
```

| From | To | When |
|---|---|---|
| — | `opened` | Created by a customer, staff, system or card event |
| `opened` | `collecting` | Automatic evidence is being gathered |
| `collecting` | `waiting_other_side` | The kind has another side to hear |
| `collecting` | `deciding` | No other side |
| `waiting_other_side` | `deciding` | Answer received or its time passed |
| `deciding` | `decided` | A result was approved |
| `decided` | `appealed` | A party appealed within `support.appealWindow`, once |
| `appealed` | `deciding` | Another person took it |
| `decided` | `closed` | The result was carried out and the appeal window passed |
| `opened`, `collecting`, `waiting_other_side`, `deciding` | `closed` | Withdrawn by the customer, or closed with `delivered` |

`closed` is final.

### 3.4 Service notice

| From | To | When |
|---|---|---|
| — | `published` | Staff published a fault |
| `published` | `published` | Text or expected end changed |
| `published` | `over` | Staff declared it ended; final |
| `published` | `withdrawn` | Published in error, with a reason; final |

## 4. How a case runs

```mermaid
sequenceDiagram
  participant C as Customer
  participant S as support
  participant M as movement
  participant Q as Staff queue
  C->>S: OpenDispute (movement, kind, answers)
  S->>M: Get (state, charges, history)
  S->>S: collect evidence, protective steps
  S->>Q: item with priority and deadline
  Q->>S: DecideDispute (result, reason)
  Q->>M: reversal or adjustment by its owner
  M-->>S: movement.linked or movement.completed
  S-->>C: result and reference
```

## 5. Requirements

### 5.1 Help articles

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `SUP-001` | Help articles **MUST** be documents of kind `help` with one text per language of the institution; a release with a missing language **MUST** fail the check of `configuration`. | U, C | Low | WIP |
| `SUP-002` | When an error with a code is shown and a released article links that code, the app **MUST** offer that article; otherwise it **MUST** offer the help search with the page as context. | E | Low | WIP |
| `SUP-003` | `support.SearchHelp` **MUST** find a word with one wrong, missing or swapped letter when it has 4 to 7 letters and with two when longer, in every language, ignoring marks that the language treats as equal. | U, P | Low | WIP |
| `SUP-004` | If a search finds nothing, then the module **MUST** record the text without digits, addresses and links in `search_miss`, count it per day, and show editors the list by count. | U, S | Medium | WIP |
| `SUP-005` | Public articles **MUST** be readable without sign-in, and the app **MUST** keep the first `support.offlineArticles` by `offline_rank` in the chosen language for use without a connection. | E | Low | WIP |
| `SUP-006` | A reader **MUST** be able to say "helped" or "not helped" once per article version; a second answer **MUST** replace the first, and editors **MUST** see the shares. | U | Low | WIP |

### 5.2 Conversations

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `SUP-010` | When a customer starts a conversation from a page, the module **MUST** attach the movement, card or error of the page only if the customer ticked it; the tick **MUST** be off until set. | E, S | Medium | WIP |
| `SUP-011` | Before and during a conversation the module **MUST** show the opening hours and the expected waiting time, computed from the median of the last `support.waitSample` first answers of that team; outside the hours it **MUST** show the next opening time. | U, E | Low | WIP |
| `SUP-012` | If the same message with the same `Idempotency-Key` arrives twice, or the app sends it again after a lost connection, then the module **MUST** store it once and keep the order of `seq`. | I, F | Medium | WIP |
| `SUP-013` | If a customer already has `support.openConversations` open conversations, then `support.StartConversation` **MUST** refuse with `WLT-2301` and show the open ones. | U | Low | WIP |
| `SUP-014` | A file or voice message **MUST** be accepted only within `support.fileMaxSize`, `support.voiceMaxLength`, the allowed types and `support.filesPerCase`; the type **MUST** be read from the content; otherwise `WLT-2302`. | U, S | Medium | WIP |
| `SUP-015` | A file **MUST NOT** be downloadable by anyone before `file_scan.Scan` marked it `clean`; a `rejected` file **MUST** be deleted and the sender told; while the scanner does not answer the file stays `checking` and staff are alerted after `support.scanTimeout`. | S, F | High | WIP |
| `SUP-016` | Staff **MUST** see masked customer data; a full value **MUST** be opened only with a reason through `ops.OpenCustomer`, and templates and notes **MUST** refuse card numbers, PINs and codes with `WLT-2303`. | S, E | High | WIP |
| `SUP-017` | A hand-over to another team **MUST** carry a note and keep the history and waiting start; the customer **MUST NOT** be asked to repeat the facts. | I | Low | WIP |
| `SUP-018` | If two staff claim one conversation at once, then exactly one **MUST** succeed and the other receive `WLT-0006`; a claim without activity for `support.claimIdle` **MUST** return to the team. | I | Medium | WIP |
| `SUP-020` | Where `support.mode` is `external`, the module **MUST** mirror conversations to the connector `support_desk` with `CreateTicket`, `AddMessage` and `CloseTicket`, keeping its own copy; complaints and disputes **MUST** stay in the module. | C | Medium | WIP |
| `SUP-021` | If the external desk does not answer, then the module **MUST** accept messages, queue them in order and repeat until delivered, and **MUST** alert staff after `support.deskDelayAlert`; a repeated or late `TicketUpdated` **MUST** have no second effect. | C, F | Medium | WIP |

### 5.3 Automatic assistant

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `SUP-025` | Where `support.assistant` is on, the assistant **MUST** answer only from released articles and the state of the customer's own movements, and **MUST** mark every answer as automatic. | U, S, R | High | WIP |
| `SUP-026` | When the customer asks for a person, or after two answers marked "not helped" or without an answer, the module **MUST** move the conversation to `waiting_staff` with the whole history. If the assistant fails, answers later than `support.assistantTimeout`, or cites no released source, then the module **MUST** discard the answer and hand over to staff. | E, F, U | Medium | WIP |
| `SUP-027` | The assistant **MUST NOT** call any operation that changes state other than its own messages and the hand-over, **MUST NOT** ask for a PIN, password, code or card number, and **MUST** delete such values typed by the customer before storing. | S | High | WIP |

### 5.4 Calls

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `SUP-030` | When a signed-in customer starts a call, `support.StartCall` **MUST** return the institution's number and a one-time code valid for `support.callCodeLifetime`; `support.CheckCallCode` **MUST** mark the caller as proven once only. | E, S | High | WIP |
| `SUP-031` | If a call code is wrong, used or expired, then the module **MUST** refuse with `WLT-2305` and record the attempt; after 3 wrong codes on one staff session it **MUST** raise an alert. | S | High | WIP |
| `SUP-032` | Staff **MUST** be able to ask the customer for a confirmation in the app; the sheet **MUST** say that it only identifies the caller and moves no money, and needs `identity.PrepareApproval`; without an answer within `support.confirmLifetime` it **MUST** become `expired`. | E, S | High | WIP |
| `SUP-033` | When staff call a customer, they **MUST** register the call with `support.VerifyCaller` first, and the app **MUST** show "The institution is calling" only while such a call is open, at most `support.outgoingCallLifetime`; if none is open the app **MUST** say that the institution is not calling and offer the fraud report. | E, S | High | WIP |
| `SUP-034` | A customer **MUST** be able to ask for a call back within opening hours; a second open request **MUST** replace the first; a request not served by its end **MUST** become `missed`, be raised in priority and the customer told. | E | Low | WIP |

### 5.5 Complaints

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `SUP-040` | A complaint **MUST** be accepted from app, USSD, business portal, agent, branch, letter and staff; a letter or branch entry **MUST** use the date of receipt, not of entry, as `received_at`. | E | High | WIP |
| `SUP-041` | When a complaint is registered, the module **MUST** give the number and date of answer in the same response, publish `support.complaintReceived`, and put an item in the queue `complaints`. | I, E | High | WIP |
| `SUP-042` | The date of answer **MUST** be computed from `support.complaintDeadline` of the category, in business days or calendar days with the calendar of `configuration`, ending at the close of that day; the time **MUST NOT** stop while the module waits for the customer. | U, P | High | WIP |
| `SUP-043` | If an open complaint of the same party, movement and category exists, then `support.OpenComplaint` **MUST** refuse with `WLT-2310` and give its number. | U, I | Low | WIP |
| `SUP-044` | At 50% of the time without a claim the module **MUST** alert the team lead; at 80% without an answer it **MUST** raise the priority and alert the lead; at 100% it **MUST** set `escalated`, alert the head of complaints and publish `support.complaintEscalated`. | U, F | High | WIP |
| `SUP-045` | When `support.noticeBefore` remains and no answer is released, the module **MUST** send one intermediate notice with the reason and date, through `support.complaintDelayed`. | E, F | High | WIP |
| `SUP-046` | An answer **MUST** be written, state the finding, the reason and the way to the body named in the country pack, and be released as a document and inbox entry; a release without reason code and root cause **MUST** be refused with `WLT-2311`. | E | High | WIP |
| `SUP-047` | A complaint **MUST** be reopenable within `support.reopenWindow`, with a new date of answer of `support.reopenTime`; later `support.ReopenComplaint` **MUST** refuse with `WLT-2312` and offer a new linked complaint. | U, E | Medium | WIP |
| `SUP-048` | Compensation **MUST** be only an `adjustment` movement through `ops.PrepareAdjustment` and `ops.ApproveAdjustment` with a second person, up to `support.compensationMax`; the module **MUST NOT** book money. | I, S | High | WIP |
| `SUP-049` | A complaint about a member of staff **MUST NOT** be shown to, assigned to or decided by that person or that person's team; an assignment that tries **MUST** be refused with `WLT-2313` and recorded. | S | High | WIP |
| `SUP-050` | Every complaint **MUST** carry category and root cause at closing, and the module **MUST** give a monthly report of numbers, times, outcomes, reopened and root causes for `reporting`. | I | Medium | WIP |
| `SUP-051` | `support.ListOwnCases` **MUST** list every complaint and dispute of the party for which the person acts, open ones first, with number, state and date of answer. For a company it **MUST** name the user who opened each. | E, S | Low | WIP |

### 5.6 Disputes

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `SUP-060` | `support.OpenDispute` **MUST** accept one movement of the customer and one kind of §15; a movement of another party **MUST** be answered with `WLT-0004`, and a kind that does not fit the movement type with `WLT-2320`. | U, S | High | WIP |
| `SUP-061` | If an open dispute exists for the movement, then a second **MUST** be refused with `WLT-2321`; two requests at the same moment **MUST** create one. | I | Medium | WIP |
| `SUP-062` | If the movement is older than `support.disputeWindow` of the kind, then the module **MUST** refuse with `WLT-2322` and offer a complaint. | U | High | WIP |
| `SUP-063` | When a dispute is opened, the module **MUST** collect the evidence of §15 itself, store it unchanged with source and time, and **MUST NOT** ask the customer for facts that it holds. | I | Medium | WIP |
| `SUP-064` | When a dispute is opened, the module **MUST** offer or carry out the protective steps of §15 at once; a step that fails **MUST** be repeated and put in the queue, without stopping the dispute. | E, F | High | WIP |
| `SUP-065` | Where `support.provisionalCredit` allows it for the kind and amount, staff **MUST** book it as an `adjustment` with a second person within `support.provisionalTime`; if the dispute is refused or the result pays the customer, then it **MUST** be taken back with `movement.Reverse` after a notice. | I, E | High | WIP |
| `SUP-091` | Where `liability.creditDays` of the place sets a period and a dispute of the kind `not_me` or an error of the institution is not decided at its end, the module **MUST** have the amount credited at once with a `dispute_credit` movement by rule, up to `liability.creditMax`; for the part above it, staff **MUST** be asked two business days before the end, and the watch **MUST** report a period that has passed. | F, I, E | High | WIP |
| `SUP-092` | The part of an unauthorised payment that the customer bears **MUST NOT** be above `liability.customerMax` for the time of the report, and **MUST** be nothing for what happened after the report. The decision **MUST** show how it was worked out. | U, P | High | WIP |
| `SUP-093` | A payment that a person confirmed because of a deception **MUST** be a dispute of the kind `tricked`. It **MUST** be accepted from the report in `trust`, on the help line and at a branch, whatever the pack says about a refund, and **MUST** be answered with its number and the time of the decision within `complaints.ackHours`. | E, I | High | WIP |
| `SUP-094` | Where `tricked.refund` of the place is on, the loss **MUST** be refunded unless staff prove a reason of `tricked.refusalReasons`; a report within `tricked.reportDays` is in time. The burden **MUST** lie with the institution. A refusal **MUST** need two staff and **MUST** state the reason, its proof and the way to the authority. | E, S | High | WIP |
| `SUP-095` | The decision **MUST** fall within `tricked.decideDays` after the report, and the money **MUST** be booked within `tricked.refundHours` after it. Staff **MUST** be alerted at half and at 80% of each period, and the watch **MUST** report one that has passed. | F, I | High | WIP |
| `SUP-096` | The refund **MUST** be the loss, at most `tricked.refundMax`, less at most `tricked.excessMax`. All payments of one deception **MUST** count as one case with one excess. The decision **MUST** show how the amount was worked out. | U, P | High | WIP |
| `SUP-097` | The refund **MUST NOT** wait for another institution. The share of the other one (`tricked.receiverShare`) **MUST** stand as a claim in `settlement` until it is paid. Money that comes back by a recall **MUST** be set against refund and claims, so that no loss is paid twice. | P, F | High | WIP |
| `SUP-098` | Where the deceived person is a customer of another institution and the money arrived here, the claim of that institution **MUST** be a case with a deadline, **MUST** be decided by two staff, and **MUST NOT** be paid above the share of the pack and the amount received. | I, S | High | WIP |
| `SUP-099` | If the name check did not run or was wrong, a warning that was due was not shown, or an alert about this payment was left open, then the case **MUST** show it as evidence by itself, and a refusal for negligence **MUST NOT** be possible. The same holds for a person with a mark of `PTY-109`. | U, S | High | WIP |
| `SUP-066` | Where the kind has another side, the module **MUST** send that party the reference, amount, time and question, never more customer data than it already holds, and give it `support.otherSideTime`; silence **MUST** lead to a decision on the evidence. | E, S, F | High | WIP |
| `SUP-067` | A decision **MUST** have a result, amount, reason code and text, **MUST** be approved by a second person above `support.fourEyesAmount` and always for `not_me`, and **MUST NOT** be taken by a party to the movement. | U, S | High | WIP |
| `SUP-068` | A result **MUST** be carried out only by the owner: `reversal` by `movement.Reverse`, `refund` by the merchant module, `return` by the recall of transfers, `chargeback` by `cards`, `adjustment` by `operations`; the module **MUST** record the movement and close only after `movement.linked` or `movement.completed`. If carrying out a result fails or stays unknown for `support.executionTime`, then the dispute **MUST** stay `decided`, the queue item **MUST** be raised and the customer told; the module **MUST NOT** start a second route. | I, F | High | WIP |
| `SUP-070` | A party **MUST** be able to appeal once within `support.appealWindow`; the appeal **MUST** be decided by another person than the first. | U, S | Medium | WIP |
| `SUP-071` | When a movement fails or settlement opens an exception and money left the customer without a completed payment, the module **MUST** open a system dispute `failed_but_charged` with result `reversal` prepared and tell the customer, unless the engine has already released the money. If a customer opens `failed_but_charged` while the movement is `pending` with unknown outcome, then the module **MUST** refuse with `WLT-2323`, show the expected time and open the dispute itself when the movement fails with money taken. | I, F, E | High | WIP |
| `SUP-072` | When `payment.tokenMissing` arrives, the module **MUST** open one system dispute `not_delivered` for the movement, ask the biller through it, and tell the customer the number and the date of the answer. When `payment.tokenReady` arrives for it, the module **MUST** close it with the result `delivered`. | I, F | High | WIP |
| `SUP-073` | For `no_cash_from_agent`, `cash_wrong_at_agent` and `wrong_amount` at an agent, the evidence **MUST** hold the records of both sides: approval, device ID, times, location when consented, the result reported by each device and the agent's float entry. | I | High | WIP |
| `SUP-074` | When `card.disputeRaised` arrives, the module **MUST** create one dispute for it, however often delivered, and **MUST** follow `card.disputeChanged` without setting a result itself. | C, I | High | WIP |
| `SUP-075` | A dispute that exceeds its longest time **MUST** be raised to the head of disputes, the customer told a new date and the way to the external body; it **MUST NOT** be closed by time. | F | High | WIP |

### 5.7 Service state, closing, records and measures

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `SUP-080` | The service state page **MUST** show known faults of `service_notice` and planned work announced by `configuration`, readable before sign-in, with the same text on app, USSD and portals. If a customer asks for help, searches or starts a conversation about a service with an open notice, then the module **MUST** show the notice first and offer to be told when it is over, once. | E | Medium | WIP |
| `SUP-082` | A notice **MUST** be published only with a text in every language, else `WLT-2330`; after `expected_until` without change it **MUST** alert staff. | U | Medium | WIP |
| `SUP-083` | After a conversation, complaint or dispute closes, the module **MUST** ask one question of satisfaction at most once, **MUST NOT** repeat or reward it, and **MUST NOT** let the answer change the case. A team lead **MUST** be able to give a quality mark with a reason to a closed or solved conversation, never to an own one. | E, U | Low | WIP |
| `SUP-084` | Staff **MUST** see the earlier cases of a customer beside the current one, use answer templates with placeholders, and **MUST NOT** copy customer values into notes; a note with a phone or account number **MUST** be refused with `WLT-2303`. | E, S | Medium | WIP |
| `SUP-085` | Every item handed to the queues `complaints` and `disputes` **MUST** carry kind, subject ID, priority, deadline and reason code, and **MUST** be shown green, amber from 50% and red from 80% of its time. | E | Low | WIP |
| `SUP-086` | Cases, evidence, files and steps **MUST** be kept for `retention.complaints` of the country pack and then deleted under `consent` (asked with `consent.CheckHold` before each deletion); while a case is open, records it refers to **MUST** be held from deletion. | I | High | WIP |
| `SUP-087` | As `ClosureParticipant` the module **MUST** list open complaints and disputes as obligations, and at closing **MUST** close conversations and stop notices while keeping answers reachable by letter. | I | Medium | WIP |
| `SUP-088` | The module **MUST** measure time to first answer, time to solve, share reopened, and complaints and disputes per 10,000 movements by type, without personal data. | I | Low | WIP |
| `SUP-089` | A customer without the app **MUST** be able to hear the state of a complaint and ask for a call back on USSD; an agent **MUST** be able to open a complaint for a customer only with the customer's confirmation on the customer's own phone, and sees only its number. | E, S | High | WIP |
| `SUP-090` | If a person opens more than `support.caseRate` complaints and disputes in 24 hours, then the module **MUST** still register them, group them in one queue item and tell `risk` through `support.disputeOpened`; it **MUST NOT** refuse a legal right. | U | Medium | WIP |

## 6. Operations

| Operation | Caller | Purpose | Approval |
|---|---|---|---|
| `support.SearchHelp`, `GetArticle`, `GetServiceState` | `public` | Articles and notices | `none` |
| `support.RateArticle`, `WatchNotice` | `customer` | Feedback; be told when over | `session` |
| `support.StartConversation`, `SendMessage`, `UploadFile`, `SolveConversation` | `customer`, `merchant`, `business`, `agent` | Conversation | `session` |
| `support.ListConversations`, `GetConversation` | `customer`, `merchant`, `business`, `agent`, `staff` | Own conversations; for staff those of the own team and of an open customer view | `session`, `permission` |
| `support.StartCall`, `RequestCallback`, `GetCallState` | `customer`, `agent`, `merchant`, `business` | Calls | `session` |
| `support.AnswerCallConfirmation` | `customer` | Confirm to the caller | `approve` |
| `support.OpenComplaint`, `ReopenComplaint`, `WithdrawComplaint`, `AnswerQuestion` | `customer`, `merchant`, `business`, `agent` | Own complaints | `session` |
| `support.ListOwnCases` | `customer`, `merchant`, `business`, `agent` | Own complaints and disputes with state and date of answer | `session` |
| `support.GetComplaint` | `customer`, `merchant`, `business`, `agent`, `staff` | One complaint with its answers | `session`, `permission` |
| `support.ListCases`, `GetMeasures` | `staff` | Complaints and disputes by state, level, team and deadline; measures of §5.7 | `permission` |
| `support.GetDispute` | `customer`, `merchant`, `business`, `agent`, `staff` | One dispute with the answers of both sides | `session`, `permission` |
| `support.OpenDispute` | `customer`, `merchant`, `business`, `agent`, `system` (`trust`) | Open an own dispute; `trust` with the pass of the person who reports | `session` |
| `support.AppealDispute`, `WithdrawDispute` | `customer`, `merchant`, `business`, `agent` | Own disputes and answers of the other side | `session` |
| `support.AnswerDispute` | `customer`, `merchant`, `business`, `agent` | Statement of the other side | `session` |
| `support.OpenComplaintFor` | `agent` | Complaint for a customer at the outlet | `session` |
| `support.RegisterComplaint` | `staff` | Branch and letter entry | `permission` |
| `support.ReplyConversation`, `HandOver`, `MarkQuality` | `staff` | Work conversations | `permission` |
| `support.VerifyCaller`, `CheckCallCode`, `AskCallConfirmation` | `staff` | Calls | `permission` |
| `support.BookProvisionalCredit`, `Compensate` | `staff` | Provisional credit of a dispute; compensation of a complaint; within the limit of the role of both | `four-eyes+reason` |
| `support.GetDisputeEvidence` | `staff` | The evidence of one dispute; each reading recorded | `permission+reason` |
| `support.ClaimComplaint`, `AskComplaintQuestion`, `NameConcernedStaff` | `staff` | Claim a complaint, ask the customer, name the staff it concerns | `permission+reason` |
| `support.ReleaseFile` | `staff` | A file that has passed the check for harmful content, one part each call | `permission+reason` |
| `support.ReleaseCallCheck` | `staff` | Lift the refusal after five wrong call codes, never the own one | `permission+reason` |
| `support.AnswerComplaint`, `Escalate`, `RecordRootCause` | `staff` | Work complaints | `permission+reason` |
| `support.DecideDispute` | `staff` | Set the result | `permission+reason`, `four-eyes+reason` above `support.fourEyesAmount` and for `not_me` |
| `support.RegisterClaim` | `staff` | Register the claim of another institution for its deceived customer, whose money arrived here | `permission` |
| `support.DecideClaim` | `staff` | Decide such a claim, within the share of the country pack | `four-eyes+reason` |
| `support.CloseReceiverClaim` | `staff` | End the claim on a receiver who had spent what a reversal took back: `repaid`, `ordered` or `given_up` | `four-eyes+reason` |
| `support.PublishNotice` | `staff` | Service state | `permission` |
| `support.EndNotice` | `staff` | End a notice | `permission+reason` |

## 7. Events

| Event | When | Content |
|---|---|---|
| `support.complaintReceived` | Registered | Complaint ID, party ID, number, category, date of answer |
| `support.complaintDelayed` | Intermediate notice due | Complaint ID, party ID, number, date of answer, reason code |
| `support.complaintAnswered` | Answer released | Complaint ID, party ID, number, outcome |
| `support.complaintEscalated` | Time passed or raised | Complaint ID, level, reason code, party ID |
| `support.disputeOpened` | Dispute created | Dispute ID, party ID, movement ID, kind, amount |
| `support.disputeDecided` | Result approved | Dispute ID, party ID, movement ID, result, amount, reason code |
| `support.conversationReplied` | Staff or assistant answered | Conversation ID, party ID |
| `support.callbackMissed` | A call back was not made | Party ID, request ID |
| `support.noticePublished`, `support.noticeOver` | State page changed | Notice ID, services |

## 8. Errors

| Code | Reason | When | Customer sees |
|---|---|---|---|
| `WLT-2301` | `TOO_MANY_CONVERSATIONS` | Limit of open conversations | The open conversations, to continue one |
| `WLT-2302` | `FILE_NOT_ACCEPTED` | Size, length, type or number | The allowed types and sizes |
| `WLT-2303` | `SECRET_IN_TEXT` | A PIN, code, card or account number in a note or template | — (staff) |
| `WLT-2304` | `FILE_UNSAFE` | The scan rejected a file | The file could not be accepted; send another |
| `WLT-2305` | `CALL_CODE_INVALID` | Wrong, used or expired | — (staff) |
| `WLT-2306` | `CONFIRMATION_EXPIRED` | Answered too late | The request has ended; ask the caller to send it again |
| `WLT-2307` | `OUTSIDE_HOURS` | Call back asked outside opening hours | The next opening times |
| `WLT-2310` | `COMPLAINT_ALREADY_OPEN` | Same movement and category | The number of the open complaint |
| `WLT-2311` | `ANSWER_INCOMPLETE` | Reason or root cause missing | — (staff) |
| `WLT-2312` | `REOPEN_TOO_LATE` | After the window | A new complaint can be made, linked to this one |
| `WLT-2313` | `HANDLER_EXCLUDED` | Assignment to the person complained about or the team | — (staff) |
| `WLT-2320` | `KIND_NOT_APPLICABLE` | Kind does not fit the movement | The kinds that fit |
| `WLT-2321` | `DISPUTE_ALREADY_OPEN` | An open dispute exists | The number and state of it |
| `WLT-2322` | `DISPUTE_TOO_LATE` | Older than the window | The last day that was possible, and how to complain |
| `WLT-2323` | `OUTCOME_STILL_UNKNOWN` | Movement still pending | The payment is still being checked; expected time |
| `WLT-2324` | `APPEAL_NOT_POSSIBLE` | Late or second appeal | The way to the external body |
| `WLT-2330` | `NOTICE_TEXT_MISSING` | A language is missing | — (staff) |

## 9. Settings

| Key | Default | Bounds | Set by | Change |
|---|---|---|---|---|
| `support.mode` | `own` | `own`, `external` | Institution | Four-eyes |
| `support.assistant` | off | on, off | Institution | Four-eyes |
| `support.assistantTimeout` | 10 s | 2–30 s | Institution | Live |
| `support.openingHours` | Monday to Friday 08:00–17:00 | per day and team | Institution | Live |
| `support.waitSample` | 50 | 10–500 | Installation | Live |
| `support.offlineArticles` | 10 | 5–30 | Institution | Live |
| `support.openConversations` | 3 | 1–10 | Institution | Live |
| `support.conversationIdle`, `support.conversationReopen` | 72 h, 72 h | 24 h–14 d | Institution | Live |
| `support.fileMaxSize`, `support.voiceMaxLength`, `support.filesPerCase` | 10 MB, 120 s, 10 | 1–25 MB, 15–300 s, 1–30 | Installation, Institution | Live |
| `support.scanTimeout`, `support.deskDelayAlert`, `support.claimIdle` | 5 min, 15 min, 30 min | 1 min–24 h | Institution | Live |
| `support.callCodeLifetime`, `support.confirmLifetime`, `support.outgoingCallLifetime` | 5 min, 2 min, 15 min | 1–30 min | Institution | Four-eyes |
| `support.complaintDeadline` | `complaints.deadlines` and `.deadlineUnit` of the pack | at most the pack, by category | Country, Institution | Four-eyes |
| `support.noticeBefore` | 2 d | 1–10 d, less than the deadline | Country, Institution | Four-eyes |
| `support.customerReplyTime` | 5 d | 2–14 d | Institution | Live |
| `support.reopenWindow`, `support.reopenTime` | 30 d, half the category deadline | 30–90 d; at most the deadline | Country, Institution | Four-eyes |
| `support.compensationMax` | none allowed (0) | 0 to any | Institution | Four-eyes |
| `support.disputeWindow` | §15 | 30–540 d, not below the country pack | Country, Institution | Four-eyes |
| `support.disputeTime`, `support.otherSideTime`, `support.executionTime` | §15; §15; 2 bd | at most the pack; 24 h–14 d; 1–10 bd | Country, Institution | Four-eyes |
| `support.provisionalCredit`, `support.provisionalTime` | §15; 2 bd | per kind with maximum amount; 1–10 bd | Country, Institution | Four-eyes |
| `support.fourEyesAmount` | 100 units of the currency | 0 to any | Institution | Four-eyes |
| `support.appealWindow` | 30 d | 14–90 d | Country, Institution | Four-eyes |
| `support.caseRate` | 5 | 2–50 | Institution | Live |

## 10. Permissions

| Permission | Allows | Operations |
|---|---|---|
| `wallet.support.view` | Read cases, conversations and measures | `support.ListCases`, `GetComplaint`, `GetDispute`, `ListConversations`, `GetConversation`, `GetMeasures` |
| `wallet.support.reply` | Claim, answer and hand over conversations; calls | `support.ReplyConversation`, `HandOver`, `VerifyCaller`, `CheckCallCode`, `AskCallConfirmation` |
| `wallet.support.complaints` | Register, work and answer complaints | `support.RegisterComplaint`, `AnswerComplaint`, `RecordRootCause` |
| `wallet.support.disputes` | Work disputes and prepare results | `support.DecideDispute`, `RegisterClaim`, `DecideClaim`, `CloseReceiverClaim` |
| `wallet.support.approve` | Approve results as second person | Signs `support.DecideDispute`, `DecideClaim`, `CloseReceiverClaim` |
| `wallet.support.lead` | Assign, escalate, quality marks | `support.Escalate`, `MarkQuality`, `ReleaseCallCheck` |
| `wallet.support.credit` | Sign a provisional credit | `support.BookProvisionalCredit` |
| `wallet.support.compensate` | Sign a compensation | `support.Compensate` |
| `wallet.support.evidence` | See evidence of a dispute | `support.GetDisputeEvidence` |
| `wallet.support.claim` | Claim complaints | `support.ClaimComplaint` |
| `wallet.support.question` | Ask the customer about a complaint | `support.AskComplaintQuestion` |
| `wallet.support.concerned` | Name the staff a complaint concerns | `support.NameConcernedStaff` |
| `wallet.support.files` | Give out checked files | `support.ReleaseFile` |
| `wallet.support.content` | Edit articles, templates, categories | Drafts of `help` |
| `wallet.support.notices` | Publish service notices | `support.PublishNotice`, `EndNotice` |

## 11. App pages

| Plugin / page | Purpose | Guard | Special states |
|---|---|---|---|
| `starter` / `help` | Search and read public articles | none | Offline: kept articles |
| `starter` / `service_state` | Faults and planned work | none | All services working |
| `inbox` / `help` | Search, articles, contact | signed in | Notice shown first |
| `inbox` / `conversation` | Chat with staff or assistant | signed in | Outside hours; file being checked |
| `inbox` / `call` | Call, call back, "is the institution calling" | signed in | Code expired; no open call |
| `inbox` / `cases` | Complaints and disputes list | signed in | Empty |
| `inbox` / `complaint` | New complaint and its state | signed in | Already open; answered; reopen ended |
| `inbox` / `dispute` | Questions, state, appeal, answer of the other side | signed in | Window passed; provisional credit shown |

**`inbox` / `help`.** From top: open notices (cards), `SearchField`, articles for the last page or error, "helped or not" under an article (`MarkdownView`), buttons for conversation, call and complaint.
**`inbox` / `conversation`.** Expected waiting time and hours; messages (`InfiniteList`), automatic answers labelled; a tick for attaching the context; text, `FileUploader`, voice recording; "speak with a person" always visible.
**`inbox` / `complaint`.** `WizardForm`: category, movement, description, files. Then number with date of answer, `StatusTimeline`, the written answer, accept or disagree, and the external body.
**`inbox` / `dispute`.** Kinds that fit the movement, the questions of §15, protective steps as buttons, then `StatusTimeline`, date, provisional credit with `MoneyText`, result and appeal.

**USSD.** State of a complaint by number, call back, last faults first ([reach.md](reach.md) §15).

## 12. Portal pages

Queues `complaints` and `disputes`, conversations, case view with customer history, templates, content editor with search misses, notices, measures: [operations portal](../ui/operations-portal.md).

## 13. Acceptance examples

| ID | Given | When | Then |
|---|---|---|---|
| `SUP-003/a` | An article titled "Transfer limits" | "tranfser limts" is searched | The article is found |
| `SUP-012/a` | The connection drops after a message was stored | The app sends it again with the same key | One message exists |
| `SUP-015/a` | The scanner is stopped | A customer uploads a photograph | State `checking`, not downloadable; staff alerted after 5 min |
| `SUP-026/a` | The assistant is on | Two answers are marked "not helped" | State `waiting_staff` with the history |
| `SUP-027/a` | A customer types 4 digits after "my PIN is" | The message is stored | The digits are removed; the assistant never asks for them |
| `SUP-031/a` | A call code used 1 minute ago | Staff enter it again | `WLT-2305`; the attempt is recorded |
| `SUP-033/a` | No outgoing call is registered | A customer on the phone with a stranger opens `call` | "The institution is not calling" and the fraud report |
| `SUP-042/a` | A deadline of 10 business days, received on Friday, one holiday in the second week | The date is computed | The 10th business day after Friday, the holiday not counted |
| `SUP-043/a` | An open complaint about a movement | The same category is sent twice more | Both refused with `WLT-2310` and the number |
| `SUP-044/a` | A 10-day complaint, unanswered on day 8 and 10 | The clock reaches them | Priority raised at day 8; `escalated` at day 10 |
| `SUP-047/a` | An answer released 31 days ago | The customer disagrees | `WLT-2312` and a linked new complaint offered |
| `SUP-049/a` | A complaint about a staff member of team A | A lead assigns it to team A | `WLT-2313`, recorded |
| `SUP-061/a` | Two devices open a dispute for one movement in the same second | Both are processed | One dispute; the other receives `WLT-2321` |
| `SUP-065/a` | Provisional credit of ETB 500.00 was booked; the dispute is refused | The decision is approved | Notice, then the adjustment is reversed; state `decided` with `refused` |
| `SUP-066/a` | A merchant does not answer within the time | The time passes | State `deciding` on the evidence |
| `SUP-068/a` | A reversal is approved and the network does not answer for 2 business days | The check runs | State stays `decided`, item raised, customer told, no second route |
| `SUP-071/a` | A biller payment failed after the money left the customer | The exception is opened | A system dispute with prepared reversal; the customer is told without asking |
| `SUP-072/a` | A customer paid ETB 300 for electricity; after 30 min there is no code | `payment.tokenMissing` arrives twice; the code comes 5 h later | One dispute, one message with number and date; then the code by SMS and in the inbox, and the dispute is closed with `delivered` |
| `SUP-071/b` | A transfer is `pending`, outcome unknown | The customer opens `failed_but_charged` | `WLT-2323` with the expected time |
| `SUP-074/a` | `card.disputeRaised` is delivered twice | Both are handled | One dispute |
| `SUP-091/a` | Period 10 business days, dispute `not_me` over XUS 120.00, no decision | The 10th business day ends | One `dispute_credit` of XUS 120.00 without an act of staff; the dispute stays open |
| `SUP-092/a` | Reported after one day, the customer bears at most XUS 50.00; loss XUS 300.00 | The dispute is decided for the customer | XUS 250.00 are paid; the working shows both values |
| `SUP-094/a` | Place `XT`, where `tricked.refund` is off; loss XTS 900.00 | The person reports it | A dispute `tricked` with a number exists; staff decide; the answer names the ombud |
| `SUP-096/a` | Two payments of XUS 60,000.00 and 40,000.00 in one deception; largest refund 85,000.00, excess 100.00 | The case is decided for the customer | XUS 84,900.00 are paid once; the working shows all values |
| `SUP-097/a` | A refund of XUS 200.00 was paid, the share of the other bank is 50% | The recall brings XUS 80.00 back | The rest of the loss is XUS 120.00, the claim against the other bank 60.00; the customer keeps 200.00 |
| `SUP-099/a` | The name check answered "close match" and the page showed no warning | Staff choose the reason `gross_negligence` | Refused; the case shows the missing warning |

## 14. Decisions taken here

| Decision | Reason | How to change it |
|---|---|---|
| The complaint clock never stops | A stopped clock hides delay; legal deadlines rarely allow it | New requirement with a country value |
| Provisional credit is an `adjustment` booked by two persons, not by the system | Automatic money on a claim invites abuse | `support.provisionalCredit`, `support.provisionalTime` |
| Conversation items share the queue `complaints` with kind `conversation` | The fixed queue list has no separate queue | Add a queue in `operations` |
| Files are scanned by the connector type `file_scan` | The institution chooses the scanner; the delivered one runs inside the cell | [Connector types](../contracts/connector-types.md) §24 |
| The assistant uses the connector type `assistant` and is off by default | No provider is assumed; wrong answers about money are harmful | `support.assistant` |
| Known faults are entities of this module; planned work stays in `configuration` | Faults need publishing within minutes without a release | — |
| The accepted files are JPEG, PNG, PDF and, for voice, Opus in Ogg, whose length is counted from its packets | The stricter reading: each type is told from its content | A new row with the reader of the type |
| A public operation learns nothing of who asks, so `SearchHelp` and `GetArticle` give out public articles only | Who calls is not the module's to change | A decision on an operation for signed-in readers |
| No operation gives out a file; its parts stay sealed in the database of the module | The table of operations names none | An operation as `contracts/types.md` §5.1 |
| Digits of secrets are removed from texts of customers and the desk; a text of staff with a long number, or that names a PIN or code and asks, is refused | The stricter reading of `SUP-016` | Change the words in the module |
| A conversation that takes no message answers `WLT-0002` on `conversation_id`; rejected files count towards `support.filesPerCase` | The stricter reading | — |
| Staff write only in conversations of the own team; an open customer view lets them read | The stricter reading | — |
| A conversation with the assistant waits for staff at the same time; the assistant answers until a member of staff writes or claims, a person is asked for, a file is sent or two answers did not help | An assistant that stops never leaves a customer unanswered | A state of its own in §3.1 |
| `SendMessage` carries `ask_person` and `not_helped`; a mark counts only for the automatic answer that stands last | `SUP-026` needs both and no operation took them | The interface of `SendMessage` |
| Only an assistant that runs at the institution is asked; an answer of low confidence, with a link, address, ID, long number, request for a secret or a source that was not given is discarded | The stricter reading: texts are not yet stripped for a supplier | Placeholders as `connector-types.md` §25 |
| The words for a PIN or code come from the text pack for each language; where they are not known every number of three digits of a customer is removed and no text of staff or assistant is taken | What cannot be read is not known | Name the words in the text pack |
| `CheckCallCode` acts instead of writes; wrong codes are counted for each member of staff over 24 hours | A refused code must be recorded, and no session of staff is told to a module | The interface of `CheckCallCode` |
| A checked code opens the call for `support.outgoingCallLifetime`; only the member of staff who checked or registered it asks for a confirmation in that time; a new `StartCall` ends the earlier code | The stricter reading: a confirmation needs a call | A new row with the end of a call |
| A call back needs both ends of its window within opening hours of the first team; registering a call to the person marks the request `done` | No operation ends a request | An operation for it |
| The number of a complaint is a movement reference without its hyphens; `WLT-2310` carries it as `number`. The same category without a movement counts as the same matter | `SUP-043` asks for the number, and the samples refuse a second case without a movement | — |
| A day ends at the closing minute that the calendar setting names; calendar days count every day; a year without entered holidays counts weekends only, which gives the earlier date; without a calendar, a deadline of the category or a body of the country pack the work is refused | The stricter reading of `SUP-042` and `SUP-046` | — |
| A text of staff is taken only where the words for a PIN or code are known for every language of the institution and none of them refuses it | The stricter reading of `SUP-084`; a complaint names no language of staff | A language in the request |
| Who a complaint is about comes from the program when it is registered; a refused try to handle it is handed to the program as an alert, because a refused change is rolled back | No operation names the person, `SUP-049` | An operation that records it |
| No operation asks the customer a question or claims a complaint: `waiting_customer` is entered by none, and a claim comes from the program through `assigned` | §3.2 names both, the table of operations neither | An operation for each |
| A withdrawn complaint without a root cause gets `withdrawn`; staff who answered a complaint do not answer it again after it is reopened (`WLT-2313`) | `SUP-050` asks for a root cause at closing; a second look needs another person | — |
| Intermediate notice, escalation, end of waiting and end of the window come from the sweep by the clock of the database | One clock for what time brings | — |
| A complaint is reopened once, only from `answered`; a second try or one after the window gets `WLT-2312`, and a new complaint about the same matter is linked to it | The stricter reading of `SUP-047` | — |
| `support.reopenTime` without a value is half the days of the category, rounded down, never below 1 | §9 | The setting |
| Compensation has no operation of support: the program calls `compensate`, which asks the owner of the money under the complaint as key; one amount for each complaint, none for a rejected or withdrawn one; the approver is another person than the one who asked | `SUP-048`; who starts it is not said | An operation |
| Closure lists open complaints (not answered) as `other` obligations, closes the own conversations and ends the watching of notices; complaints and answers stay | `SUP-087` | — |
| A case is deleted only when closed, without unknown money and when the program answers that no hold covers it | The stricter reading of `SUP-086`; no answer counts as a hold | — |
| Beyond `support.caseRate` in 24 hours every complaint is still taken and shares one queue item of the party and day | `SUP-090`; complaints and disputes count together; `risk` learns of disputes by `support.disputeOpened` | — |
| `movement` says which kinds fit a movement; `not_delivered` is refused to a customer with `WLT-2320` | §15: the system opens it; the document maps no movement types to kinds | A table of kinds by movement type |
| No dispute of any kind is opened while the outcome of the movement is unknown | The stricter reading of `SUP-071` and `WLT-2323` | — |
| Offers of §15 (emergency stop, freeze, block) are shown by the app; the module carries out the report, the hold, the watch, the asking and the freeze of a kept card (answer `card_kept` = `yes`) | `SUP-064` says offer or carry out; only those are steps of other parts | — |
| A text of staff is refused also where a number is spelled in words of the text pack, written in other digits or parted by brackets, commas or signs; a language without digit words takes no text of staff | `SUP-084`, `SUP-016`: the stricter reading; large amounts are written in words | `SecretWords.digits` |
| Editors read the searches without a result and the shares of "helped" through a function that asks for `wallet.support.content` | `SUP-004`, `SUP-006`; §6 has no operation for it | `help_report` |
| The check of `help` documents names every article and language without a text | `SUP-001`; `configuration` calls it | `check_articles` |
| The app asks once whether the question of satisfaction is to be shown and hands over the answer; both stand apart from the case | `SUP-083`; §6 has no operation for it | `ask_satisfaction`, `answer_satisfaction` |
| The seven abilities of ADR W-0022 write one record that nobody can change, with both signers and the sealed reason, before they act; each reading records again. Nobody uses one for the own case, that of a declared relative, or a complaint that concerns the person | ADR W-0022, `STF-015` | `support.ability_record` |
| A provisional credit or compensation is refused above the limit of the role of either signer, and where a limit is not known; the typed functions for them are gone | ADR W-0022: always with a second person | `role_limit` |
| Errors of the institution in `SUP-091` are `failed_but_charged` and the kinds that the country pack lists | ADR W-0022 | `institution_errors` |
| After five wrong call codes within 24 hours `support.CheckCallCode` refuses this member of staff, also with a right code, until a team lead has looked with `support.ReleaseCallCheck`; counting starts anew then | ADR W-0022; the database counts and refuses | `support.code_block` |
| `partyId` of `OpenDispute` counts for `trust` alone and is refused from everybody else; `trust` must give it | ADR W-0022 | — |
| The period of `liability.creditDays` counts business days from the opening, and creditMax and customerMax are kept as they stood then | A setting changed later moves no date | — |
| The other side of a dispute sees its own ID as the party, only its own words and no evidence; its own deadline comes with the question | `SUP-066`: never more customer data than it holds | — |
| A second person is asked above `support.fourEyesAmount` of the disputed amount, not only of the result | The stricter reading of `SUP-067`: one person refuses no large claim | Maintainer |
| Each side appeals once; an appeal is decided only while nothing is left unanswered by the owner. Where it grants less than was paid, the difference is taken back by a second movement by rule, after the customer was told; the first movement stays | ADR W-0022, `SUP-065`, `SUP-068` | `take_back_result` |
| A `wrong_receiver` reversal is decided only when the receiver accepted | §15 names consent or order; no operation records an order | An operation that records an order |
| The report in `trust` opens the case, also on the help line and at a branch, where staff make the report. All payments of a report of a deception are one case; one that does not fit gets a case of its own, and one whose outcome is unknown is asked again | `SUP-093`, `SUP-096`: one deception has one excess and one limit | — |
| The claim of a reversal (`MOV-043`) is a case of its own, in the queue `disputes`, and no dispute of a customer. Two of the staff end it: with the one completed payment of the receiver that settled it, or given up. The module never takes the money | W-0037, Q-11: nothing is taken later without approval of the receiver or an order from outside | — |
| One system dispute exists for each movement and kind, and none is added while another of the movement is open; a card dispute then follows the open one | `SUP-061` and repeated events | — |
| A dispute about cash at an agent stays in collecting until approval, both devices, both reports and the float entry are there; past its longest time staff get what exists, with an item `evidence_incomplete` | `SUP-073`, `SUP-075`: unknown is never complete, and no claim is stuck | Maintainer |
| A dispute past its longest time gets one new date, the same time from the old one or from now | `SUP-075` names no length | A setting |
| The expected time of `WLT-2323` comes from `movement`: the refusal has no field for it | The interface has none | A field of the error |
| Colours of queue items (green, amber, red) are shown by the portal from the deadline each item carries | `SUP-085`: the module hands the date | — |
| No file or voice upload; the app does not yet offer the article for an error code (`SUP-002`): `support.SearchHelp` with `error_code` answers it | Upload and the page context need functions of the platform | Build the element from the platform's widget and test it on a device |
| `tricked` can be reported for 540 days after the last payment of the deception, whatever the pack says; `tricked.reportDays` only decides whether the report is in time | `SUP-093` accepts every report; 540 days is the longest time of the other kinds | New requirement with a country value |
| A place without `tricked.decideDays` decides within 10 business days | §13 gives every kind a time; the shortest one of a rule that exists | `tricked.decideDays` |
| Which payments belong together is said by the reporter in `relatedMovementIds`; each must be a payment of the same person that was sent and is in no other deception | One case with one excess (`SUP-096`) | New requirement |
| Evidence words of a deception: `name_check`, `warnings`, `alerts`, `care` say that the thing was in order; `name_check_missing`, `name_check_wrong`, `warning_missing`, `alert_open`, `more_care` say that it was not. Where one of the first four is missing, the institution counts as failing | The burden lies with the institution (`SUP-094`), so unknown is never in its favour | New requirement |
| The excess may be waived in whole or in part, the largest refund never passed | `tricked.excessMax` is a largest value | `tricked.excessMax` |
| Shares of other institutions are rounded down for each payment, and are taken from what the institution bears after recalls | A claim above the share would be refused by the other side | New requirement |
| Money that a recall brings back above the loss that is left is set against the refund by the institution, never taken from the customer | `SUP-097/a`: the customer keeps the refund | New requirement |
| The claim of another institution must name the payment, and that institution must have sent it; otherwise it is not found. One claim for each payment, a new one only after a refusal | The register must not tell who is a customer here | New requirement |
| A language model gets only words that the released articles of the question use; every other word and everything with a digit leaves as a placeholder `[text-0]`, also where the model runs at the institution. The values are put back here, before the answer is judged; an answer that names an unknown place is discarded | `SCR-116`: nobody can list every name, so what is not known to be harmless stays | — |

## 15. Dispute kinds

Default windows count from the movement. "Longest" is the default of `support.disputeTime`; "other" of `support.otherSideTime`. Provisional credit is off unless stated.

| Kind | Questions | Evidence collected automatically | Protective steps | Provisional credit | Decides | Window, longest, other | Possible results |
|---|---|---|---|---|---|---|---|
| `not_me` | Phone or card lost; code or PIN shared; when noticed | Sign-ins, devices, approval method, address, risk decisions, payee age | Offer emergency stop, freeze card, block access; report through `trust` | On, up to `support.fourEyesAmount` | Disputes staff and second person | 120 d, 10 bd, none | `reversal`, `return`, `chargeback`, `adjustment`, `refused` |
| `tricked` | How the contact began; what was promised; which payments belong together; report to the police where the pack asks for it | Name check and its answer, warnings shown and the answers, risk decisions, payee age, reports about the same receiver | The recall of `trust`; offer the emergency stop | Off | Disputes staff; a refusal needs a second person | `tricked.reportDays`, `tricked.decideDays`, 30 min | `return`, `adjustment`, `refused` |
| `wrong_amount` | Amount expected; proof | Quote, approval summary, both device reports, receipt | None | Off | Disputes staff | 60 d, 10 bd, 48 h | `reversal`, `refund`, `adjustment`, `refused` |
| `twice` | Which payment is the second | Both movements, keys, approvals, times | None | Off | Disputes staff | 60 d, 5 bd, 5 d | `reversal`, `refund`, `chargeback`, `refused` |
| `not_received` | Who should receive; contact made | Network status, settlement lines | None | Off | Disputes staff | 60 d, 10 bd, 5 d | `return`, `reversal`, `adjustment`, `refused` |
| `not_delivered` | None: the system opens it | Purchase, answer of the biller, each enquiry | The module `payments` keeps asking every day | Off | Disputes staff; the biller | 60 d, 3 bd, 24 h | `delivered`, `reversal`, `refund`, `refused` |
| `failed_but_charged` | What the screen showed | Movement history, journals, enquiry, reconciliation | None | On for amounts below `support.fourEyesAmount` | System prepares, staff approve | 90 d, 3 bd, none | `reversal`, `adjustment`, `refused` |
| `wrong_receiver` | Intended number or account | Payee check result, masked name shown, approval | Ask the receiver's institution to hold | Off | Disputes staff | 60 d, 10 bd, 5 d | `return`, `reversal` with the receiver's consent or order, `refused` |
| `no_cash_from_agent` | Outlet, time, amount given | Both device records, float, location, agent history | Watch the outlet through `risk` | On up to a maximum of the institution | Disputes staff and second person | 30 d, 5 bd, 48 h | `reversal`, `adjustment`, `refused` |
| `cash_wrong_at_agent` | Cash handed over and received | As above | Watch the outlet | Off | Disputes staff | 30 d, 5 bd, 48 h | `reversal`, `adjustment`, `refused` |
| `goods_or_service` | What was bought; contact with seller; return | Merchant, order, receipt, messages | None | Off | Disputes staff; scheme for cards | 120 d, 30 d, 5 d | `refund`, `chargeback`, `refused` |
| `refund_missing` | Date promised; proof | Refund records of the merchant, settlement | None | Off | Disputes staff | 90 d, 10 bd, 5 d | `refund`, `chargeback`, `refused` |
| `atm_no_cash` | Machine, time, amount received | Card records, processor, machine journal when supplied | Freeze card if it was kept | Off | Disputes staff; processor | 90 d, 10 bd, 5 d | `chargeback`, `reversal`, `adjustment`, `refused` |
