# Migration and Launch (`MIG`)

One place moves an institution onto the wallet system and, if it wishes, off it. It imports data from an old system, links existing bank customers, changes the mode between `native` and `connected`, switches customers one by one from the old app, controls the launch in waves and produces a complete export on leaving. Every run can be tried, compared, repeated and, until accepted, undone.

| | |
|---|---|
| Module | `migration` · prefix `MIG` · risk High |
| Depends on | Every module |
| Used by | The operations portal |
| Package and schema | `wallet/backend/modules/migration`, schema `migration` in `core` |
| Errors | `WLT-2600` to `WLT-2649` |

It runs in a process of its own in the part `staff`, which exists in the cell only from the first import to the end of hypercare. Foreign files are read in the part `worker`.

## 1. Scope

**In:** runs, file templates and checks, matching of persons, opening balances, history taken over, parallel use and per-customer switch, launch waves and stop limits, hypercare, preparation of people, leaving with export and deletion, launch checklist.
**Out:** the rules of the objects that are created (their owner modules), verification of identity (`onboarding`, `identity`), reports outside migration (`reporting`), calls to external systems (`connectors`).

## 2. Data

The schema `migration` holds party IDs, keys of the old system as keyed hashes and references to files in encrypted object storage. It holds no name, telephone number or identity number.

### 2.1 Run

| Field | Type | Notes |
|---|---|---|
| `id` | `mig_` | |
| `use` | `first_start`, `link_customers`, `mode_change`, `leaving` | |
| `environment` | `test`, `live_copy`, `live` | `live_copy` is a closed copy of `live` without outside connections |
| `state` | §3.1 | |
| `scope` | object types, segments, regions | |
| `files` | list of reference, SHA-256, template version | |
| `counts` | per object: read, valid, created, skipped, rejected | |
| `control_sums` | per currency: balances in file, posted, safeguarded | |
| `trial_of`, `compared_with` | `mig_` | |
| `prepared_by`, `approved_by`, `accepted_by` | user ID | |
| `checkpoint` | position of the last committed batch | |
| `paused` | boolean | |

### 2.2 Imported object

| Field | Type | Notes |
|---|---|---|
| `object_type`, `source_key_hash` | | Unique together per institution |
| `target_id` | ID or empty | Created entity |
| `run_id`, `line` | | |
| `content_hash` | bytes | Detects a changed repeat |
| `result` | `created`, `matched`, `skipped`, `rejected` | |
| `error_code` | code | |

### 2.3 File template

Templates are delivered per object with a version; all text is UTF-8 CSV with a header, amounts as decimal text with currency, dates `YYYY-MM-DD`.

| Object | Required fields |
|---|---|
| `organisation`, `person` | source key, name parts, telephone, identity type and number, date of birth, address, level |
| `relation` | source keys of both, kind, from |
| `wallet` | source key, party key, product, currency, state, opened on |
| `opening_balance` | wallet key, currency, available, held, as of |
| `payee` | party key, kind, destination, label |
| `schedule` | party key, payee key, amount, rule, next date |
| `saved_biller` | party key, biller code, reference |
| `limit` | party key, limit code, value, until |
| `consent` | party key, purpose, version, given at, proof reference |
| `agent`, `outlet` | party key, outlet code, location, class |
| `float` | outlet key, currency, amount |
| `merchant`, `shop` | party key, merchant code, shop address |
| `code_translation` | old code value, merchant or shop key, till |
| `card` | party key, processor reference, product, state (no full card number) |
| `loan` | party key, product, principal rest, interest due, schedule, start |
| `savings` | party key, kind, amount, start, maturity, terms |
| `points` | party key, balance, expiry |
| `history` | wallet key, time, type text, amount, direction, counterparty text masked, old reference |

### 2.4 Customer switch

| Field | Type | Notes |
|---|---|---|
| `party_id` | | |
| `leading_system` | `old`, `new` | Exactly one |
| `switched_at`, `back_until` | instant | `back_until` = switch plus `migration.wayBackPeriod` |
| `wave` | integer | |
| `state` | §3.3 | |

### 2.5 Wave and match proposal

| Entity | Fields |
|---|---|
| `wave` | number, name, share, region set, start, shortest duration, watched figures with limits, state, decisions with names of roles |
| `match_proposal` | run ID, source key hash, candidate party IDs, matched attributes as codes, state, decided by |
| `old_code` | old code value hash, till ID, merchant ID, valid until |
| `full_export` | run ID, file list, hashes, completeness proof, delivered, deletion certificate |

## 3. States

### 3.1 Run

```mermaid
stateDiagram-v2
  [*] --> prepared
  prepared --> checked
  checked --> prepared
  checked --> trial
  trial --> prepared
  trial --> approved
  approved --> running
  running --> compared
  running --> failed
  running --> rolled_back
  compared --> accepted
  compared --> rolled_back
  accepted --> finished
  failed --> running
  failed --> rolled_back
  finished --> [*]
  rolled_back --> [*]
```

| From | To | When |
|---|---|---|
| — | `prepared` | `migration.StartRun` with files |
| `prepared` | `checked` | All checks ran and no blocking error is left |
| `checked`, `trial` | `prepared` | Files were replaced |
| `checked` | `trial` | The trial in `test` and in `live_copy` finished |
| `trial` | `approved` | A second person approved with the data quality report |
| `approved` | `running` | Start time reached or started by a person |
| `running` | `compared` | All batches done and the comparison produced |
| `running` | `failed` | A batch failed after its attempts, or a control sum differs |
| `failed` | `running` | Continued from the checkpoint |
| `compared` | `accepted` | The responsible persons accepted the comparison |
| `accepted` | `finished` | Hypercare entries closed and files removed |
| `running`, `failed`, `compared` | `rolled_back` | Rollback done |

`finished` and `rolled_back` are final. A run can be paused while `running`; the state stays.

### 3.2 Wave

| From | To | When |
|---|---|---|
| `planned` | `open` | Decision to start; invitations are sent |
| `open` | `stopped` | A stop limit or a person stops invitations |
| `stopped` | `open` | Decision after the cause is solved |
| `open` | `done` | Shortest time passed, figures good, decision recorded |

`done` is final.

### 3.3 Customer switch

| From | To | When |
|---|---|---|
| `old_leading` | `switching` | The customer proves identity and agrees, or staff move a group |
| `switching` | `new_leading` | Balances and pending items confirmed |
| `switching` | `old_leading` | A step failed or timed out |
| `new_leading` | `old_leading` | Way back within `migration.wayBackPeriod` |
| `new_leading` | `closed_old` | The period passed or the old app ended |

`closed_old` is final.

## 4. How it works

A run reads files into staged rows, checks them, and creates objects through the operations of the owner modules, never by writing their data. Objects are processed in this order: organisations and persons, relations, wallets, opening balances, payees, schedules, saved billers, limits, consents, agents, outlets, float, merchants, shops, codes, cards, loans, savings, points, history. Each batch is committed with its checkpoint.

## 5. Requirements

### 5.1 Uses and runs

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `MIG-001` | A run **MUST** have exactly one use of §2.1 and follow §3.1; any other change of state **MUST** be refused with `WLT-2600`. | M, I | High | WIP |
| `MIG-002` | A run in `live` **MUST** follow a successful trial in `test` with generated or masked data and a successful trial in a closed copy of `live`, both of the same files and template versions; otherwise `WLT-2601`. | I, E | High | WIP |
| `MIG-003` | The comparison **MUST** show the differences of counts, sums and errors between the trial and the real run, and each difference **MUST** be explained before acceptance. | I | High | WIP |
| `MIG-004` | A run **MUST** need a second person to approve, and accepting **MUST** need finance and operations roles. | S, E | High | WIP |
| `MIG-005` | At most one run that writes **MUST** be `running` per institution; a second start **MUST** be refused with `WLT-2602`. | I, P | High | WIP |
| `MIG-006` | The `live_copy` environment **MUST** have no outside connection and send no message. | S | High | WIP |

### 5.2 Files, checks and repeats

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `MIG-010` | Files **MUST** follow the templates of §2.3; an unknown column, a wrong type or a missing required field **MUST** be reported for that line. | U, C | Medium | WIP |
| `MIG-011` | The check **MUST** produce an error file with file, line, field and reason for every rejected line, without repeating personal values. | I, S | High | WIP |
| `MIG-012` | If a reference points to a missing object, or a source key occurs twice in a file, then the check **MUST** reject both lines with `WLT-2603`. | U | High | WIP |
| `MIG-013` | The same source object in the same content **MUST** have no second effect when a file or a run is repeated. | P, I, F | High | WIP |
| `MIG-014` | If a source key already imported arrives with other content, then the module **MUST NOT** change the object, and **MUST** report `WLT-2604`, unless the run is marked as an update and approved. | I | High | WIP |
| `MIG-015` | Before approval the module **MUST** produce a data quality report with counts of missing, contradicting and outdated data per field, with the owner for each. | I | Medium | WIP |
| `MIG-016` | Files **MUST** be stored encrypted and deleted `migration.fileRetention` after the run is `finished` or `rolled_back`. | S, I | High | WIP |

### 5.3 Matching persons

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `MIG-020` | A person **MUST** be matched to an existing party first by identity number, then by telephone number with name and date of birth, using keyed hashes. | U, P | High | WIP |
| `MIG-021` | A weak or ambiguous match **MUST NOT** link automatically; it **MUST** become a `migration_exceptions` item with the matched attributes as codes. | I, S | High | WIP |
| `MIG-022` | If two rows match one party, or one row two parties, then no link **MUST** be made until staff decide. | I, P | High | WIP |
| `MIG-023` | Linking by staff (`migration.LinkParty`) **MUST** need a second person and **MUST** publish `migration.partyLinked`; a wrong link **MUST** be reversible while no movement used it. | I, S | High | WIP |
| `MIG-024` | Persons without a match **MUST** be created with `party.Create`; levels **MUST** be set only through `onboarding` with the evidence of the file, and a level without evidence **MUST** become the lowest level. | I, S | High | WIP |
| `MIG-025` | A telephone number held by another active party **MUST NOT** be taken; the row **MUST** become an exception. | S, I | High | WIP |

### 5.4 Objects

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `MIG-030` | Every object **MUST** be created through the operation of its owner module, in the order of §4, and **MUST** follow that module's rules; a refusal **MUST** be reported per line. | I | High | WIP |
| `MIG-031` | A consent **MUST** be taken over only with a proof reference; without one it **MUST NOT** be recorded. | S, I | High | WIP |
| `MIG-032` | A payee, schedule or saved biller whose destination fails its check **MUST** be imported as inactive, and the customer **MUST** be asked to confirm it before first use. | I, E | Medium | WIP |
| `MIG-033` | A schedule **MUST NOT** execute for a date before the switch of its customer, and **MUST NOT** run in both systems for one date. | P, F | High | WIP |
| `MIG-034` | An old QR code of a merchant **MUST** be resolved through the translation table to the new till until `migration.oldCodeLifetime`; an unknown code **MUST** be refused (`WLT-2605`). | E, I | High | WIP |
| `MIG-035` | A card **MUST** be taken over by processor reference only; a full card number **MUST** be refused and the file rejected (`WLT-2606`). | S | High | WIP |
| `MIG-036` | A loan **MUST** be imported with the outstanding principal, interest due and remaining schedule; if the schedule does not add up to the rest, the line **MUST** be rejected. | U, P | High | WIP |
| `MIG-037` | History of at least `migration.historyMonths` **MUST** be taken over as read-only entries marked as taken over, which **MUST NOT** post journals, count for limits or be disputed as movements. | I, E | High | WIP |
| `MIG-038` | Points and savings **MUST** be imported with their expiry and terms, and their balances compared with the control sums. | I | Medium | WIP |

### 5.5 Opening balances

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `MIG-040` | An opening balance **MUST** be one journal per wallet, debit 1200 and credit the customer, merchant or float account, posted in batches through `ledger.PostAll`; a held amount **MUST** be placed as a hold. | I, P | High | WIP |
| `MIG-041` | A wallet **MUST** receive its opening balance exactly once, also after a crash or a repeat. | P, F | High | WIP |
| `MIG-042` | The total posted **MUST** equal the total of the old system and the confirmed safeguarded money, per currency, to the last minor unit; otherwise the run **MUST** become `failed` with `WLT-2607` and no acceptance is possible. | P, I | High | WIP |
| `MIG-043` | The acceptance of opening balances **MUST** be signed by two finance persons with a security key, on the hash of the totals. | S, E | High | WIP |
| `MIG-044` | The account 1200 entries of a run **MUST** be cleared by the transfer of the safeguarded money, and the module **MUST** report any rest until it is zero. | I | High | WIP |
| `MIG-045` | A negative or unknown balance **MUST NOT** be posted; the line **MUST** be an exception. | U | High | WIP |

### 5.6 Speed, pause and rollback

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `MIG-050` | 1,000,000 customers with wallets **MUST** be processed in at most 4 hours on the reference installation. | L | Medium | SPEC |
| `MIG-051` | A run **MUST** be pausable and continued from its checkpoint without repeating effects. | F, P | High | WIP |
| `MIG-052` | A run **MUST** limit its load so that payments of live customers stay within their latency targets. | L, F | High | WIP |
| `MIG-053` | Rollback **MUST** be possible until `accepted`: balances are reversed by journals, created objects are closed or erased under the retention rules, and nothing of a customer who already moved money is removed (`WLT-2608`). | I, F | High | WIP |
| `MIG-054` | If a batch fails after `migration.batchAttempts`, then the run **MUST** become `failed` with the failing lines, and the committed batches **MUST** stay. | F | High | WIP |

### 5.7 Sign-in and parallel use

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `MIG-060` | PINs and passwords **MUST NOT** be read, stored or transferred; old PIN blocks **MAY** be converted only inside a security device by a connector. | S | High | WIP |
| `MIG-061` | The first sign-in in the new app **MUST** prove the telephone number and a known secret or an identity document, register the device anew and set a new PIN; a customer without a smartphone **MUST** set it by USSD. | S, E | High | WIP |
| `MIG-062` | At any time exactly one system **MUST** be leading for a customer, and only the leading system **MUST** accept payments for that customer. | M, F | High | WIP |
| `MIG-063` | A switch **MUST** finish within 10 s at the 95th percentile; if it fails, the old system **MUST** stay leading and the customer **MUST** be told (`WLT-2609`). | F, L | High | WIP |
| `MIG-064` | If a payment of the old system is still pending at the switch, then the switch **MUST** wait or the pending amount **MUST** be held in the new wallet, so that the money is neither lost nor spent twice. | F, I | High | WIP |
| `MIG-065` | After the switch the old app **MUST** show a notice with the way to the new app, and payments there **MUST** be refused. | E | High | WIP |
| `MIG-066` | A customer or staff with a reason **MUST** be able to go back within `migration.wayBackPeriod`; the movements since the switch **MUST** be delivered to the old system before it becomes leading again. | I, E | High | WIP |
| `MIG-067` | If the old system cannot confirm the movements, then the way back **MUST** be refused (`WLT-2610`) and the new system **MUST** stay leading. | F | High | WIP |
| `MIG-068` | The end date of the old app **MUST** be announced at least `migration.endNotice` before it, by message and in both apps. | E | Medium | WIP |

### 5.8 Launch in waves

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `MIG-070` | Launch **MUST** follow the waves of §15; a wave **MUST** open only after the previous one is `done` and a named role decided. | I, E | High | WIP |
| `MIG-071` | The members of a wave **MUST** be chosen by a stable hash of the party ID and the region, so that a person invited once stays invited. | U, P | Medium | WIP |
| `MIG-072` | A wave **MUST NOT** become `done` before its shortest duration, and **MUST NOT** while a watched figure is past its limit (`WLT-2611`). | U, I | High | WIP |
| `MIG-073` | When a stop limit is passed, the module **MUST** stop new invitations within 5 min, publish `migration.rolloutStopped` and alert the deciding roles; customers already switched **MUST** stay. | F, I | High | WIP |
| `MIG-074` | `migration.StopRollout` **MUST** be available to the named roles at any time, with a reason. | S, E | High | WIP |
| `MIG-075` | For `migration.hypercarePeriod` after the last wave, the module **MUST** show a daily report of success rate, complaints, differences and support load to the deciding roles. | I | Low | WIP |
| `MIG-076` | A notice about the move **MUST** be sent by the plan with a way for the customer to check that it comes from the institution; it **MUST NOT** contain a link that asks for a PIN, password or code. | S, E | High | WIP |
| `MIG-077` | No wave **MUST** open unless every point of §14 marked as required for it has a stored proof and the signature of its responsible role with `migration.SignLaunchPoint`. | I, E | High | WIP |

### 5.9 Mode change and leaving

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `MIG-080` | A change of `wallet.mode` between `native` and `connected` **MUST** be a run with balances compared per wallet before and after, and **MUST NOT** take effect while any differs (`WLT-2612`). | I, E | High | WIP |
| `MIG-081` | On leaving, the module **MUST** deliver a complete export in documented formats within `migration.exportDeadline`, with counts, control sums and hashes as proof of completeness. | I, C | High | WIP |
| `MIG-082` | Deletion after leaving **MUST** follow the institution's written confirmation, the legal retention and two persons, and **MUST** produce a certificate; earlier deletion **MUST** be refused (`WLT-2613`). | S, I | High | WIP |

## 6. Operations

| Operation | Caller | Purpose | Approval |
|---|---|---|---|
| `migration.StartRun`, `UploadFile`, `CheckRun`, `StartTrial` | `staff` | Prepare and try a run | `permission+reason` |
| `migration.ApproveRun` | `staff` | Approve | `four-eyes+reason` |
| `migration.ListRuns`, `GetRun`, `GetErrorFile`, `GetQualityReport` | `staff` | Runs and their results | `permission` |
| `migration.ListMatches`, `ListWaves`, `GetWave` | `staff` | Match proposals; waves with watched figures and limits | `permission` |
| `migration.GetLaunchList` | `staff` | Checklist of §14 | `permission` |
| `migration.SignLaunchPoint` | `staff` | Confirm one point with its proof | `permission+reason` |
| `migration.PauseRun`, `ResumeRun` | `staff` | Pause and continue | `permission+reason` |
| `migration.RollbackRun`, `AcceptRun`, `SignOpeningBalances` | `staff` | Undo or accept | `four-eyes+reason` |
| `migration.LinkParty`, `DecideMatch` | `staff` | Decide matches | `four-eyes+reason` |
| `migration.StartSwitch` | `customer`, `staff` | Move one customer | `approve`, `permission+reason` |
| `migration.GoBack` | `customer`, `staff` | Return to the old system | `approve`, `permission+reason` |
| `migration.ResolveOldCode` | `system` | Translate an old code | `none` |
| `migration.PlanWave`, `AdvanceWave`, `ResumeRollout` | `staff` | Waves | `four-eyes+reason` |
| `migration.StopRollout` | `staff` | Stop invitations | `permission+reason` |
| `migration.StartFullExport`, `ConfirmDeletion` | `staff` | Leaving | `four-eyes+reason` |
| `migration.ChangeMode` | `staff` | Change between `native` and `connected` for a run of the use `mode_change` | `four-eyes+reason` |

## 7. Events

| Event | When | Content |
|---|---|---|
| `migration.runFinished` | A run is `finished` or `rolled_back` | Run ID, use, state, counts |
| `migration.runFailed` | A run became `failed` | Run ID, error code |
| `migration.partyLinked` | A match was decided or made | Run ID, party ID |
| `migration.customerSwitched`, `migration.customerReturned` | The leading system changed | Party ID, time |
| `migration.rolloutStopped` | Invitations stopped | Wave number, figure code or person role |
| `migration.waveChanged` | A wave changed state | Wave number, state |

## 8. Errors

| Code | Reason | When | Customer sees |
|---|---|---|---|
| `WLT-2600` | `RUN_STATE` | Transition not allowed | — (staff) |
| `WLT-2601` | `TRIAL_MISSING` | No matching trials | — (staff) |
| `WLT-2602` | `RUN_ALREADY_ACTIVE` | Another run writes | — (staff) |
| `WLT-2603` | `REFERENCE_INVALID` | Missing or double source key | — (staff) |
| `WLT-2604` | `SOURCE_CHANGED` | Same key with other content | — (staff) |
| `WLT-2605` | `OLD_CODE_UNKNOWN` | Old code not in the table or expired | This code is no longer valid. Ask the merchant for the new one |
| `WLT-2606` | `CARD_DATA_REFUSED` | A full card number in a file | — (staff) |
| `WLT-2607` | `BALANCE_MISMATCH` | Control totals differ | — (staff) |
| `WLT-2608` | `ROLLBACK_NOT_POSSIBLE` | Run accepted or customers already moved money | — (staff) |
| `WLT-2609` | `SWITCH_FAILED` | The switch did not finish | The move did not work. The old app still works. Try again later |
| `WLT-2610` | `WAY_BACK_NOT_POSSIBLE` | Period passed or old system cannot take the movements | Going back is no longer possible. Contact the bank |
| `WLT-2611` | `WAVE_NOT_READY` | Time, figure or checklist not met | — (staff) |
| `WLT-2612` | `MODE_CHANGE_DIFFERS` | Balances differ | — (staff) |
| `WLT-2613` | `DELETION_NOT_ALLOWED` | Retention or confirmation missing | — (staff) |
| `WLT-2614` | `SYSTEM_NOT_LEADING` | Action for a customer whose leading system is the other one | Please use the other app for this account |

## 9. Settings

| Key | Default | Bounds | Set by | Change |
|---|---|---|---|---|
| `migration.historyMonths` | 13 | 13–84 | Institution | Four-eyes |
| `migration.wayBackPeriod` | 14 d | 0–30 d | Institution | Four-eyes |
| `migration.endNotice` | 60 d | 30–365 d | Country, Institution | Four-eyes |
| `migration.oldCodeLifetime` | 24 months | 6 months–5 y | Institution | Four-eyes |
| `migration.fileRetention` | 90 d | 7–365 d | Installation, Institution | Four-eyes |
| `migration.batchSize` | 1,000 | 100–10,000 | Installation | Live |
| `migration.batchAttempts` | 3 | 1–10 | Installation | Live |
| `migration.hypercarePeriod` | 30 d | 14–90 d | Institution | Live |
| `migration.waves` | §15 | at least the shortest times of §15 halved at most | Institution | Four-eyes |
| `migration.stopLimits` | §15 | stricter or equal unless approved by compliance | Institution | Four-eyes |
| `migration.exportDeadline` | 30 d | 10–90 d | Installation | Four-eyes |

## 10. Permissions

| Permission | Allows | Operations |
|---|---|---|
| `wallet.migration.view` | Read runs, errors, quality reports, waves | `migration.ListRuns`, `GetRun`, `GetErrorFile`, `GetQualityReport`, `ListWaves`, `GetWave`, `GetLaunchList` |
| `wallet.migration.run` | Prepare, check, try, pause and resume runs | `migration.StartRun`, `UploadFile`, `CheckRun`, `StartTrial`, `PauseRun`, `ResumeRun` |
| `wallet.migration.approve` | Approve, accept, roll back | `migration.ApproveRun`, `AcceptRun`, `RollbackRun` |
| `wallet.migration.finance` | Sign opening balances | `migration.SignOpeningBalances` |
| `wallet.migration.match` | Decide matches | `migration.ListMatches`, `LinkParty`, `DecideMatch` |
| `wallet.migration.switch` | Switch or return customers | `migration.StartSwitch`, `GoBack` |
| `wallet.migration.waves` | Plan, advance and resume waves | `migration.PlanWave`, `AdvanceWave`, `ResumeRollout` |
| `wallet.migration.stop` | Stop invitations | `migration.StopRollout` |
| `wallet.migration.launch` | Confirm the points of the launch checklist that name the own role | `migration.SignLaunchPoint` |
| `wallet.migration.leave` | Full export and deletion | `migration.StartFullExport`, `ConfirmDeletion` |
| `wallet.migration.mode` | Change the mode of the wallets | `migration.ChangeMode` |

## 11. App pages

| Plugin / page | Purpose | Guard | Special states |
|---|---|---|---|
| `onboarding` / `move` | Explain the move, check the proof of the bank, start the switch | before sign-in, after the telephone proof | Already moved; old system unreachable |
| `home` / `moved` | What was taken over, what to confirm, way back | signed in | Way back period over |

**`move`.** From the top: a short explanation with the pictures of the steps (`OnboardingPager`); how to recognise a true notice of the bank; fields for the telephone number (`PhoneInput`); the next steps of identity proof; consent to the terms (`TermsViewer`, `ConsentCheckbox`). The PIN and device steps are pages of the plugin `access`.

**`moved`.** A list of what arrived: balance (`MoneyText`), payees, schedules and billers to confirm (`SettingsList`), history marked "from the old app" (`TransactionListItem`), and the button to go back with its last date.

On USSD: the first PIN, the switch and the balance after it.

## 12. Portal pages

- Runs, files, checks, error file, quality report, trial comparison: [operations portal](../ui/operations-portal.md).
- Opening balances with control totals and signatures: [operations portal](../ui/operations-portal.md).
- Match proposals: [operations portal](../ui/operations-portal.md).
- Waves, watched figures, stop button, hypercare: [operations portal](../ui/operations-portal.md).
- Launch checklist, full export and deletion: [operations portal](../ui/operations-portal.md).

## 13. Acceptance examples

| ID | Given | When | Then |
|---|---|---|---|
| `MIG-002/a` | A run whose files changed after the trial | It is started in `live` | `WLT-2601` |
| `MIG-005/a` | A run is `running` | A second run is started | `WLT-2602` |
| `MIG-012/a` | A wallet line points to a person key that is not in the file | The check runs | Both lines rejected with `WLT-2603` in the error file |
| `MIG-013/a` | A file of 10,000 persons | It is run twice | 10,000 persons exist; the second run reports all as skipped |
| `MIG-021/a` | A telephone number matches but the date of birth differs | Matching runs | No link; an item in `migration_exceptions` |
| `MIG-034/a` | A printed old code of a merchant | A customer scans it after the move | The new till is shown |
| `MIG-040/a` | A wallet of 1,234.56 with 100.00 held | The opening balance is posted | Debit 1200 and credit 2000 of 1,234.56; a hold of 100.00; available 1,134.56 |
| `MIG-041/a` | The process stops in batch 37 | The run continues | Every wallet has exactly one opening journal |
| `MIG-042/a` | File total 5,000,000.00; safeguarded 4,999,999.99 | The comparison runs | `failed`, `WLT-2607`; acceptance not offered |
| `MIG-050/a` | 1,000,000 customers on the reference installation | The run starts | It is `compared` within 4 hours and live payments stay within target |
| `MIG-051/a` | A run is paused at 40% | It is resumed next day | The total counts equal those of an unpaused run |
| `MIG-053/a` | A customer of the run has already sent money | Rollback is asked | `WLT-2608` |
| `MIG-063/a` | The old system does not answer during a switch | 10 s pass | The old system stays leading; `WLT-2609` |
| `MIG-064/a` | A transfer of 200 is pending in the old system | The customer switches | 200 is held in the new wallet until the outcome is known |
| `MIG-066/a` | A customer moved 5 days ago with 3 payments | Way back is chosen | The 3 movements reach the old system, then it becomes leading |
| `MIG-072/a` | A 1% wave open for 2 days with a shortest time of 7 | Advance is pressed | `WLT-2611` |
| `MIG-073/a` | Success rate falls to 94% with a limit of 97% | 5 min pass | Invitations stop, `migration.rolloutStopped`, switched customers stay |
| `MIG-082/a` | Legal retention of 10 years still runs | Deletion is confirmed | `WLT-2613` |

## 14. Launch checklist

A point is done only with its proof stored. "All" means every wave needs it from the first; "5%" and later mean from that wave on.

| No | Area | Point | Proof | Responsible role | From wave |
|---|---|---|---|---|---|
| 1 | Law | Licence or bank approval for the services offered | Document | compliance_officer | All |
| 2 | Law | Terms and privacy notice approved and active | Version IDs | compliance_officer | All |
| 3 | Law | Data protection assessment signed | Document | compliance_officer | All |
| 4 | Law | Regulatory calendar loaded and checked | Calendar export | compliance_officer | All |
| 5 | Law | Consents of the old system reviewed | Sample record | compliance_officer | All |
| 6 | Money | Safeguarding accounts opened and confirmed | Bank letter | finance_controller | All |
| 7 | Money | Opening balances signed by two persons | Signed totals | finance_controller | All |
| 8 | Money | Account 1200 cleared or rest explained | Report `money_in_transit` | finance_controller | All |
| 9 | Money | General ledger export accepted for 5 days | Receipts | finance_operator | All |
| 10 | Money | Fees, taxes and limits verified against the pack | Trial results | product_manager | All |
| 11 | Money | Adjustment pairs and limits set | Configuration version | finance_controller | All |
| 12 | Money | Reconciliation run on real files | Run report | finance_operator | All |
| 13 | Risk | Screening lists loaded and updating | Connector state | aml_officer | All |
| 14 | Risk | Risk rules tried and active | Trial report | fraud_analyst | All |
| 15 | Risk | Fraud report path and emergency stop tested | Test record | fraud_analyst | All |
| 16 | Risk | Suspicious-activity reporting route tested | Test record | aml_officer | All |
| 17 | Security | Penetration test without open high findings | Report | compliance_officer | All |
| 18 | Security | Staff roles filled, no conflicts | Role export | institution_admin | All |
| 19 | Security | Security keys issued for critical actions | List | institution_admin | All |
| 20 | Security | Audit chain verification passes | Signed result | auditor | All |
| 21 | Security | Key custody and rotation recorded | Record | engineer | All |
| 22 | Technical | Connectors pass their contract tests | Test report | engineer | All |
| 23 | Technical | Load test at twice the expected peak | Report | engineer | 5% |
| 24 | Technical | Restore test of the databases passed | Record | engineer | All |
| 25 | Technical | Failover test passed | Record | engineer | 5% |
| 26 | Technical | Alerts reach the on-duty staff | Test alert | engineer | All |
| 27 | Technical | Day closing and proof passed for 5 days | Proof results | finance_controller | All |
| 28 | Technical | Rollback of a run exercised in `test` | Run record | finance_operator | All |
| 29 | Apps | Release of the app in the stores, minimum version set | Store links | product_manager | All |
| 30 | Apps | Accessibility test passed | Report | product_manager | 20% |
| 31 | Apps | USSD menu tested on each network | Test record | product_manager | All |
| 32 | Apps | All languages reviewed | Sign-off | product_manager | All |
| 33 | Data | Data quality report reviewed with owners | Signed report | finance_operator | All |
| 34 | Data | Match exceptions below the agreed number | Queue report | support_lead | All |
| 35 | Data | Old codes translation table tested with printed codes | Test record | merchant_manager | All |
| 36 | Data | Card references checked with the processor | Reply | card_operator | All |
| 37 | People | Support staff trained and tested | Attendance and test | support_lead | All |
| 38 | People | Branch staff trained | Attendance | support_lead | 1% |
| 39 | People | Agents trained and float ready | List | agent_manager | 1% |
| 40 | People | Merchants informed with new material | List | merchant_manager | 5% |
| 41 | People | Training mode used by every team | Records | support_lead | All |
| 42 | People | Answers to the 50 most frequent questions published | Help articles | support_lead | All |
| 43 | People | Films and texts ready | Links | marketing | All |
| 44 | Customers | Notice plan with proof of the bank's identity approved | Plan | compliance_officer | 1% |
| 45 | Customers | Warning about fraud during the move published | Message | fraud_analyst | All |
| 46 | Customers | End date of the old app announced | Message | marketing | 20% |
| 47 | Operations | Queues staffed for the expected load | Shift plan | support_lead | All |
| 48 | Operations | Stop limits set and stop button exercised | Test record | finance_controller | All |
| 49 | Operations | Named deciders and deputies for each wave | List | institution_admin | All |
| 50 | Operations | Incident and communication plan exercised | Record | compliance_officer | 1% |

## 15. Waves

| Wave | Who | Shortest time | Stop limits |
|---|---|---|---|
| 1 | Staff | 14 d | success rate below 97%, any money difference, any open high incident |
| 2 | Friends invited by staff | 14 d | as wave 1, crash rate above 1% |
| 3 | 1% | 7 d | success rate below 97%, crash rate above 1%, complaints above 5 per 1,000 in 7 days |
| 4 | 5% | 7 d | as wave 3, support load above 80 per 1,000 active per day |
| 5 | 20% | 14 d | as wave 4 |
| 6 | 50% | 14 d | as wave 4 |
| 7 | 100% | 30 d hypercare | as wave 4 |

Figures are those of `reporting` §15. Any money difference stops every wave.

Preparation of people before wave 1: agents, branch staff and support receive training with texts, films and the training mode of `operations`; the 50 most frequent questions are answered in the help of `support`.

## 16. Decisions taken here

| Decision | Reason | How to change it |
|---|---|---|
| Opening balances are posted by the system after two finance signatures, not as movements | No payment takes place; the journals are checked as one set | Decision record |
| History is taken over read-only | Old postings cannot be proven by this ledger | — |
| PINs are never carried over | Old secrets and their protection cannot be verified | Security device conversion by a connector |
| The way back lasts 14 days | Long enough to find a fault, short enough to end double running | `migration.wayBackPeriod` |
| Stop limits stop invitations, not switched customers | Moving people back at once would cause more harm | Staff can use the way back per customer |
| Waves use a stable hash | The same people stay in the group when a wave is repeated | — |
| The launch checklist is part of the module | A launch without proof is the main risk | Institution adds points by configuration |
| Every template has a source key; an opening balance is also one per wallet | One rule for repeats (MIG-013, MIG-041) | Template version |
| A file ends with a line end; only `text/csv` is taken | A cut or packed file is refused | — |
| A trial is the dry run of the check; it needs file sums equal to the control totals | No other module is called; a live run compares with the dry run of the same files | Decision record |
| A match by identity number also needs the date of birth and an active party | The stricter reading of MIG-021 | Decision record |
| A link is reversible until the run is approved | Before that no movement can have used it | A reversal through `party` |
| Card numbers: every run of 12 digits in a card file; in free text elsewhere 13 to 19 digits that pass the check digit | Identity and telephone numbers are not card numbers | — |
| A schedule is imported inactive | It waits for the switch of its customer (MIG-033) | Customer switch |
| Signer and acceptor are not the person who prepared the run | MIG-004, MIG-043 | Decision record |
| A key of a person and of an organisation names neither; a second old record of a party is decided by staff, also across runs | A reference and a balance have one owner (MIG-012, MIG-022) | Decision record |
| History that does not reach `migration.historyMonths` back is refused when a wallet of the run is that old | MIG-037 | Setting |
| `StartRun` takes control sums of savings and points | MIG-038 compares balances | Template version |
| A rollback is refused once a customer moved money, switched, or a later run started; updates of an update run are not undone | Nothing of another is removed (MIG-053) | Decision record |
| A switch needs the same money on both sides in every currency; otherwise the old system stays leading | Nothing is spent twice (MIG-064) | Decision record |
| A customer switches only while the rollout is not stopped, the figures of the last opened wave were read in the last 5 minutes and are within its limits, and the customer belongs to an open or done wave; the database checks it at begin and end of the switch | A customer must not come before the wave; unknown is not good (MIG-070, MIG-073) | — |
| Region and hash of a party are those of the first time the module saw it | A changed region moves nobody (MIG-071) | — |
| Waves 1 and 2 are the groups that `party` names; a wave has no name and no region set of its own | `PlanWave` names none | Change of the interface |
| The shortest time counts from the opening, and anew after a stop; times are those of the database | Another clock ends no wave | — |
| A stop holds every wave, also between waves; it is lifted by two persons while the figures are good | MIG-074 says at any time | — |
| The named role of a wave decision is the holder of `wallet.migration.waves`; a point of the checklist is signed by a member of staff who has its role, for the institution served | MIG-070, MIG-077 | — |
| Stop limits are those of §15 or stricter; a weaker one approved by compliance is not taken | No proof of that approval reaches the module | Change of the interface |
| `migration.ChangeMode` is signed by two persons who did not prepare the run, after the four-eyes change of `wallet.mode`; money stands still while both sides are read, and a repeat goes on where the last call stopped | MIG-080 names a run; the operation is answer Q-01 of W-0037 | — |
| A change of mode also needs both sides to add up to the control totals of the run; nothing compared is a difference | An empty answer proves nothing | — |
| A full export has scope `all` only, the files of the templates of §2.3 and `journal` and `audit`, each sealed for the key of the institution with HPKE (DHKEM X25519, HKDF-SHA256, AES-256-GCM) with a manifest of records, sums and hashes; a difference of sums is `WLT-2607` | MIG-081 asks for a complete export | Template version |
| A confirmed deletion closes every switch; it is refused while money is open or moved after the export, or a run or switch is under way | What came after the export would be lost | — |
| Only live runs put items into `migration_exceptions` | A trial reaches nobody (MIG-006) | — |
| The move pages ask for no bank proof and show no way-back date | No operation gives the date or takes the proof from a page | Name the operation |
