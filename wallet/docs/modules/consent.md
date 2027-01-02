# Consent and Privacy (`CNS`)

One record of what a customer accepted or agreed to, when, how and for how long; one place for privacy requests, retention, legal holds, the register of processing and data incidents. Every module asks this module before a use that needs consent. No answer means no.

| | |
|---|---|
| Module | `consent` · prefix `CNS` · risk High |
| Depends on | `parties`, `configuration` |
| Used by | `onboarding`, `lending`, `marketplace`, `insights`, `messages`, `reporting` |
| Package and schema | `wallet/backend/modules/consent`, schema `consent` in `vault` |
| Errors | `WLT-1500` to `WLT-1549` |

## 1. Scope

**In:** acceptance of terms, consents and their withdrawal, access of partners, privacy requests, deletion of an account at the request of the customer, retention schedule and legal holds, register of processing, data location, consent of guardians, data incidents, proof of marketing consent.
**Out:** texts and their versions (`configuration`), closing of the relationship (`onboarding`), encryption and erasure of personal values (`parties`), delivery of messages and files (`messages`), calls to partners (`connectors`), the audit record itself (platform).

## 2. Data

The module stores party IDs, codes and references; free text of requests and incidents is marked `personal` and encrypted.

### 2.1 Consent record

| Field | Type | Notes |
|---|---|---|
| `id` | `cns_` | |
| `party_id` | `pty_` | The person the data is about |
| `given_by` | `pty_` | The person, or a guardian |
| `kind` | `acceptance`, `consent` | Acceptance of terms is a contract; a consent is free and can be withdrawn |
| `purpose` | code of §15 | |
| `text_id`, `text_version`, `language` | references | The exact text shown |
| `method` | `approval`, `tick`, `agent_assisted` | |
| `proof` | approval ID `apr_`, or screen event, or signed record reference | `personal` |
| `channel`, `device_id` | | |
| `receiver` | partner `ptn_`, connector code or empty | |
| `scope` | set of codes | For example `balance`, `movements`, `sms` |
| `given_at`, `expires_at` | instant | |
| `state` | `given`, `withdrawn`, `expired`, `replaced` | §3.1 |
| `ended_at`, `end_reason` | | |
| `last_used_at` | instant | Reported with `consent.ReportUse` |

### 2.2 Terms requirement

| Field | Type | Notes |
|---|---|---|
| `text_id`, `text_version` | | Version held by `configuration` |
| `purpose` | `terms` or `privacy_notice` | |
| `mode` | `notice`, `must_accept` | |
| `effective_from`, `accept_by` | instant | `accept_by` for `must_accept` only |

### 2.3 Privacy request

| Field | Type | Notes |
|---|---|---|
| `id`, `party_id`, `requested_by` | | |
| `type` | `copy`, `correction`, `deletion`, `restriction`, `objection`, `portability` | |
| `details` | text | `personal` |
| `state` | state of §3.2 | |
| `received_at`, `deadline_at` | instant | |
| `refusal_code`, `reason` | | `reason` is `personal` |
| `file_ref`, `file_expires_at` | object reference, instant | Encrypted result of `copy` or `portability` |
| `certificate_id` | | For deletion |

### 2.4 Request part

| Field | Type | Notes |
|---|---|---|
| `request_id`, `module` | | One per module that holds personal data |
| `state` | `asked`, `delivered`, `failed` | |
| `part_ref`, `kept` | object reference; list of category, law, until | `personal` |

### 2.5 Retention rule

| Field | Type | Notes |
|---|---|---|
| `category` | code of §16 | |
| `period`, `start_event` | duration, event | |
| `action` | `delete`, `anonymise`, `erase_party` | |
| `law` | text of the country pack | Shown to the customer |

### 2.6 Retention run

| Field | Type | Notes |
|---|---|---|
| `id`, `started_at`, `ended_at` | | |
| `state` | `running`, `finished`, `finished_with_failures`, `failed` | |
| `counts` | per category and module: found, done, held, failed | |

### 2.7 Legal hold

| Field | Type | Notes |
|---|---|---|
| `id` | | |
| `subject` | `pty_` or `cas_` | |
| `categories` | set or all | |
| `reason`, `placed_by`, `placed_at`, `review_at` | | `reason` is `personal` |
| `state` | `active`, `lifted` | |

### 2.8 Deletion certificate

| Field | Type | Notes |
|---|---|---|
| `id`, `party_id`, `request_id` | | |
| `deleted`, `kept` | lists of category, law, until | |
| `key_destroyed_at` | instant or empty | |
| `hash` | bytes | Recorded in the audit record |

### 2.9 Processing register entry

| Field | Type | Notes |
|---|---|---|
| `source` | module, table, field; partner; connector | Generated from the source code and definitions |
| `category`, `purpose`, `legal_basis` | codes | `legal_basis`: `contract`, `law`, `consent`, `legitimate_interest` |
| `receivers`, `location`, `period` | list, country codes, duration | |

### 2.10 Data incident

| Field | Type | Notes |
|---|---|---|
| `id`, `found_at` | | |
| `categories`, `persons_count` | | |
| `filter` | list of field, operation, value | Finds the persons concerned in the records (`CNS-082`) |
| `affected_ref` | object reference | `personal`; list of party IDs |
| `description`, `measures` | text | `personal` |
| `class` | code of [security](../security.md) §8.1 | Also incidents without personal data are recorded here |
| `authority_deadline_at`, `authority_notified_at` | instant | The first step for the authority for data protection |
| `steps` | list of receiver, form, `due_at`, `sent_at`, receipt | From `incidents.steps` of the country pack (`CNS-085`) |
| `leader` | `stf_` | Whoever leads the work; the person who records it unless another one is named |
| `receivers` | list of receiver, `due_at`, `told_at`, receipt | Everybody of [security](../security.md) §8.3 whom it concerns; everybody while that is not said (`SCR-133`) |
| `customer_text_id` | reference | |
| `state` | `open`, `assessed`, `notified`, `closed` | §3.5 |

## 3. States

### 3.1 Consent record

```mermaid
stateDiagram-v2
  [*] --> given
  given --> withdrawn
  given --> expired
  given --> replaced
  withdrawn --> [*]
  expired --> [*]
  replaced --> [*]
```

| From | To | When |
|---|---|---|
| — | `given` | Given with a proof |
| `given` | `withdrawn` | Withdrawn by the person, a guardian, or by erasure or closing |
| `given` | `expired` | `expires_at` is reached |
| `given` | `replaced` | A newer record for the same purpose, receiver and person |

`withdrawn`, `expired` and `replaced` are final.

### 3.2 Privacy request

```mermaid
stateDiagram-v2
  [*] --> received
  received --> identity_confirmed
  received --> refused
  identity_confirmed --> running
  identity_confirmed --> refused
  running --> waiting
  waiting --> running
  running --> finished
  running --> refused
  waiting --> refused
  finished --> [*]
  refused --> [*]
```

| From | To | When |
|---|---|---|
| — | `received` | The request is stored |
| `received` | `identity_confirmed` | Approval of the customer, or a staff identity check |
| `received` | `refused` | Identity not confirmed within `consent.identityConfirmLifetime`, or withdrawn |
| `identity_confirmed` | `running` | Work started |
| `identity_confirmed`, `running`, `waiting` | `refused` | Staff refuse with a reason, or the customer withdraws |
| `running` | `waiting` | Waiting for the customer, for closing of the relationship, or for a failed part |
| `waiting` | `running` | The awaited item arrived |
| `running` | `finished` | Every part is done and the result delivered |

`finished` and `refused` are final.

### 3.3 Legal hold

| From | To | When |
|---|---|---|
| — | `active` | Placed by authorised staff |
| `active` | `lifted` | Lifted by two members of staff |

`lifted` is final.

### 3.4 Retention run

| From | To | When |
|---|---|---|
| — | `running` | The nightly job starts |
| `running` | `finished` | All categories done |
| `running` | `finished_with_failures` | At least one item failed |
| `running` | `failed` | Configuration incomplete or the job could not proceed |

The last three are final.

### 3.5 Data incident

| From | To | When |
|---|---|---|
| — | `open` | Recorded |
| `open` | `assessed` | Persons, categories and measures are entered |
| `assessed` | `notified` | The authority notice is recorded |
| `assessed` | `closed` | Closed with a recorded reason that no notice is needed |
| `notified` | `closed` | Customers informed where needed and measures done |

`closed` is final.

## 4. How a use of data is decided

1. A module names the purpose of the use and calls `consent.Check` with party, purpose, receiver and scope.
2. The answer is yes only when a record in `given` covers purpose, receiver and every asked scope, has not expired, and no restriction request applies to the purpose.
3. Any other case, an error or a time-out is a no.
4. A positive answer carries the record ID, which the caller keeps as proof.

## 5. Requirements

### 5.1 Giving and checking

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `CNS-001` | The module **MUST** store acceptance of terms and consent as different kinds; an acceptance **MUST NOT** be withdrawn by `consent.Withdraw`, which answers `WLT-1500`. | U | High | WIP |
| `CNS-002` | Every record **MUST** hold purpose, text version and language, method, proof, channel, time, receiver, scope and expiry as they were when given. | I | High | WIP |
| `CNS-003` | If the text version shown is not the current version for the language, then `consent.Give` **MUST** refuse with `WLT-1501` and return the current version. | I | High | WIP |
| `CNS-004` | A consent **MUST NOT** be pre-ticked, **MUST NOT** be combined with another purpose or with terms in one action, and each purpose **MUST** be given by its own action. | E, R | High | WIP |
| `CNS-005` | A service that does not need a consent **MUST** be usable without it; a module **MUST NOT** refuse such a service when `consent.Check` answers no. | E, R | High | WIP |
| `CNS-006` | Where a record is given by approval, the module **MUST** store the approval ID and **MUST** refuse, with `WLT-1502`, an approval that was not verified for this content and party or was already used. | S | High | WIP |
| `CNS-007` | Where a record is given with help of an agent, the module **MUST** require the proof of the person's own action (signature or one-time code) and the ID of the agent; the agent alone **MUST NOT** give it. | S, E | High | WIP |
| `CNS-008` | `consent.Check` **MUST** answer yes only as §4 states, treating a record past `expires_at` as expired before the job has run, within 50 ms at the 95th percentile and from no cached answer older than 5 s. | P, L | High | WIP |
| `CNS-009` | If `consent.Check` cannot be answered, then the caller **MUST** treat it as no, and the use **MUST NOT** happen. | F | High | WIP |
| `CNS-011` | A repeated `consent.Give` with the same content **MUST** return the record already `given`; of two different records for one person, purpose and receiver, the later **MUST** be `given` and the earlier `replaced`, never two in `given`. | P, I | High | WIP |

### 5.2 Withdrawal and partners

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `CNS-020` | Withdrawal **MUST** be possible in no more steps than giving, from the list of consents and from the list of partners, with `session` only and without a reason. | E, R | High | WIP |
| `CNS-021` | A withdrawal **MUST** apply to every `consent.Check` at once and **MUST** publish `consent.withdrawn` so that the receiver is informed within 10 s. | E, L | High | WIP |
| `CNS-022` | If the receiver does not confirm, then the module **MUST** keep the withdrawal valid, repeat the notice until `consent.receiverNoticeRetry` ends and then alert staff. | F | High | WIP |
| `CNS-023` | If a receiver uses data after a withdrawal, then `consent.ReportUse` **MUST** answer no, record the attempt and publish an alert to staff. `consent.Check` answers no and records nothing. | S | High | WIP |
| `CNS-024` | `consent.ListPartnerAccess` **MUST** show for each partner what it may access, since when, the last use, and the control to remove it. | E | Medium | WIP |
| `CNS-025` | When a partner is suspended or removed, the module **MUST** end every record with that receiver as `withdrawn` with reason `partner_removed` and inform the persons. | I | High | WIP |

### 5.3 Terms

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `CNS-030` | A new version of terms with mode `notice` **MUST** be shown and recorded as seen without blocking any service; for `must_accept` the customer **MUST** be told the date before `accept_by` and be able to read the text and the difference to the accepted version. | E | Medium | WIP |
| `CNS-031` | While a `must_accept` version is past `accept_by` and not accepted, `consent.Check` for `terms` **MUST** answer no and the modules **MUST** refuse new money actions with `WLT-1503`; viewing, withdrawing money to the own account, support, privacy requests and closing **MUST** stay possible. | E, S | High | WIP |

### 5.4 Privacy requests

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `CNS-040` | `consent.StartPrivacyRequest` **MUST** store the request with `deadline_at` = `received_at` plus `consent.requestDeadline` and publish `consent.privacyRequestReceived`. | I | High | WIP |
| `CNS-041` | A request **MUST NOT** run before the identity of the requester is confirmed; a wrong or missing proof **MUST** be refused with `WLT-1504` and disclose nothing about any party. | S, E | High | WIP |
| `CNS-042` | If a request of the same type of the same party is open, then a second one **MUST** be refused with `WLT-1505` and name the open one. | I | Medium | WIP |
| `CNS-043` | Every change of state **MUST** follow §3.2 and be shown to the customer with the date and, for `refused` and `waiting`, the reason. | M, E | High | WIP |
| `CNS-044` | The module **MUST** place every request in the queue `privacy_requests` when it needs a person, remind staff at `consent.reminderPoints` of the period and alert at the deadline. | I, F | High | WIP |
| `CNS-045` | A copy **MUST** be one encrypted file holding a readable PDF and machine-readable JSON of every part from every module, collected in the inbox and deleted after `consent.exportLifetime`. | E, S | High | WIP |
| `CNS-046` | If a module has not delivered its part within `consent.partTimeout`, then the request **MUST** become `waiting`, the part `failed`, and staff alerted; an incomplete file **MUST NOT** be delivered as complete. | F | High | WIP |
| `CNS-047` | A copy or portability file **MUST NOT** contain data of another person, except masked counterpart names that the customer already sees. | S | High | WIP |
| `CNS-048` | A correction request **MUST** be decided by staff; for a verified field it **MUST** require new evidence, and a refusal **MUST** carry a reason. | I | Medium | WIP |
| `CNS-049` | A restriction or objection, once accepted, **MUST** make `consent.Check` answer no for the purposes named, except uses with legal basis `law` or `contract`. | I | High | WIP |

### 5.5 Deletion of the account

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `CNS-050` | The app **MUST** offer deletion; the module **MUST** show before confirmation what is deleted at once, what is kept, why and until when. | E | High | WIP |
| `CNS-051` | A deletion needs `approve`; the module **MUST** then publish `consent.erasureStarted`, wait in `waiting` until `onboarding` reports the relationship closed, and **MUST NOT** delete while money, a loan, a dispute or a hold exists. | E, F | High | WIP |
| `CNS-052` | After closing, the module **MUST** end all consents and ask every module to delete what no law needs, within `consent.requestDeadline`. | I, E | High | WIP |
| `CNS-053` | When the last retention period of a party has ended and no hold exists, the module **MUST** call `party.Erase`, ask for deletion of images and messages and record a deletion certificate; while any module has failed, it **MUST** retry, alert staff and issue no certificate. | I, F | High | WIP |
| `CNS-054` | The ledger **MUST** keep its entries with the party ID only; the certificate **MUST** list every category kept with its law and end date. | I | High | WIP |

### 5.6 Retention and holds

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `CNS-060` | A nightly job **MUST** apply every rule of §16 to items whose period has ended, and report per category and module the counts of found, done, held and failed. | I | High | WIP |
| `CNS-061` | If a category has no rule or a rule lacks period, start event or action, then the job **MUST** delete nothing at all, end `failed` with `WLT-1506` and alert staff. | U, F | High | WIP |
| `CNS-062` | The job **MUST** be repeatable: a run stopped by a crash continues and no item is counted or acted on twice. | F | High | WIP |
| `CNS-063` | While a legal hold is `active`, the module **MUST NOT** delete, anonymise or erase anything covered by it, whatever asks, and **MUST** tell the customer only that data is kept by law. | I, S | High | WIP |
| `CNS-064` | A hold **MUST** be placed with a reason by authorised staff and lifted only with a second person. | S | High | WIP |
| `CNS-065` | A period **MUST NOT** be shorter than the legal minimum of the country pack; a configuration that tries it **MUST** be refused. | U | High | WIP |

### 5.7 Register, location and minors

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `CNS-070` | The register of processing **MUST** be generated from the source, holding every field marked personal of every module, partner and connector with category, purpose, legal basis, receivers, location and period. | U | High | WIP |
| `CNS-071` | If a field marked personal has no register entry, then the build **MUST** fail and name the field. | U | High | WIP |
| `CNS-072` | Where `consent.dataLocations` limits where data may go, a connector whose declared receivers are outside **MUST NOT** be activated, and the refusal names `WLT-1507`. | U, C | High | WIP |
| `CNS-073` | While a party is below the majority age, a consent **MUST** be given by an active guardian; a consent of the minor alone **MUST** be refused with `WLT-1508`. | S, I | High | WIP |
| `CNS-074` | When the party reaches majority, every consent given by a guardian **MUST** expire after `consent.majorityGrace`, and the party **MUST** be asked to give it anew. | F, U | High | WIP |

### 5.8 Incidents and marketing

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `CNS-080` | A data incident **MUST** record time found, categories, persons, measures, and set `authority_deadline_at` from `consent.incidentNoticePeriod`. | I | High | WIP |
| `CNS-081` | The module **MUST** alert at half and at the end of the notice period while the authority notice is not recorded. | F | High | WIP |
| `CNS-082` | The list of persons concerned **MUST** be produced from audit records by the filter of the incident, encrypted, visible only with `wallet.consent.incident`. | I, S | High | WIP |
| `CNS-085` | When an incident is recorded or its class changes, the module **MUST** open every step of `incidents.steps` for the class with receiver, form and deadline, counted in hours, business days or months as the pack says (a month ends on the same day of the next month, or on its last day), alert as in `CNS-081` for each, and keep what was sent with its receipt. A step with `without_delay` **MUST** be shown as due at once. An incident **MUST NOT** be closed while a step is open. | F, E | High | WIP |
| `CNS-083` | Marketing consent **MUST** be separate per channel group, off by default and never obtained by silence. | E | High | WIP |
| `CNS-084` | For every marketing message the sender **MUST** hold the record ID returned by `consent.Check` at sending time; a message without it **MUST NOT** be sent. | I, S | High | WIP |

## 6. Operations

| Operation | Caller | Purpose | Approval |
|---|---|---|---|
| `consent.Give` | `customer`, `agent`, `system` | Record acceptance or consent | `session`, `approve` with the method `approval` |
| `consent.Withdraw` | `customer`, `staff`, `system` | End a consent | `session`, `permission+reason` |
| `consent.Check` | `system` | May this use happen | `none` |
| `consent.List` | `customer`, `staff`, `system` | Records and pending terms | `session`, `permission` |
| `consent.ListPartnerAccess` | `customer`, `staff` | Partners with access | `session`, `permission` |
| `consent.ReportUse` | `system` | Record the last use | `none` |
| `consent.StartPrivacyRequest` | `customer`, `staff` | Make a request | `session`, `approve` for a deletion, `permission+reason` |
| `consent.PreviewDeletion` | `customer` | What a deletion removes at once, what is kept, by which law and until when (`CNS-050`) | `session` |
| `consent.GetPrivacyRequest`, `consent.ListPrivacyRequests` | `customer`, `staff` | State and result | `session`, `permission` |
| `consent.CancelPrivacyRequest` | `customer` | Withdraw a request | `session` |
| `consent.DecidePrivacyRequest` | `staff` | Run, refuse, correct | `permission+reason`, `four-eyes+reason` for erasure |
| `consent.SubmitPart` | `system` | A module delivers its part of a copy or deletion | `none` |
| `consent.ConfirmClosed` | `system` | `onboarding` reports the relationship closed | `none` |
| `consent.CheckHold` | `system` (`support`) | Whether a hold covers a person, before it deletes | `none` |
| `consent.PlaceHold` | `staff` | Legal hold | `permission+reason` |
| `consent.LiftHold` | `staff` | Lift a hold | `four-eyes+reason` |
| `consent.GetRetentionReport`, `consent.GetRegister` | `staff` | Runs and register | `permission` |
| `consent.RecordIncident`, `consent.UpdateIncident`, `consent.ListAffected` | `staff` | Incidents | `permission+reason` |
| `consent.ListHolds`, `consent.ListIncidents` | `staff` | Legal holds with their review date; incidents with state and deadline | `permission` |

## 7. Events

| Event | When | Content |
|---|---|---|
| `consent.given` | A record was made | Record ID, party ID, purpose, receiver code, scope, text version |
| `consent.withdrawn` | Withdrawn | Record ID, party ID, purpose, receiver code, reason code |
| `consent.expired` | Expired | Record ID, party ID, purpose |
| `consent.privacyRequestReceived` | A request was stored | Request ID, party ID, type, deadline |
| `consent.privacyRequestFinished` | Finished or refused | Request ID, party ID, type, state |
| `consent.partRequested` | A module must deliver or delete its part | Request ID, party ID, type |
| `consent.erasureStarted` | A deletion was approved | Request ID, party ID |
| `consent.dataErased` | Erasure completed | Party ID, certificate ID |
| `consent.holdPlaced` | A legal hold on a person was placed | Party ID, hold ID |
| `consent.holdLifted` | The last legal hold on a person was lifted | Party ID, hold ID |
| `consent.termsPublished` | A version of terms started | Text ID, version, mode, accept-by date |

## 8. Errors

| Code | Reason | When | Customer sees |
|---|---|---|---|
| `WLT-1500` | `NOT_WITHDRAWABLE` | Withdrawal of an acceptance | Terms cannot be withdrawn. The account can be closed |
| `WLT-1501` | `TEXT_OUTDATED` | An old text version was shown | The text has changed. Read it again |
| `WLT-1502` | `PROOF_INVALID` | Approval or proof wrong or used | The confirmation did not work. Try again |
| `WLT-1503` | `TERMS_NOT_ACCEPTED` | `must_accept` date passed | Accept the new terms to continue |
| `WLT-1504` | `IDENTITY_NOT_CONFIRMED` | Requester not proven | The identity could not be confirmed |
| `WLT-1505` | `REQUEST_ALREADY_OPEN` | Same type is open | A request of this kind is already in progress |
| `WLT-1506` | `RETENTION_INCOMPLETE` | A category has no full rule | — (staff) |
| `WLT-1507` | `LOCATION_NOT_ALLOWED` | Receiver outside the allowed places | — (configuration) |
| `WLT-1508` | `GUARDIAN_REQUIRED` | Consent of a minor without guardian | A parent or guardian must agree |
| `WLT-1509` | `CONSENT_MISSING` | A module refuses a use for want of consent | Allow this use in Data and consents |
| `WLT-1510` | `RECORD_NOT_FOUND` | Unknown record or request, or of another party | Not found |
| `WLT-1511` | `HOLD_ACTIVE` | Deletion against a legal hold | Some data must be kept by law |
| `WLT-1512` | `ILLEGAL_STATE_CHANGE` | Change outside §3 | — (fault) |
| `WLT-1513` | `FILE_EXPIRED` | Copy file no longer kept | The file has expired. Ask for a new copy |

## 9. Settings

| Key | Default | Bounds | Set by | Change |
|---|---|---|---|---|
| `consent.requestDeadline` | country value, 30 d | 1–90 d, not above the law | Country | Dated |
| `consent.reminderPoints` | 50%, 80% of the period | 1–3 points | Institution | Live |
| `consent.identityConfirmLifetime` | 14 d | 1–30 d | Institution | Live |
| `consent.partTimeout` | 24 h | 1 h–7 d | Installation | Restart |
| `consent.exportLifetime` | 30 d | 7–90 d | Country, Institution | Four-eyes |
| `consent.receiverNoticeRetry` | 72 h | 1 h–30 d | Institution | Live |
| `consent.lifetime` | 365 d, per purpose; none for marketing | 1–1 095 d or none | Country, Institution, Product | Dated |
| `consent.retention` | country pack, §16 | not below the law | Country, Institution | Dated |
| `consent.dataLocations` | the country of the institution | list of countries | Country, Institution | Four-eyes |
| `consent.incidentNoticePeriod` | 72 h | 1–720 h | Country | Dated |
| `consent.majorityGrace` | 30 d | 0–90 d | Country | Dated |

## 10. Permissions

| Permission | Allows | Operations |
|---|---|---|
| `wallet.consent.view` | Read records, requests, register and retention reports | `consent.List`, `ListPartnerAccess`, `ListPrivacyRequests`, `GetPrivacyRequest`, `GetRetentionReport`, `GetRegister`, `ListHolds` |
| `wallet.consent.request` | Handle privacy requests | `consent.StartPrivacyRequest`, `DecidePrivacyRequest` |
| `wallet.consent.withdraw` | Withdraw on behalf of a person with a reason | `consent.Withdraw` |
| `wallet.consent.hold` | Place and lift legal holds | `consent.PlaceHold`, `LiftHold` |
| `wallet.consent.incident` | Record incidents and read the list of persons | `consent.RecordIncident`, `UpdateIncident`, `ListIncidents`, `ListAffected` |

## 11. App pages

| Plugin / page | Purpose | Guard | Special states |
|---|---|---|---|
| `security` / `data_consents` | List, give and withdraw consents; accept terms | signed in, `session` | Terms due with date; guardian needed |
| `security` / `partner_access` | Partners with access; remove | signed in, `session` | No partner |
| `security` / `my_data` | Privacy requests and their state; delete account | signed in, `approve` | Request open; file expired; data kept by law |

**Data and consents.** A list by purpose from `consent.List` (`SettingsList`): title, state, date, receiver. Each row opens the exact text (`MarkdownView`) with a switch that is off until the person turns it on (`ConsentCheckbox` for a new consent). Pending terms stand on top with the date, the text in `TermsViewer`, the difference to the accepted version, and one button to accept. Withdrawing asks one confirmation sheet that says what stops.

**Partners with access.** Cards per partner from `consent.ListPartnerAccess`: name, what it may see, since when, last use, and "Remove access". Removal shows a confirmation sheet; the card then disappears and a message confirms it.

**My data.** Requests with `StatusTimeline`: state, date, deadline, reason. Buttons for copy, correction, restriction, objection, portability and deletion. Deletion opens a `WizardForm` with `consent.PreviewDeletion`: what is deleted now, what is kept with law and end date, the effect on money and loans, then approval. A finished copy links to the inbox.

On USSD: withdrawal of marketing consent and the state of a request; no copy or deletion.

## 12. Portal pages

Consent records, privacy request queue, legal holds, retention reports, register of processing, data incidents: [operations portal](../ui/operations-portal.md).

## 13. Acceptance examples

| ID | Given | When | Then |
|---|---|---|---|
| `CNS-003/a` | Text version 4 is current | `consent.Give` shows version 3 | `WLT-1501` with version 4; no record |
| `CNS-004/a` | Registration asks terms and marketing | The customer accepts terms only | One acceptance exists; marketing has no record and registration goes on |
| `CNS-009/a` | The module does not answer within 2 s | `insight` asks before using movements | No categories are computed |
| `CNS-011/a` | Two devices give `partner_share` for one partner at the same moment with different scope | Both are processed | One record is `given`, the other `replaced` |
| `CNS-021/a` | A partner has access to balances | The customer removes it at 12:00:00 | `consent.Check` answers no at once; the partner is informed by 12:00:10 |
| `CNS-022/a` | The partner does not confirm for 72 h | The retry period ends | Access stays refused and staff are alerted |
| `CNS-031/a` | A `must_accept` version with `accept_by` yesterday | A transfer to another person is started | `WLT-1503`; a withdrawal to the own bank account works |
| `CNS-042/a` | A copy request is `running` | A second copy is asked | `WLT-1505` with the ID of the first |
| `CNS-046/a` | The module `lending` does not deliver within 24 h | The timer ends | The request is `waiting`, no file is delivered, staff are alerted |
| `CNS-051/a` | A wallet holds ETB 250.00 | Deletion is approved | The request waits until the money is moved and the account closed; nothing is deleted |
| `CNS-061/a` | The category `location` has no period | The nightly job runs | The run is `failed` with `WLT-1506`; no item of any category is deleted |
| `CNS-063/a` | A hold covers a party and its movements period has ended | The job runs | The item is counted as held and stays |
| `CNS-073/a` | A party aged 15 | The minor gives marketing consent alone | `WLT-1508` |
| `CNS-085/a` | Steps 4 h, 72 h and 1 month to the supervisor, `without_delay` to the persons | An incident of class I1 is recorded at 09:00 | Four open steps, the one to the persons due at once; closing is refused until all are recorded |
| `CNS-081/a` | An incident found on 1 March at 09:00 with 72 h | No notice is recorded | Alerts on 2 March at 21:00 and 4 March at 09:00 |
| `CNS-084/a` | A customer withdrew SMS marketing yesterday | A campaign sends to the customer | The message is not sent and no record ID is held |

## 14. Decisions taken here

| Decision | Reason | How to change it |
|---|---|---|
| Each call of a deletion or of a retention claim is made in a transaction that holds the lock of the holds shared; `consent.PlaceHold` answers only when the running calls are made, and each next call reads the holds anew (`CNS-063`) | Nothing under a hold may be deleted after its answer | Looking at the holds only when a claim is taken |
| The program asks `parties` for age and guardians before the transaction of the call, and only where the age decides. A customer who is no active guardian causes no look at the date of birth of another person | Nobody is asked inside a transaction (`ARC-024`); a refusal must not teach anything | [W-0036](../adr/w-0036-calls-inside-a-program.md), `parts/people/src/ages.rs` |
| A date of birth that is known only by month or year counts to the end of it | In doubt a person is a minor | — |
| The document `terms` of a release names the ID of a text (its name), one purpose, and its versions with first day, languages and the SHA-256 of the words in each. The wording itself belongs to the platform. One purpose has one text | An acceptance then says for good which words were shown, and nobody has to ask which of two texts is in force | `configuration/src/terms.rs` |
| The job puts the version in force of `terms` and `privacy_notice` into the table; a version that was replaced before it came into force there is left out | Customers accept what is in force (`CNS-003`) | — |
| Whoever has accepted a later version of one purpose needs no earlier one, and only the newest is shown as open | An earlier version can no longer be accepted, so its passed date would block for good | `check.sql`, `pending_terms.sql` |
| `accept_by` is the end of the last day in the zone of the institution | The date that customers were told counts whole | — |
| Acceptance and consent are one table with a `kind` | Same proof and history; different rules by kind | — |
| A passed `must_accept` date blocks only new money actions | A customer must still reach own money and rights | `CNS-031` |
| The module asks other modules by events and `consent.SubmitPart` | The module may call only `parties` | Module map |
| The relationship is closed by `onboarding` after `consent.erasureStarted` | `onboarding` owns closing | — |
| An approval is verified before the request reaches the module, and the module stores its ID | The module map gives no call to `identity` | Module map |
| Partner consents expire after 365 days by default; marketing does not | Access by a third party should be renewed; marketing is ended by the person at any time | `consent.lifetime` |
| Incomplete retention configuration deletes nothing | Wrong deletion cannot be undone | — |
| The composition supplies current texts, age and guardians, identity and agent proofs, the holders of personal data and the delivery outside (`Ports`, `Outside`); an unknown answer refuses | The module reads no other module's data | `ports.rs` |
| The request deadline counts calendar time (`consent.requestDeadline` is a duration) | It is the earlier date of the two readings | `CNS-040` |
| A customer's request with a session only stays `received` until staff run it after an identity check | A session alone is no approval | §3.2 |
| A hold on the party, of any category, stops the whole deletion of the account; the retention job holds only the covered category | Deletion cannot be undone | `CNS-051`, `CNS-063` |
| A hold on a case stops the deletion of the accounts that the case concerns; while that is not known, of all | Unknown is never a yes | `CNS-063`, `Ports::cases_concern` |
| Once the account is closed no consent is given for it any more (`WLT-1512`) | `CNS-052` ends them all | — |
| The report `consent.ConfirmClosed` is taken only if `onboarding` itself says the relationship is closed (`Ports`), whatever module calls | A report of another module must not start a deletion | `deletion.rs` |
| A deletion that staff record waits for two persons (`consent.DecidePrivacyRequest`); a person's own needs the approval | A deletion needs `approve` | `CNS-051`, §6 |
| What a law asks for is kept until the closing of the account plus the period of its category, which is never earlier than the end of any item | The longest possible end; nothing is cut short | `CNS-054` |
| The request of a deletion finishes when every module has deleted what no law needs; the certificate follows after the last period | The request has a deadline of days, the periods of years | `CNS-052`, `CNS-053` |
| Holding modules are asked through a trait (`Holders`), not through `consent.SubmitPart` | Who may call `SubmitPart` is not settled | Module map |
| The register is made at build time from the personal fields of the interface definitions and `modules/consent/register.tsv`; partners and connectors come from `Ports` | A field without a line stops the build | `CNS-070`, `CNS-071` |
| The category, purpose and legal basis in `register.tsv` are set per module | A first reading; the compliance officer has to confirm each line | `register.tsv` |
| An incident without a class counts as I1; steps that are not known keep it from being closed; an unknown business day calendar makes a step due at once | In doubt the higher class and the earlier time | `CNS-085`, security §8.1 |
| Receivers are only ever added, one without known hours is due at once, and a notice to one of them is recorded with the form `notice`; that a receiver need not be told is recorded the same way, with the reason as receipt | Nobody can take a duty away without a trace | `SCR-133` |
| After the end of a period the leader is alerted every hour until the notice is recorded | "Until" the notice is recorded | `SCR-133` |
| The interface has `incident_class`, `steps`, `filter` and `sent` for incidents | `CNS-082` and `CNS-085` need them and no field held them | `consent.proto` |
| Marketing consent names exactly one channel group in `scope`, and `consent.Check` must name it | Separate consent per group | `CNS-083` |
| The nightly job takes on at most `consent.retentionClaim` items (default 10, 1 to 100) after each look at the holds and calls for all of them at once; no call follows a hold placed before the look | A hold stops what is not yet acted on, without a query for each item | `Settings::retention_claim` |
| Where data lies (`SCR-162`) is not decided here: the module only refuses connector places outside `consent.dataLocations` and tells staff of ending permits | The residency table and the writing parts are elsewhere | security §6.4 |
| A retention run belongs to one program for five minutes without a sign of life; then another goes on | A stopped run is finished | `consent` settings |
| A call of a deletion or of a retention claim that has not answered after 5 s is dropped and counts as not done: it is noted as `failed` and made again later. The module that was called ends its own work within the same time, so that nothing is removed after the answer of a hold | A hold must not wait for a module that does not answer | `CNS-063` |
| A module delivers only the part that carries its own name | No module speaks for another | `CNS-047` |
| The keyed hash of a request and the sealed answer are kept for a repeated key | Requests and answers hold what a person wrote | `once.rs` |
| The consent page takes the text and its version as given and does not show the exact text | No operation gives the text of a consent to a page | Name the operation, then use `TermsViewer` |
| `CNS-005` is proven by `modules/consent/asks.tsv`: a test fails when a place asks `consent.Check` that the file does not list with what a no does | A rule about all modules | — |

## 15. Purposes

| Purpose | Kind | Receiver | Asked before |
|---|---|---|---|
| `terms` | acceptance | none | Use of the services |
| `privacy_notice` | acceptance | none | Registration |
| `marketing` | consent | none | Each marketing message, per channel group |
| `contacts_matching` | consent | none | `party.MatchContacts` |
| `bureau_request` | consent | credit bureau | A report is asked or records sent, where the law needs consent |
| `partner_share` | consent | partner | A partner receives data |
| `insights` | consent | none | Analysis of spending and forecasts |
| `credit_assessment` | consent | none | Automatic use of account history for a credit decision (`lending`) |
| `location` | consent | none | Reading the location of the device for a feature |
| `biometric_check` | consent | identity verification provider | A face or fingerprint check by a provider |

## 16. Retention categories

The country pack gives each category its period, start event, action and law. No period has a built-in value.

| Category | Holds | Start event | Action |
|---|---|---|---|
| `identity_documents` | Documents, images, identity numbers | Relationship closed | `erase_party` or `delete` |
| `movements` | Movements and journals | Day of the movement | `anonymise` by erasure of the party |
| `messages` | Sent messages and inbox | Sending | `delete` |
| `call_notes` | Notes of staff and recordings | Note made | `delete` |
| `logs` | Technical and access logs | Entry made | `delete` |
| `cases` | Risk, support and dispute cases | Case closed | `delete` |
| `marketing` | Campaign records and proofs of consent | Consent ended | `delete` |
| `location` | Location readings | Reading made | `delete` |
