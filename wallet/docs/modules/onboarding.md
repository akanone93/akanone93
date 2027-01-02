# Onboarding and Identity Checks (`ONB`)

One place takes a person or an organisation into the relationship, proves who they are, raises their level, keeps their data current and ends the relationship. Every journey is an application that is saved after each step and follows the rules of the country pack. No other module sets a party level.

| | |
|---|---|
| Module | `onboarding` · prefix `ONB` · risk High |
| Depends on | `parties`, `identity`, `consent`, `risk`, `wallets`, `connectors`, `messages`, `configuration` |
| Used by | `agents`, `merchants`, `business` (organisation data and events), every service (levels) |
| Package and schema | `wallet/backend/modules/onboarding`, schema `onboarding` in `vault` |
| Errors | `WLT-1450` to `WLT-1499` |

## 1. Scope

**In:** registration, linking of existing bank customers, level upgrades, identity checks, screening before activation, assisted registration, registration on USSD, applications for minors, organisation data, closing of the relationship, periodic review of customer data, measures of the journeys.
**Out:** sign-in, PIN, devices and recovery (`identity`), storage of person records (`parties`), consent records, privacy requests and retention periods (`consent`), screening logic (`risk`), limits of levels (`pricing-limits`), contracts of agents, merchants and companies (`agents`, `merchants`, `business`).

## 2. Data

All tables are in `vault`. Images and documents are in object storage, encrypted per object ([W-0039](../adr/w-0039-encrypted-file-store.md): the settings `files.*`, all or none; without them the program stores nothing).

### 2.1 `application`

| Field | Type | Notes |
|---|---|---|
| `id` | `app_` ID | |
| `kind` | `new_customer`, `link_customer`, `upgrade`, `minor`, `agent`, `merchant`, `business` | |
| `party_id` | `pty_` ID or empty | A `prospect` party is created at the first personal data |
| `phone` | phone number | `personal`; proven in the first step |
| `target_level` | `level1`, `level2`, `level3` | |
| `journey_code`, `journey_version` | text, integer | Fixed at the start |
| `state`, `reason` | §3 | Reason is a code, never free text |
| `channel` | `app`, `ussd`, `ops` | `ops` for staff at a branch |
| `assisted` | agent party, outlet, place, staff or agent person | `personal`; empty for own registration |
| `guardian_party_id` | `pty_` ID or empty | Kind `minor` |
| `created_at`, `updated_at`, `expires_at` | instant | |
| `version` | integer | `etag` |

### 2.2 `step`

| Field | Type | Notes |
|---|---|---|
| `application_id`, `code` | | Codes of §15.1 |
| `status` | `open`, `done`, `failed`, `waiting`, `skipped` | `waiting`: an external service has not answered |
| `data` | structured | `personal`; typed values, or a reference to a document or verification |
| `done_at`, `valid_until` | instant | A done step is reused until `valid_until` |

### 2.3 `document`

| Field | Type | Notes |
|---|---|---|
| `id`, `application_id`, `party_id` | | |
| `kind` | `identity_front`, `identity_back`, `selfie`, `liveness_record`, `address_proof`, `organisation_paper`, `signature`, `birth_record` | |
| `object_ref`, `hash` | reference, bytes | `secret`; encrypted object |
| `captured_by` | `applicant`, `agent`, `staff` | |
| `delete_after` | date | From the retention rule of `consent.retention` |

### 2.4 `verification`

| Field | Type | Notes |
|---|---|---|
| `id` | `ver_` ID | |
| `application_id`, `kind` | `register`, `document`, `face`, `screening`, `organisation` | |
| `provider`, `provider_ref` | text | |
| `result` | `passed`, `failed`, `unclear`, `not_available` | |
| `reason_codes` | list | Never shown in detail to the applicant |
| `differences` | list of field, typed value, register value | `personal`; staff only |
| `requested_at`, `finished_at` | instant | |

### 2.5 `phone_code` and `attempt`

| Field | Type | Notes |
|---|---|---|
| `application_id`, `code_hash` | | `secret` |
| `expires_at`, `tries`, `sent_count` | | |
| `attempt.key`, `attempt.date`, `attempt.count` | keyed hash of phone, device or identity number; business date; integer | Daily counters of checks and codes |

### 2.6 `closure`

| Field | Type | Notes |
|---|---|---|
| `id` | `cas_` ID | |
| `party_id`, `initiator` | | `customer` or `institution` |
| `reason_class` | code of §15.2 or empty | Optional for the customer, required for the institution |
| `state` | §3.3 | |
| `effective_at` | instant | End of the waiting or notice period |

### 2.7 `data_review`

| Field | Type | Notes |
|---|---|---|
| `party_id` | | One open row per party |
| `due_on`, `rating` | date, code from `risk` | |
| `state` | `scheduled`, `reminded`, `overdue`, `done` | |

## 3. States

### 3.1 Application

```mermaid
stateDiagram-v2
  [*] --> started
  started --> collecting
  collecting --> checking
  checking --> collecting
  checking --> review
  checking --> approved
  checking --> refused
  review --> collecting
  review --> approved
  review --> refused
  approved --> completed
  started --> abandoned
  collecting --> abandoned
  started --> expired
  collecting --> expired
  approved --> expired
  completed --> [*]
  refused --> [*]
  abandoned --> [*]
  expired --> [*]
```

| From | To | When |
|---|---|---|
| — | `started` | `onboarding.Start`, `LinkCustomer`, `StartUpgrade` or `StartAssisted` |
| `started` | `collecting` | The phone number is proven; for `upgrade` at once |
| `collecting` | `checking` | All steps before the checks are done |
| `checking` | `collecting` | A check failed and may be repeated, or a further step is needed |
| `checking` | `review` | A result is `unclear`, or screening is unclear |
| `checking` | `approved` | All checks passed |
| `checking` | `refused` | A final refusal |
| `review` | `collecting` | Staff ask for a new or further step |
| `review` | `approved`, `refused` | Decision of staff |
| `approved` | `completed` | Terms accepted, PIN set, level set and first wallet open |
| `started`, `collecting` | `abandoned` | The applicant cancels |
| `started`, `collecting`, `approved` | `expired` | `expires_at` is reached |

Final: `completed`, `refused`, `abandoned`, `expired`. In `checking` and `review` the application does not expire.

### 3.2 Verification

| From | To | When |
|---|---|---|
| — | `requested` | The call to the connector is recorded |
| `requested` | `passed`, `failed`, `unclear` | Answer or callback |
| `requested` | `not_available` | No answer within the connector time-out and one enquiry after `onboarding.enquiryInterval` for `onboarding.checkWait` |
| `not_available` | `passed`, `failed`, `unclear` | A later repeat of the same request succeeds |

### 3.3 Closure

```mermaid
stateDiagram-v2
  [*] --> waiting
  waiting --> cancelled
  waiting --> closing
  closing --> closed
  cancelled --> [*]
  closed --> [*]
```

| From | To | When |
|---|---|---|
| — | `waiting` | Requested by a customer with no open obligation, or by the institution with notice |
| `waiting` | `cancelled` | Undone by the customer (own request), withdrawn by staff, or a customer's request with a new obligation at the end |
| `waiting` | `closing` | `effective_at` is reached and no new obligation exists |
| `closing` | `closed` | Wallets, cards and sessions are closed |

Final: `cancelled`, `closed`.

## 4. How it works

```mermaid
sequenceDiagram
  participant A as App or USSD
  participant O as onboarding
  participant C as connectors
  participant R as risk
  A->>O: Start, SubmitStep (phone, data, document, face)
  O->>C: registry, identity_verification
  C-->>O: passed, failed, unclear, not_available
  O->>R: Screen
  R-->>O: clear or unclear
  O->>O: approve or queue identity_review
  A->>O: PIN set through identity
  O->>O: set level, open wallet, completed
```

The steps `pin` and `biometrics` are pages of the plugin `access` with the secret input of the platform; this module never receives a PIN or biometric value and learns the result from `identity.pinChanged` and `identity.deviceRegistered` (`PLT-024`). If a USSD session ends early, the finished steps stay and the next session of the same number resumes them (`ONB-004`).

A journey is an ordered list of steps per country, kind and target level. The country pack states which steps are mandatory, which may be left out under a simplified check, and which must precede others. The institution edits order and optional steps inside these rules.

The services that hold obligations of a customer (`wallets`, `movement`, `transfers`, `payments`, `cards`, `lending`, `savings`, `agents`, `merchants`, `business`, `marketplace`, `support`, `trust`, `reach`) implement the interface `ClosureParticipant`, which a shared crate declares like `StaffQueue`: `ListObligations(party)` and `Close(party, closure)`. This keeps the direction of dependency: the module calls only its own interface.

## 5. Requirements

### 5.1 Journeys and saving

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `ONB-001` | When a journey is configured, the module **MUST** accept only an order and selection of steps that satisfies the mandatory steps and precedence rules of the country pack; otherwise it refuses with `WLT-1450` and names the rule. | U, P | High | WIP |
| `ONB-002` | An application **MUST** use the journey version fixed at its start until it ends, unless the country pack marks a new mandatory step, which is then added before completion. | I | High | WIP |
| `ONB-003` | When a step is submitted, the module **MUST** store it durably before it answers and **MUST** return the next open step. | I, F | Medium | WIP |
| `ONB-004` | The module **MUST NOT** ask again for a step that is `done` and within its `valid_until`, also after a restart, a new device or an upgrade. | E | Medium | WIP |
| `ONB-005` | When the applicant proves the phone number on another device, the module **MUST** resume the open application of that number and **MUST** end the access of the earlier device to it. | S, E | High | WIP |
| `ONB-006` | If an application already exists for the phone number and kind and is not final, then `onboarding.Start` **MUST** resume it after the phone proof and **MUST NOT** create a second one, also when two requests arrive at the same time. | P, I | High | WIP |
| `ONB-007` | When `expires_at` passes (`onboarding.applicationLifetime` after the last completed step), the module **MUST** set `expired` and refuse further steps with `WLT-1451`. | I, E | Medium | WIP |
| `ONB-008` | The module **MUST** delete the data and images of an application that ends `expired` or `abandoned` after `onboarding.unfinishedRetention`, keeping only counters without personal data. | I, S | High | WIP |

### 5.2 Phone check and levels

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `ONB-010` | The first step **MUST** send a one-time code of `onboarding.codeLength` digits through `message.Send`, valid for `onboarding.codeLifetime`; on USSD the number confirmed by the operator replaces the code. | E | High | WIP |
| `ONB-011` | If a code is wrong, expired or tried more than `onboarding.codeTries` times, then the module **MUST** refuse with `WLT-1452` and invalidate the code after the last try; above `onboarding.codesPerDay` codes for one number or device it refuses with `WLT-1453` without sending. | S | High | WIP |
| `ONB-013` | The answer and duration of the phone step **MUST** be the same whether or not the number belongs to a customer (`ARC-062`). | S | High | WIP |
| `ONB-014` | The country pack **MUST** define each level that `levels.used` names, at least `level1`, with its documents, checks and services; limits of a level are limits of `pricing-limits` with a condition on the level. | U | High | WIP |
| `ONB-015` | Where the country pack allows a simplified check, the delivered journey to `level1` **MUST** need at most 7 screens on a small phone and be completable in 3 min by the reference test, excluding waiting for external answers. | E | Medium | SPEC |
| `ONB-016` | When a limit or service needs a higher level, `onboarding.GetRequirements` **MUST** return the reason, the target level and only the steps still missing. | C, E | Medium | WIP |
| `ONB-017` | When a level is reached, the module **MUST** set it with `party.SetLevel` and publish `onboarding.levelReached`; if the call fails, it **MUST** repeat until the level is set. | I, F | High | WIP |
| `ONB-018` | While an upgrade is open, the module **MUST** keep the present level and services unchanged, also when the upgrade is refused. | I | High | WIP |

### 5.3 Identity check

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `ONB-020` | The module **MUST** check identity only through the connectors `registry` and `identity_verification` and store each call as a verification with result `passed`, `failed`, `unclear` or `not_available`. | C, I | High | WIP |
| `ONB-021` | Where register data exists, the module **MUST** use it for the party record in preference to typed and read values and **MUST** record each difference for staff. | U, I | High | WIP |
| `ONB-022` | The module **MUST NOT** show the applicant which field differed or why a check of face or document failed beyond the general text and a way to repeat. | S | High | WIP |
| `ONB-023` | If a person, phone number or identity number exceeds `onboarding.maxAttempts` identity checks in one business day, then the module **MUST** refuse further checks with `WLT-1455` until the next day. | S, I | High | WIP |
| `ONB-024` | The `identity_verification` connector contract **MUST** require a certified supplier that detects pictures, videos, masks and injected camera streams; a connector without this declaration **MUST NOT** be enabled in `live`. | C, R | High | WIP |
| `ONB-025` | If the device assurance is below `AL2` in the channel `app`, then the module **MUST** refuse remote identity steps with `WLT-1456` and offer assisted registration. | S, E | High | WIP |
| `ONB-026` | The module **MUST** store face images and liveness records encrypted and delete them at `delete_after`, also when the relationship continues. | I, S | High | WIP |
| `ONB-027` | Staff access to an image **MUST** need `wallet.onboarding.view_documents`, go through `onboarding.OpenImage` one image at a time, and be recorded with the reason. | S | High | WIP |
| `ONB-028` | If a connector is not available, then the module **MUST** set the step `waiting`, let the applicant leave, and repeat the request every `onboarding.enquiryInterval` until it succeeds or `onboarding.checkWait` ends; it **MUST** inform the applicant when the journey can continue. | F, E | High | WIP |
| `ONB-029` | When a callback of a finished check is repeated or arrives after the verification is final, the module **MUST** ignore it and have no second effect. | C, P | High | WIP |
| `ONB-030` | If an image upload is interrupted, too large, unreadable or of another type, then the module **MUST** refuse it with `WLT-1457`, keep the step open and keep earlier completed steps. | E, F | Medium | WIP |

### 5.4 Duplicates, screening and review

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `ONB-031` | If the proven identity number or document belongs to an existing party that is not `erased`, then the module **MUST** end the application as `refused` with `WLT-1458`, showing only the hint to sign in or to recover access, and no data of that party. | S, E | High | WIP |
| `ONB-032` | The duplicate check **MUST** run only after the identity proof of the applicant has passed, and two applications for one identity number **MUST NOT** both reach `approved`. | S, P | High | WIP |
| `ONB-033` | The module **MUST** call `risk.Screen` for every applicant and every related person before `approved`; if the screening cannot run, it **MUST NOT** approve. | I, F | High | WIP |
| `ONB-034` | When a result is `unclear`, the module **MUST** move the application to `review`, send it to the queue `identity_review` with deadline `onboarding.reviewDeadline`, publish `onboarding.reviewNeeded` and tell the applicant the expected time; when the deadline passes it alerts staff, states the new time and **MUST NOT** approve automatically. | I, E | High | WIP |
| `ONB-035` | A decision in the queue **MUST** carry a reason code; where `risk.GetPartyRating` is high or the screening matched a list, a second person **MUST** approve it. | S, I | High | WIP |
| `ONB-037` | A refusal after screening or review **MUST** show a neutral text that states no reason, list or rule and names the right to visit a branch. | S, E | High | WIP |
| `ONB-038` | If two staff decide the same application at the same time, then exactly one decision **MUST** win and the other **MUST** receive `WLT-0006`. | P, I | High | WIP |

### 5.5 Activation

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `ONB-040` | When an application is `approved` and terms are accepted, PIN is set and, in the app, the device is registered, the module **MUST** set the party to `active`, set the level, open the first wallet with `wallet.Open` and set `completed`. | I, E | High | WIP |
| `ONB-041` | If the process stops at any point of activation, then the module **MUST** continue from the last recorded step and open exactly one wallet. | F | High | WIP |
| `ONB-042` | The module **MUST** record the version of terms and each consent with `consent.Give` and **MUST NOT** pre-tick or bundle optional consents. | S, E | High | WIP |

### 5.6 Linking, assisted and USSD registration

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `ONB-050` | Linking an existing bank customer **MUST** need a match of bank data through `core_banking.FindCustomer` and one strong factor: card with PIN at a machine, code to the number known to the bank, branch, or existing app sign-in in external mode. | E, S | High | WIP |
| `ONB-051` | If the number matches several bank customers, matches none, or the number at the bank differs, then the module **MUST** stop with `WLT-1459`, offer branch or staff processing and reveal nothing about the customers found. | S, E | High | WIP |
| `ONB-052` | When the link succeeds, the module **MUST** record the bank customer reference, publish `onboarding.completed` and grant the level that the data of the bank supports by the country pack. | I | High | WIP |
| `ONB-053` | An assisted application **MUST** record the agent or staff person, outlet and place, and count towards `onboarding.assistedPerDay`; above it the module **MUST** refuse with `WLT-1460`. | I, S | High | WIP |
| `ONB-054` | In an assisted application the applicant **MUST** prove the number and set the PIN on the applicant's own phone, by app or USSD, within `onboarding.handoverLifetime`; the module **MUST** refuse these steps from the device or outlet of the agent. | S, E | High | WIP |
| `ONB-055` | After the agent sends the data, the module **MUST NOT** return any of it to the agent; the agent sees only the state and the step still open. | S | High | WIP |
| `ONB-056` | When the applicant of an assisted application first completes a movement, the module **MUST** publish `onboarding.firstUsed` once with the outlet; `agents` pays commission only on this event. | I, P | High | WIP |
| `ONB-057` | On USSD the module **MUST** take the number from the operator, ask identity number and date of birth, look both up in the register, show the masked name for confirmation only when both match, send the terms by SMS and inbox, and after the PIN grant `level1`. | E, S | High | SPEC |

### 5.7 Minors and organisations

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `ONB-060` | Where the country pack allows minors, an application of kind `minor` **MUST** be made by a proven guardian, or by the minor together with one, and **MUST** create the relation `guardian_of` with `party.AddRelation`. | S, E | High | WIP |
| `ONB-061` | If the applicant's age is below the minimum of the country pack or without a guardian where required, then the module **MUST** refuse with `WLT-1461`. | U, S | High | WIP |
| `ONB-062` | The access of a minor **MUST** follow the rights of the age group, and on reaching adulthood the module **MUST** ask for the missing adult steps before adult services are given. | U, I | High | WIP |
| `ONB-063` | For the kinds `agent`, `merchant` and `business`, the module **MUST** look up the organisation with `registry.LookUpBusiness`, collect documents, identify every owner and representative as a person through the same checks, and publish `onboarding.completed` with the kind; the contract is decided by `agents`, `merchants` or `business`. | C, E | High | WIP |

### 5.8 Closing and periodic review

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `ONB-070` | A customer **MUST** be able to ask for closing in the app, with reasons optional, after approval. | E | High | WIP |
| `ONB-071` | If any `ClosureParticipant` reports an obligation (balance, loan, card, group, pending payment, other), then the module **MUST** refuse with `WLT-1462` and return every obligation with a direct action. | I, E | High | WIP |
| `ONB-072` | When a customer's request is accepted, the module **MUST** set `waiting` for `onboarding.closureWait`, restrict the wallets with `wallet.SetRestriction` and publish `onboarding.closureRequested`. | I | High | WIP |
| `ONB-073` | While `waiting`, the customer **MUST** be able to cancel; the module then lifts the restrictions and keeps everything as before. | E | Medium | WIP |
| `ONB-074` | When the period ends, the module **MUST** repeat the obligation check, close wallets and cards, end sessions with `identity.BlockAccess`, set the party to `closed`, publish `onboarding.closed` and start deletion under `consent` rules. | I, F | High | WIP |
| `ONB-075` | If a new obligation exists at the end of the period, then the module **MUST NOT** close: a customer's request becomes `cancelled` with the restrictions lifted, and an institution's closing stays `waiting` with staff alerted; both are told. | I | High | WIP |
| `ONB-076` | A closing by the institution **MUST** need a reason class, a second person and a notice of at least `onboarding.closureNotice`, inform the customer, and keep access to the history for `onboarding.formerAccess`. | S, E | High | WIP |
| `ONB-077` | The module **MUST** set the due date of the data review from `onboarding.reviewInterval` for the rating, and reset it when `risk.partyRatingChanged` arrives. | U, I | High | WIP |
| `ONB-078` | The module **MUST** remind the customer `onboarding.reviewReminder` before the due date and in the app until the review is done. | E | Medium | WIP |
| `ONB-079` | If the review is not done `onboarding.reviewGrace` after the due date, then the module **MUST** lower the level with `party.SetLevel` to `onboarding.reviewFallbackLevel`, keep access to the money, and restore the level when the review is approved. | I, E | High | WIP |
| `ONB-080` | The module **MUST** publish measures of share of finished applications, time per step and reasons for stopping as counts and durations without personal data. | S, I | Low | WIP |
| `ONB-081` | If a `ClosureParticipant` does not answer, or has not finished its duties `flow.staffAfter` after the closing began, then the closing **MUST** stay open, name the module and alert staff. It **MUST NOT** count silence as "nothing is open". | F, I | High | WIP |

## 6. Operations

| Operation | Caller | Purpose | Approval |
|---|---|---|---|
| `onboarding.GetRequirements` | `public`, `customer` | Steps, documents and reason for a level or kind; for a customer only what is still missing | `none`, `session` |
| `onboarding.Start` | `customer` | Start or resume a new application | `none` |
| `onboarding.SubmitStep` | `customer`, `agent`, `staff` | Data of one step | `none` for `customer`, `session` for `agent`, `permission` |
| `onboarding.GetApplication`, `Resume` | `customer`, `agent`, `staff` | State and next step | `session`, `permission` |
| `onboarding.GetStanding` | `system` (`agents`, `merchants`, `business`) | Whose an application is, its kind and its state; of an organisation also who acts for it and its proven owners. Each module learns only of its own kind (W-0037) | `none` |
| `onboarding.CancelApplication` | `customer` | Set `abandoned` | `session` |
| `onboarding.LinkCustomer` | `customer`, `staff` | Link an existing bank customer | `none`, `four-eyes+reason` |
| `onboarding.StartUpgrade` | `customer` | Raise the level | `session` |
| `onboarding.StartAssisted` | `agent`, `staff` | Capture for another person | `session`, `permission` |
| `onboarding.DecideApplication` | `staff` | Decide a case of `identity_review` | `permission+reason`, `four-eyes+reason` where the country pack asks for two people |
| `onboarding.OpenImage` | `staff` | One image of an application, with watermark, for one viewing | `permission+reason` |
| `onboarding.ApproveDataReview` | `staff` | Approve the review of the data of a customer, with a reason code; a record that does not change (W-0022, P2 16) | `four-eyes+reason` |
| `onboarding.ListApplications`, `ListClosures` | `staff` | By state, kind, channel and deadline, masked | `permission` |
| `onboarding.RequestClosure` | `customer`, `staff` | Ask to close | `approve`, `four-eyes+reason` |
| `onboarding.GetClosure`, `CancelClosure` | `customer`, `staff` | State and undo | `session`, `permission+reason` |
| `onboarding.PutJourney` | `staff` | Edit a journey | `four-eyes` |
| `onboarding.ListJourneys`, `GetMeasures` | `staff` | Journeys with their versions; funnel, time and reasons by journey and channel, without persons | `permission` |

Before sign-in, a token bound to the application and device, issued after the phone proof, authorises the application operations.

## 7. Events

| Event | When | Content |
|---|---|---|
| `onboarding.started` | An application was created | Application ID, kind, target level, channel |
| `onboarding.stepCompleted` | A step is done | Application ID, step code, duration |
| `onboarding.reviewNeeded` | Sent to staff | Application ID, reason code, party ID |
| `onboarding.completed` | Activation finished | Application ID, party ID, kind, level |
| `onboarding.refused` | Final refusal | Application ID, reason code, party ID |
| `onboarding.expired` | Ended without completion | Application ID, last step code, party ID |
| `onboarding.levelReached` | A level was set | Party ID, old and new level |
| `onboarding.firstUsed` | First completed movement of an assisted customer | Party ID, outlet ID, application ID |
| `onboarding.closureRequested`, `onboarding.closed` | Closing asked for or done | Party ID, closure ID, initiator, reason class |
| `onboarding.closureCancelled` | Closing undone | Party ID, closure ID |

## 8. Errors

| Code | Reason | When | Customer sees |
|---|---|---|---|
| `WLT-1450` | `JOURNEY_INVALID` | A journey breaks a country rule | — (staff) |
| `WLT-1451` | `APPLICATION_ENDED` | A step for a final application | The application has ended. Start again |
| `WLT-1452` | `CODE_INVALID` | Wrong or expired code | The code is not correct or has expired. Ask for a new one |
| `WLT-1453` | `CODE_LIMIT` | Too many codes | No more codes today. Try again at the time shown |
| `WLT-1454` | `STEP_ORDER` | A step before its predecessor | Please finish the earlier step first |
| `WLT-1455` | `CHECK_LIMIT` | Too many identity checks today | Try again tomorrow or visit a branch |
| `WLT-1456` | `REMOTE_CHECK_NOT_POSSIBLE` | Device below `AL2`, or a face without the consent `biometric_check` | This phone cannot be used for the check. An agent or branch can help |
| `WLT-1457` | `IMAGE_NOT_USABLE` | Upload failed or image unreadable | The picture could not be used. Take it again |
| `WLT-1458` | `SIGN_IN_INSTEAD` | A relationship already exists | A registration cannot be completed. Sign in or recover access |
| `WLT-1459` | `LINK_NOT_POSSIBLE` | Bank data ambiguous or wrong | The account could not be linked automatically. Visit a branch |
| `WLT-1460` | `ASSISTED_LIMIT` | Daily limit of the agent | — (staff) |
| `WLT-1461` | `AGE_NOT_ALLOWED` | Too young or guardian missing | Registration needs a parent or guardian, or is not yet possible |
| `WLT-1462` | `CLOSURE_BLOCKED` | Obligations are open | The list of what to settle, each with its action |
| `WLT-1463` | `APPLICATION_REFUSED` | Final refusal after checks | The application cannot be accepted. A branch can help |
| `WLT-1464` | `CHECK_NOT_AVAILABLE` | A service is down; the step waits | The check is waiting. A message follows when it can continue |
| `WLT-1465` | `DECISION_NOT_ALLOWED` | The application is not in `review`, or preparer and approver are the same | — (staff) |

## 9. Settings

| Key | Default | Bounds | Set by | Change |
|---|---|---|---|---|
| `onboarding.journeys` | delivered per country | within country pack | Country, Institution | Dated |
| `onboarding.applicationLifetime` | 30 d | 1–90 d | Institution | Four-eyes |
| `onboarding.unfinishedRetention` | 90 d | 0 d–1 y | Country, Institution | Four-eyes |
| `onboarding.maxAttempts` | 3 | 1–10 per day | Country, Institution | Four-eyes |
| `onboarding.codeLength` | 6 | 6–8 | Institution | Four-eyes |
| `onboarding.codeLifetime` | 5 min | 1–15 min | Institution | Live |
| `onboarding.codeTries` | 5 | 3–10 | Institution | Four-eyes |
| `onboarding.codesPerDay` | 5 | 3–20 | Institution | Live |
| `onboarding.enquiryInterval` | 5 min | 1–60 min | Installation | Live |
| `onboarding.checkWait` | 24 h | 1 h–7 d | Institution | Live |
| `onboarding.reviewDeadline` | 2 bd | 1 h–10 bd | Country, Institution | Four-eyes |
| `onboarding.assistedPerDay` | 30 | 1–200 | Institution | Four-eyes |
| `onboarding.handoverLifetime` | 7 d | 1 h–30 d | Institution | Four-eyes |
| `onboarding.closureWait` | 14 d | 0–60 d | Country, Institution | Four-eyes |
| `onboarding.closureNotice` | country value | country minimum – 180 d | Country | Four-eyes |
| `onboarding.formerAccess` | 1 y | country minimum – 10 y | Country, Institution | Four-eyes |
| `onboarding.reviewInterval` | high 1 y, medium 3 y, low 5 y | 6 months–10 y | Country, Institution | Four-eyes |
| `onboarding.reviewReminder` | 30 d | 7–90 d | Institution | Live |
| `onboarding.reviewGrace` | 30 d | 0–180 d | Country, Institution | Four-eyes |
| `onboarding.reviewFallbackLevel` | `level1` | `level0`–`level2` | Country, Institution | Four-eyes |

## 10. Permissions

| Permission | Allows | Operations |
|---|---|---|
| `wallet.onboarding.view` | Read applications and verifications without images | `onboarding.ListApplications`, `GetApplication`, `ListClosures`, `GetClosure`, `ListJourneys`, `GetMeasures` |
| `wallet.onboarding.view_documents` | See images, with a recorded reason | `onboarding.OpenImage` |
| `wallet.onboarding.assist` | Capture applications in a branch | `onboarding.StartAssisted`, `SubmitStep`, `Resume`, `LinkCustomer` |
| `wallet.onboarding.decide` | Decide review cases | `onboarding.DecideApplication` |
| `wallet.onboarding.approve_review` | Approve the review of the data of a customer | `onboarding.ApproveDataReview` |
| `wallet.onboarding.approve` | Sign a decision as the second person | Signs `onboarding.DecideApplication`, `ApproveDataReview` |
| `wallet.onboarding.close` | Prepare or sign the closing of a customer; stop a closing | `onboarding.RequestClosure`, `CancelClosure` |
| `wallet.onboarding.journeys` | Edit journeys | `onboarding.PutJourney` |

## 11. App pages

| Plugin / page | Purpose | Guard | Special states |
|---|---|---|---|
| `onboarding` / `welcome` | Language and choice of new, existing customer or resume | none | Resume offered |
| `onboarding` / `phone` | Number and code | none | Resend wait, limit reached |
| `onboarding` / `steps` | Wizard of the journey | application token | Waiting for a service, refused |
| `onboarding` / `capture` | Document and face capture | application token, `AL2`, secure | Unsupported phone |
| `onboarding` / `status` | State, expected time, next step | application token or signed in | In review, completed |
| `onboarding` / `upgrade` | Why more is needed and the missing steps | signed in | Open upgrade |
| `security` / `close` | Obligations, reasons, waiting period, cancel | signed in, `approve` | Waiting with date |
| `security` / `data_review` | Confirm or correct data | signed in | Overdue |
| `agent_tools` / `register` | Capture for a customer | agent, outlet signed in | Daily limit, handover pending |

**`steps`.** Top to bottom: progress line, step title, short reason why the data is asked, the fields (`WizardForm`, `DualCalendarDatePicker`, `TermsViewer`, `ConsentCheckbox`), primary button, "save and leave". A waiting step shows a `StatusTimeline` and the promise of a message. PIN and biometrics open pages of the plugin `access`.
**`capture`.** Instructions with a picture, `KycCameraCapture` for front, back and face, preview, retake. Marked `secure`. Failure shows the general text and a retry counter.
**`status`.** `StatusTimeline` of the application, expected time, branch finder link (`MapView`), and for refusal the neutral text only.
**`register`.** Customer phone (`PhoneInput`), data fields, `KycCameraCapture`, `SignaturePad`, send. After sending the page shows only state and the handover instruction for the customer.
**USSD.** Phone confirmed by the operator, identity number and date of birth, confirmation of the masked name, terms by SMS, PIN, result; handover of an assisted application; status of an application.

## 12. Portal pages

Review queue `identity_review`, application detail with images, assisted registrations, closures, journeys, funnel measures: [operations portal](../ui/operations-portal.md). Application of a company with its papers from a computer: [business portal](../ui/business-portal.md).

## 13. Acceptance examples

| ID | Given | When | Then |
|---|---|---|---|
| `ONB-004/a` | Phone and terms done, then the app is removed | The applicant proves the number on another phone | The journey opens at personal data; no finished step is asked |
| `ONB-006/a` | No application for a number | Two `onboarding.Start` calls arrive at once | One `app_` exists |
| `ONB-011/a` | A code with 5 tries | 5 wrong codes, then the right one | `WLT-1452` for all six; a new code is needed |
| `ONB-015/a` | A country with simplified check | The reference test runs to `level1` | At most 7 screens and 180 s |
| `ONB-023/a` | 3 failed checks today | A fourth is started | `WLT-1455`; no connector call |
| `ONB-025/a` | A phone with `AL1` | The capture step opens | `WLT-1456` and the assisted option |
| `ONB-028/a` | The register is down for 3 h | A data step is submitted | Step `waiting`; when the register answers, a message invites the applicant to continue |
| `ONB-031/a` | A party exists with the same identity number | A new application passes the face check | `refused`, `WLT-1458`, no name or number of the existing party shown |
| `ONB-038/a` | One case in `review` | Two staff decide at once | One decision stored; the other gets `WLT-0006` |
| `ONB-041/a` | Activation stops after `wallet.Open` | The process restarts | One wallet; state `completed` |
| `ONB-051/a` | Two bank customers share a number | Linking is asked | `WLT-1459`; no customer detail shown |
| `ONB-054/a` | An assisted application sent | The agent's device submits the PIN step | Refused with `WLT-0005` |
| `ONB-057/a` | A USSD caller with right identity number but wrong date of birth | The look-up runs | No name shown; one attempt counted |
| `ONB-071/a` | A closing request with a balance of 12.50 and one active card | It is sent | `WLT-1462` listing both, with actions to send money and cancel the card |
| `ONB-073/a` | Closing `waiting`, day 9 of 14 | The customer cancels | Restrictions lifted, no data deleted |
| `ONB-079/a` | A `level3` customer 31 days past the review date, grace 30 d | The daily run | Level `level1`; money remains usable; level restored after approval |

## 14. Decisions taken here

| Decision | Reason | How to change it |
|---|---|---|
| A module that does not answer is named to staff once for each closing, `flow.staffAfter` after the closing began; the closing asks it again in every run | `ONB-081`; a message in each run would bury the others | — |
| The acceptance of the terms stands with `consent` before the first look-up in a register; where it cannot be recorded, nobody is asked | `CNS-001`, `ONB-042`: whoever asks somebody else about a person rests on the contract with that person ([W-0037](../adr/w-0037-answers-to-the-sheet.md), A-16) | `allowed_to_ask` in `activate.rs` |
| A picture of a face is neither kept nor checked without the consent `biometric_check` in the version of the text that was shown; without it the answer is `WLT-1456`, and an outlet or a branch helps | `IDN-024`, `CNS-005`: a consent is free only beside another way | The purposes that a registration offers: `OFFERED` in `parts/service/src/journeys.rs` |
| A duplicate ends as `refused` only after the identity proof | Earlier disclosure would let anyone test who is a customer (`ARC-062`) | — |
| USSD shows a masked name only after identity number and date of birth both match | A number alone would reveal names to a guesser | Country pack may require a further datum |
| Obligations are reported through `ClosureParticipant`, declared in a shared crate | The module may not call services that depend on it | Change the module map |
| Waiting wallets are restricted in both directions | No new money or obligation appears during the period; late returns go to unclaimed money | `onboarding.closureWait` of 0 closes at once |
| A missed data review lowers the level instead of blocking | The customer keeps access to the money | `onboarding.reviewFallbackLevel` |
| Applications do not expire during checks and review | The delay is the institution's | — |
| `onboarding.maxAttempts` counts the checks of the day that did not pass; a passed check is given back | A journey asks several checks, and a normal registration must not use up the day | Count every check |
| `onboarding.register` counts as a remote identity step: below `AL2` it is refused like a picture | Stricter reading of `ONB-025` | — |
| A code asked for again is answered alike for every application and tells no state | The number alone proves nobody (`ARC-062`) | — |
| Without a sign-in a phone opens only a `new_customer` application | An upgrade belongs to a signed-in customer | — |
| An identity number that another party holds sends an upgrade to review, and nothing is written to the customer's record while there is doubt | A number alone proves nobody | — |
| The database ends a review only with a decision of a person and keeps the two-person mark | `ONB-034`, `ONB-035` | — |
| A closing asked for by staff is the institution's; a customer asks only for himself, in the app, and no other person acts for him | The stricter reading of `ONB-070` and `ONB-076` | State it in §6 |
| No answer about obligations counts as an obligation, also at the end of the wait: a customer's request is then cancelled | An absent answer is never a yes | Wait for the answer instead |
| The wallets of an institution's closing are restricted only for the final check and the end; during the notice the customer can settle | Otherwise the balance could never leave | Restrict during the notice |
| The end asks `wallets`, `cards`, every other participant, `identity`, the party and `consent` in this order, and stops at the first that does not answer | Money first; an unknown step is never skipped | — |
| A second request while a closing is open is refused (`WLT-0005`) | One open closing for a party | Answer with the open one |
| The review is due after the shortest interval until `risk` states the rating; a rating changes the date from the last review, and an overdue review stays overdue | An unknown rating is the shortest review | — |
| While a review is overdue an upgrade is refused (`WLT-0005`) and an approved one waits | Otherwise the level comes back without the review | Approve the review |
| `onboarding.GetRequirements` tells the app why more is asked: `adult_steps` for a customer who came of age as a minor, else `data_review` while a review is reminded or overdue | `ONB-062`, `ONB-078` name no field for it | A field of its own |
| Approval gives back the level only if it is still the one that the review set | Another part may have lowered it for another reason | — |
| The proof of a strong factor is checked by its owner for the very bank customer that was found; a customer gives card with PIN, bank code or app sign-in, a branch is two persons of the staff | One factor, bound to one customer | — |
| A link of a party that is a customer already needs no new PIN, terms or wallet and never lowers the level | They exist | — |
| Linking below `AL2` is refused with `WLT-1456` | Stricter reading of `ONB-025` | — |
| An assisted applicant proves the number first; agent and staff then give data steps only, never phone, terms, consents or PIN | `ONB-054`; an act of the applicant is not given by another | Name further steps in §4 |
| A device that captured for an agent or outlet does no part of the applicant of its captures; an open application of a number is not taken over by a capture | `ONB-054`, `ONB-055` | — |
| Only new customers are captured; USSD registration stays refused because the number that the operator confirms does not come with a call | The module may not take a typed number for a confirmed one | The request layer hands the number |
| Every application of a minor goes to the review: staff prove the guardianship with a document before anything is activated (W-0022, P2 no. 17) | The word of the applicant proves no guardian | Review only unclear ones |
| A minor is registered only by a signed-in guardian; `parties` answers whether he may register one, and before activation whether he is this minor's guardian; terms and consents are his | Nobody is made a guardian by his own word | Let the minor start and a guardian join, which needs an operation |
| The age is checked against the typed date and again against the register; an own application needs the age from which no guardian is needed | A typed date proves nothing | — |
| An organisation is registered by a signed-in representative who has passed the checks of a person; every owner and representative of the register needs a completed own application; staff always decide | `ONB-063`; nothing reads the papers but a person | — |
| An organisation counts as known only while its register says `active` and gives the number of every owner and director; one person without a number makes the whole answer unusable | `ONB-063`: every one of them needs an application of the own | — |
| An organisation gets no level, PIN or wallet here | `agents`, `merchants` or `business` decide the contract | — |
| On coming of age a minor is told once; upgrades are refused before; the rights of the age group belong to other modules | `ONB-062` is built only in part | State the adult steps |
| No image of an application that is over (`completed`, `refused`, `abandoned`, `expired`) is opened (`WLT-1451`) | The stricter reading of `ONB-027`; the document names no state in which staff may look | Name the states and reasons in §6 |
| The application token stands in the first answer alone; a repeat of the same key gives the answer without it | No secret is stored | — |
| The module runs in the part `service` with a database of its own. What nobody answers there yet stands in `registers/parts/ports.tsv` | [architecture](../architecture.md) §4; it had no program at all | — |
| The steps of a level come from the codes of the country pack (`levels.<n>.documents`, `levels.<n>.checks`). `phone`, `language`, `terms`, `personal_data` and `pin` are always mandatory for a new customer. A level with a code that no step proves (`residence_proof`, `two_staff`) has no rule, so no journey to it is accepted | A code that is passed over would be a check that nobody makes | A step that proves the code |
| Until somebody can prove a guardian, no minor is registered. The age is `party.majorityAge` | The proof has no other side yet | `Relations` of the ports |
| `onboarding.closureNotice` is 180 d until a value is chosen | The country value is not in the pack; the longest notice breaks none | A key of the pack |
| Two persons decide on every open hit of a screening, and on every rating that is not settled | `risk` does not say whether a list was matched | `risk.Screen` names it |
| The terms are offered only if their version in force exists in every language of the institution, and only such a language can be chosen. It is recorded with the acceptance | A person accepts what they can read | — |
| If the terms change between the step and the activation, `consent` refuses the old version and the application waits | Only the version in force can be accepted (`CNS-003`) | Ask the step `terms` again |
| No consents are asked in the journey: the step `consents` names purposes and no version of their texts | The text can change before the activation, and the record would name words that nobody saw (`CNS-003`). The app asks after the registration, where the version is sent | A version for each purpose in the step |
| Only a `prospect` becomes active through registration; another state is left alone | A restriction is lifted by who set it | — |
| A picture or recording has at most 8 MiB | No document names a limit | Name it in §9 |
| `OpenImage` keeps no answer: the same key and content shows and records the image again, other content is `WLT-0007` | A stored image would outlive its day of deletion | — |
| A bank customer is linked once: the same party gets that application, another party `WLT-1459` | `ONB-052`; nobody else learns of the link | — |
| An agent who names an outlet where he does not work is answered `WLT-0004` | The outlet is somebody else's | — |
| Document, face and signature capture only say that they wait; the journey page sends the telephone code step only | The capture functions of the platform are missing | Build one page part for each step code |

## 15. Reference

### 15.1 Step codes

`phone`, `language`, `terms`, `consents`, `personal_data`, `document`, `register`, `face`, `address`, `occupation_funds`, `tax_residence`, `screening`, `pin`, `biometrics`, `first_wallet`, `done`, and for organisations `organisation_data`, `organisation_documents`, `owners`, `representatives`.

### 15.2 Reason classes of closing

`customer_choice`, `moved`, `cost`, `service`, `security_concern` for customers; `legal_requirement`, `risk_decision`, `inactivity`, `breach_of_terms` for the institution.
