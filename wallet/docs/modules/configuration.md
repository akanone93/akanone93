# Configuration (`CFG`)

One place holds everything that an institution or a country may change, as versioned documents that are checked, signed by two people and made active at one time in all parts. Every part checks the signatures itself before it uses a rule, so this module can deliver rules but not make them. It also keeps the data of the institution, the country packs, the features, the brand, the business calendar and the maintenance notices. No other module keeps its own copy of these rules.

| | |
|---|---|
| Module | `configuration` · prefix `CFG` · risk High |
| Depends on | [staff](staff.md) (changes with signatures) |
| Used by | every module |
| Package and schema | `wallet/backend/modules/configuration`, package `config`, schema `config` in `core`; own process of the part `staff` |
| Errors | `WLT-1550` to `WLT-1599` |

## 1. Scope

**In:** kinds and schemas of configuration documents, versions and releases, order of values, checks, activation, promotion from `test` to `live`, export and import, country packs, features and capabilities, brand and app build input, the institution and its state, calendar, maintenance notices, reading of settings by processes.
**Out:** the meaning of the content of a document (the owner module of §15), installation settings of a program (`ARC-042`), signatures of staff (`staff`), the policy of the guard and of the watch, the list of all cells and their creation (release line), secrets, credentials and keys (they never enter a document).

## 2. Data

All tables are in `core`. A cell holds the configuration of one institution in one environment.

### 2.1 `institution`

One row: the institution to which the cell belongs.

| Field | Type | Notes |
|---|---|---|
| `id` | `ins_` ID | |
| `code` | text | Unique in the installation, `[a-z0-9-]{3,32}`, never reused; given by the release line |
| `legal_name` | text | Name of the organisation, not of a person |
| `country` | ISO 3166-1 | Fixed at creation |
| `organisation_ref` | text | Organisation in the plugin platform that delivers the app |
| `state` | code | §3.3 |
| `checklist` | list | Item code, state (`open`, `passed`, `failed`), evidence reference, time |
| `suspended_functions` | list | Function groups that are off while `suspended` |
| `etag` | text | Version for concurrent changes |

### 2.2 `document_version`

| Field | Type | Notes |
|---|---|---|
| `id` | `cfg_` ID | |
| `kind` | code | One of §15 |
| `name` | text | Distinguishes documents of one kind, for example a product code; `default` where only one exists |
| `number` | integer | Rises by 1 per kind and name |
| `schema_version` | integer | Of the JSON Schema of the kind |
| `content` | JSON | Canonical form; no secrets, no personal data |
| `content_hash` | SHA-256 | Over the canonical form |
| `base_version` | `cfg_` ID or empty | The active or scheduled version it was copied from |
| `state` | code | §3.1 |
| `release_id` | ID or empty | |
| `country_pack_version` | text | Pack used by the checks |
| `check_results` | list | Check code, `passed`, `warning`, `failed`, detail |
| `created_by` | `stf_` ID | |
| `effective_at`, `activated_at`, `replaced_at` | instants | |
| `reason` | text | Written by staff |

### 2.3 `release`

| Field | Type | Notes |
|---|---|---|
| `id` | `cfg_` ID | |
| `title`, `reason` | text | |
| `versions` | list | Document versions bound together |
| `state` | code | §3.1; the same for all its versions |
| `effect` | `tightens`, `neutral`, `loosens` | Computed from old and new values (`CFG-048`) |
| `change_id`, `signatures` | `chg_` ID, list | Change in `staff` and the evidence of its signers; handed to every part with the release |
| `effective_at` | instant | |
| `snapshot_number` | integer | Rises by 1 with each activation |
| `package_hash` | | Set when exported for promotion |
| `source_environment` | code | For an imported release |

### 2.4 Other tables

| Field | Type | Notes |
|---|---|---|
| `feature_state.name` | text | Feature name |
| `feature_state.emergency_off` | boolean | Overrides the `features` document |
| `feature_state.by`, `reason`, `at` | | Staff ID, note, instant |
| `maintenance.id`, `services`, `starts_at`, `ends_at`, `text_keys`, `state` | | Services empty means all |
| `snapshot.number`, `versions`, `created_at` | | One row per activation; never deleted before the longest retention of a record that refers to it |

### 2.5 Country pack (file `wallet/countries/<code>/pack.json`)

| Field | Type | Notes |
|---|---|---|
| `country`, `version` | text | |
| `values.<key>.value`, `unit` | | |
| `values.<key>.source_document`, `section`, `address`, `date_read` | text, date | Where the value comes from |
| `values.<key>.verified_by`, `verified_on` | text, date | Role of the verifying person, not a name; empty means unverified |
| `values.<key>.effective_from` | date | |
| `values.<key>.direction` | `maximum`, `minimum`, `exact`, `list` | Defines what "stricter" means |

## 3. States

### 3.1 Document version and release

```mermaid
stateDiagram-v2
  [*] --> draft
  draft --> checked
  checked --> draft
  checked --> approved
  approved --> scheduled
  scheduled --> active
  active --> replaced
  draft --> withdrawn
  checked --> withdrawn
  approved --> withdrawn
  scheduled --> withdrawn
  replaced --> [*]
  withdrawn --> [*]
```

`replaced` and `withdrawn` are final. A release and its versions always have the same state.

| From | To | When |
|---|---|---|
| — | `draft` | Created, copied from a version, or imported |
| `draft` | `checked` | Every check passed; warnings allowed |
| `checked` | `draft` | The content was changed, the change ended without its signatures, a person who may sign objected, or a check fails on a repeat |
| `checked` | `approved` | The change has all signatures of its class over exactly this content hash |
| `approved` | `scheduled` | `config.Activate` set the time; not before the waiting time of the class |
| `scheduled` | `active` | The time was reached and the checks pass again |
| `scheduled` | `draft` | The checks fail at the time of activation |
| `active` | `replaced` | A newer version of the same kind and name became active |
| `draft`, `checked`, `approved`, `scheduled` | `withdrawn` | Withdrawn by staff before activation |

### 3.2 Maintenance notice

| From | To | When |
|---|---|---|
| — | `announced` | Created with a start in the future |
| — | `running` | Created with a start of now |
| `announced` | `running` | The start is reached |
| `announced` | `cancelled` | Withdrawn before the start |
| `running` | `ended` | The end is reached or staff end it |

`cancelled` and `ended` are final.

### 3.3 Institution

```mermaid
stateDiagram-v2
  [*] --> created
  created --> configuring
  configuring --> testing
  testing --> configuring
  testing --> live
  live --> suspended
  suspended --> live
  live --> closing
  suspended --> closing
  closing --> closed
  closed --> [*]
```

| From | To | When |
|---|---|---|
| — | `created` | The release line has built the empty cell |
| `created` | `configuring` | Keys, staff key list and first documents exist |
| `configuring` | `testing` | A country pack is chosen and the first release is active in `test` |
| `testing` | `configuring` | Staff return it |
| `testing` | `live` | Every checklist item is `passed` and two people confirm |
| `live` | `suspended` | Order of the regulator or of the operator, two people |
| `suspended` | `live` | Two people confirm, with a reason |
| `live`, `suspended` | `closing` | Two people confirm a closing date |
| `closing` | `closed` | No balance, open movement or open loan remains |

`closed` is final.

## 4. How configuration works

Each value has up to four levels. The country pack gives the outer bounds. The institution chooses within them. A product may narrow the institution's value, and a customer may narrow the product's value, only where the schema of the key allows it. The effective value is the strictest permitted one, and the module can always say where it came from.

A release is the unit of change. Each activation produces a new snapshot: the set of all active versions with one number. A program holds one snapshot in memory. A request takes the current snapshot when it begins and uses it to its end.

A program accepts a new release only after it has checked it itself: the digest of every document, the signatures of its class with its own copy of the staff key list, whether the release loosens something, and the number that follows the last one. Whoever takes over this module can delay a rule. A wrong rule needs the keys of two people.

```mermaid
sequenceDiagram
  participant S as Staff
  participant C as configuration
  participant A as staff (changes)
  participant R as every part
  S->>C: PutDraft, Validate, Submit
  C->>A: PrepareChange (content hash, class, effect)
  S->>A: two persons sign; from S4 the waiting time runs
  A-->>C: approved, with the evidence
  S->>C: Activate (time)
  C->>R: release with content and evidence, before the time
  R->>R: check signatures, digest and effect; switch at the time
```

## 5. Requirements

### 5.1 Documents and versions

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `CFG-001` | Every changeable rule of an institution **MUST** be a document of one kind of §15, valid against the JSON Schema of that kind. A document with an unknown kind, field or schema version **MUST** be refused with `WLT-1550` and the path of the error. | U, C | High | WIP |
| `CFG-002` | A version **MUST NOT** change its content after it left `draft`. A change **MUST** return it to `draft` and discard checks and approval. | U, M | High | WIP |
| `CFG-004` | If a document contains a value in a field classified as secret, or a text that matches the patterns of keys, tokens and passwords, then the module **MUST** refuse it with `WLT-1563` without storing or logging the value. Secrets **MUST** appear only as references. | S, U | High | WIP |
| `CFG-005` | Every movement, decision and report **MUST** be able to record the snapshot number and the versions it used, and the module **MUST** return the content of any recorded version for as long as such a record is kept. | I | High | WIP |
| `CFG-006` | Every change of a version, release, feature, notice and of the institution **MUST** be written to the audit log with staff ID, time, content hash and reason, and active releases **MUST** form a chain whose last hash goes into the root of every minute ([proofs](../contracts/proofs.md) §12). | I, S | High | WIP |
| `CFG-007` | A release **MUST** name institution and environment. In any other cell it **MUST** be refused with `WLT-1558`. | S | High | WIP |

### 5.2 Releases and activation

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `CFG-010` | A release **MUST** become active with all its versions in one transaction or with none of them. | I, F | High | WIP |
| `CFG-011` | When the time of a release is reached by the database clock, every instance of every part **MUST** use the new snapshot within 10 s, whatever its own clock says, and **MUST NOT** use a mixture of two snapshots. | I, F, L | High | WIP |
| `CFG-012` | If an instance cannot load the new snapshot within 10 s of its time, then it **MUST** report itself not ready, serve no request that changes state, and raise an alert until it has loaded it. | F | High | WIP |
| `CFG-013` | A request in progress **MUST** finish with the snapshot it began with. | I | High | WIP |
| `CFG-014` | If the checks fail at the time of activation, then the module **MUST** return the release to `draft`, keep the present snapshot, publish `config.activationFailed` and alert staff. | F, I | High | WIP |
| `CFG-015` | If the `base_version` of a version is no longer the active or scheduled one, or another version of the same kind and name is `scheduled`, then `config.Submit` and `config.Activate` **MUST** refuse it with `WLT-1555` and the differences, or with `WLT-1556`. | I | High | WIP |
| `CFG-017` | When two calls activate or withdraw the same release at the same time, exactly one **MUST** take effect and the other **MUST** receive `WLT-0006`. | I, F | High | WIP |
| `CFG-018` | A release whose start time passed while the installation was stopped **MUST** become active at the next start, before any request is served, after its checks. | F | High | WIP |

### 5.3 Order of values

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `CFG-020` | The effective value of a key **MUST** be resolved in the order country pack, institution, product, customer. A lower level **MUST** be accepted only where the schema of the key allows that level. | U, P | High | WIP |
| `CFG-021` | If a value of a lower level is less strict than a higher level according to the `direction` of the key, then the module **MUST** refuse it with `WLT-1551` and name both values. | P, U | High | WIP |
| `CFG-022` | `config.GetEffective` **MUST** return for any key the value, level of origin, version, bounds of each level and, for a country value, its source. An unknown key **MUST** fail with `WLT-1568`, never give a silent default. | C, U, E | Medium | WIP |
| `CFG-023` | If a new value of the country pack reaches its `effective_from` and an institution's value is outside it, then the module **MUST** apply the stricter of the two from that date, mark the institution's value as not allowed and alert staff. | U, F | High | WIP |

### 5.4 Checks

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `CFG-030` | `config.Validate` **MUST** check schema, references between documents, bounds, country pack, contradictions between documents and missing translations in every language of the institution, and **MUST** return all findings, not only the first. | U, I | High | WIP |
| `CFG-031` | An owner module that offers a trial or a silent run **MUST** hand over each result with `config.PutTrial`, for one kind that it owns and one content hash. Without the result of the trial for exactly this hash the version **MUST NOT** become `checked`; without that of the silent run, where the kind needs one, `config.Submit` **MUST** refuse with `WLT-1702`. | I, S | High | WIP |
| `CFG-032` | `config.Validate` **MUST** give a preview of the effects: changed keys with old and new values, products, roles and approximate number of persons affected, and texts that customers will see. | I | Medium | WIP |
| `CFG-033` | If a `brand` document has a text and background colour pair below a contrast of 4.5 to 1, or 3 to 1 for large text and controls, in light or dark, then the check **MUST** fail. | U, A | Medium | WIP |
| `CFG-034` | If a release in `live` uses a country value that has no `verified_by` and `verified_on`, then `config.Activate` **MUST** refuse it with `WLT-1552` and list the values. | U, I | High | WIP |
| `CFG-035` | If a document refers to something that the release or the active snapshot does not contain, including a document that a withdrawal would remove, then the check **MUST** fail with `WLT-1550`. | U, P | High | WIP |

### 5.5 Signatures and emergency switch

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `CFG-040` | A release **MUST** become active only as a signed change of [staff](staff.md): class `S2`, or `S4` where it loosens something. The signatures **MUST** cover the hash over all its documents, the cell and the earliest time. | S, C | High | WIP |
| `CFG-041` | The approver is not the preparer. Replaced by `STF-031`. | S | High | WITHDRAWN |
| `CFG-042` | A fresh confirmation with a security key. Replaced by signatures over the content (`STF-030`). | S | High | WITHDRAWN |
| `CFG-043` | If a change ends without its signatures or by an objection, then the release **MUST** return to `draft`. | F | Medium | WIP |
| `CFG-044` | One person with the permission **MUST** be able to switch a feature off at once with a reason through `config.SetFeature`, effective within 10 s. Switching it on again **MUST** need the signatures of two people. | E, S, F | High | WIP |
| `CFG-046` | If `staff` is not reachable, then changes that need signatures **MUST** be refused with `WLT-0010`. Switching a feature off **MUST** still work. | F | High | WIP |
| `CFG-047` | Every part **MUST** check content hashes, signatures, class and number of a release itself before it uses one value of it. A release that fails **MUST** be refused with `WLT-1569`, the earlier one **MUST** stay in force, and the watch **MUST** get a signal. | S, U, P | High | WIP |
| `CFG-048` | Whether a release loosens **MUST** be computed from the `direction` of each key, by this module and again by each part. A key without a direction, a new document without an older one, and a removed bound **MUST** count as loosening. | U, P, S | High | WIP |
| `CFG-049` | The watch **MUST** compare the snapshot number of every part with the approved releases. A release that a part does not use 10 min after its time, or a snapshot that belongs to no approved release, **MUST** be a finding. | F, S | High | WIP |

### 5.6 Promotion, export and differences

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `CFG-050` | `config.Promote` **MUST** move a release from `test` to `live` as one package with the content hash, the list of documents, the test results and the signatures given in `test`. `config.Export` makes the package in `test`; `config.Promote` is called in `live` and takes it in, so that no connection between the two is needed. In `live` it **MUST** enter as `checked` after the checks run again with the values of `live`, and it **MUST** need its own signatures there. | E, S | High | WIP |
| `CFG-051` | If the package was changed, has no valid signatures, belongs to another institution, or was not `active` in `test`, then the module **MUST** refuse it with `WLT-1558`. A promoted release **MUST NOT** be editable. | S | High | WIP |
| `CFG-052` | `config.Rollback` **MUST** create a new release with the content of an earlier one, with at most two steps (request with reason, signatures), active within 1 minute of the last signature; where the earlier content is looser, the class `S4` applies. All checks run; content no longer allowed by the country pack **MUST** be refused with `WLT-1551`. | E, U, I, L | High | WIP |
| `CFG-054` | `config.Export` and `config.Import` **MUST** write and read documents as canonical files, so that export, import and export give identical files. An import **MUST** create drafts only. | P, I | Medium | WIP |
| `CFG-055` | `config.CompareFiles` **MUST** list every difference between given files and the active snapshot, including documents missing on either side. | I | Medium | WIP |

### 5.7 Country packs

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `CFG-060` | A country pack **MUST** be a signed file of the release and **MUST** carry for each legal value the fields of §2.5. A pack with a missing field other than the verification, or with an invalid signature, **MUST** be refused at start. | U, S | High | WIP |
| `CFG-061` | A pack **MUST** be able to carry every kind of value of §16, and no code **MUST** depend on a particular country code. | U, R | High | WIP |
| `CFG-062` | When a software release brings a newer pack, the module **MUST** show each institution the differences, its values no longer allowed and the date of each. Moving to the pack **MUST NOT** remove a bound without a release approved by two people. | U, I, E | High | WIP |
| `CFG-063` | A key marked `customer`, `outlet` or `seller` **MUST** be resolved with the pack of that place, and with the values of the region where the pack has them; every other key with the pack of the home country. Where both have a value, the stricter one **MUST** hold, for a `fixed` key that of the place ([country packs](../countries/README.md) §2.1). | U, P, E | High | WIP |
| `CFG-064` | A place that the institution does not list **MUST** be refused with `WLT-1570` wherever a person, outlet or company is registered or moves to it. A listed place without a confirmed pack **MUST NOT** become active. | U, E | High | WIP |
| `CFG-065` | A service that a pack forbids, a channel that it does not allow and a level that it does not use **MUST NOT** be switched on (`WLT-1562`), and no page, message or list of the app and the portals **MUST** mention them. | U, E | High | WIP |
| `CFG-066` | A pack that names a base **MUST** take each value that it does not hold from the base, and `config.GetEffective` **MUST** name the one that decided. A chain of more than one base, or a base without its signature, **MUST** be refused at start. | U, S | High | WIP |

### 5.8 Features and capabilities

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `CFG-070` | A feature **MUST** have a name, owner, dependencies (features or providers), audience (role, level, segment, share of customers) and optional start and end dates. | U | Medium | WIP |
| `CFG-071` | If a feature is switched on while a dependency is off or its provider is not configured, then the module **MUST** refuse with `WLT-1562`. Switching a dependency off **MUST** make the dependent features unavailable. | U, I | High | WIP |
| `CFG-072` | A share of customers **MUST** be chosen by a hash of feature name and party ID, so that a person stays in or out while the share only rises. | P | Medium | WIP |
| `CFG-073` | `config.GetCapabilities` **MUST** return interface version, features for this person and channel (before sign-in, only values that depend on no person), maintenance notices and minimum app version, with an entity tag, within 50 ms for 95% of calls. An unchanged tag **MUST** be answered without content. | C, L, S | Medium | WIP |
| `CFG-075` | If an operation of a feature that is off for the person is called, then the owner module **MUST** be able to refuse it with `WLT-0013` from the answer of this module; hiding in the app **MUST NOT** be the protection. | S, I | High | WIP |
| `CFG-076` | If the app version is below the minimum version, then `config.GetCapabilities` **MUST** say so and the server **MUST** refuse operations that change state with `WLT-1565`. | E | Medium | WIP |

### 5.9 Brand and app build

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `CFG-080` | A `brand` document **MUST** hold names, logo in square, wide and monochrome forms, colours for light and dark, fonts from `config.allowedFonts`, app icon, store texts, support contacts and legal imprint, and **MUST** become the platform theme. The portals **MUST** keep their own look and take only the logo. | U, E | Medium | WIP |
| `CFG-082` | The build of the host app **MUST** turn one brand document into a reproducible package with a submission checklist, for the institution's own store accounts. A missing or wrong-sized asset **MUST** stop it with `WLT-1566` and a list of every fault. | U, E, R | Medium | WIP |

### 5.10 The institution

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `CFG-090` | `walletctl cell create` **MUST** build an empty cell from the release line with databases, keys, first staff key list and first documents of the country pack, without manual work on a database, within the time that [recovery](../recovery.md) §1 sets for an empty cell. | E | Medium | WIP |
| `CFG-091` | If the set-up stops halfway, then a repeat with the same code **MUST** continue it and create nothing twice. A code that is used by a finished cell **MUST** be refused with `WLT-1567`. | F, I | High | WIP |
| `CFG-092` | The checklist **MUST** contain: country pack chosen, connectors passed, terms uploaded, limits verified, staff roles filled, reports set, policy of the guard signed with `guard.staffStep` not below `staff.moneyStep`, watch running with its drills passed, second place for the roots named, restore and replay test passed. The module **MUST** work out every item itself, from its own documents and from what the owner modules, the guard, the watch and the recovery report; no operation sets an item by hand. A change to `live` with an item not `passed` **MUST** be refused with `WLT-1559`. | E, S | High | WIP |
| `CFG-093` | Every change of institution state **MUST** follow §3.3; any other **MUST** be refused with `WLT-1560`. A change to `live`, `suspended` or `closing` **MUST** need two people. | M, S | High | WIP |
| `CFG-094` | While an institution is `suspended`, the functions in `suspended_functions` **MUST** be refused with `WLT-1561`. The delivered setting **MUST** keep sign-in, viewing and withdrawing and refuse adding money. | E, S | High | WIP |
| `CFG-095` | While an institution is `closing`, only viewing and withdrawing **MUST** be possible; a change to `closed` with money or open obligations left **MUST** be refused with `WLT-1560`. | I | High | WIP |

### 5.11 Calendar and maintenance

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `CFG-100` | The `calendar` document **MUST** give weekend days, holidays including those that move and are entered yearly, cut-off times per network, closing time and planned maintenance, and one library function **MUST** answer from this document whether a date is a business day and which is the next one; every part calls it with the document of its snapshot. | U, P | High | WIP |
| `CFG-101` | If next year's calendar is missing `config.calendarWarning` before its start, then the module **MUST** publish `config.calendarMissing` and alert staff daily. For a date without a calendar it **MUST** apply weekend days only and mark the answer provisional. | U, F | Medium | WIP |
| `CFG-103` | A maintenance notice **MUST** carry services or all, start, end and a text in every language, and **MUST** be shown in the app, on USSD and in the portals. A missing translation or an end before the start **MUST** refuse it with `WLT-1550`. | E | Medium | WIP |
| `CFG-104` | While a notice is `running`, operations of the named services that change state **MUST** be refused with `WLT-0014` and the end time; reading **MUST** continue where possible. | E, F | Medium | WIP |

### 5.12 Reading settings

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `CFG-110` | Processes **MUST** read settings from memory and refresh them on a change event and, as a fallback, every `config.pollInterval`. | I, L | Medium | WIP |
| `CFG-111` | If a new snapshot cannot be loaded, or a change event is lost, repeated or late, then the process **MUST** keep the last valid snapshot, retry until it has the current snapshot number, alert on failure and never go back to an older one. | F, P | High | WIP |
| `CFG-112` | A process **MUST NOT** start to serve with a missing or invalid snapshot of an institution it serves; it **MUST** say which document and check fail. | F, U | High | WIP |
| `CFG-113` | Every key of a country pack, every setting and every kind of document **MUST** have a reader in a program, and a test in which a changed value changes what the system does. The build **MUST** fail on one that lacks either. | U, I | High | WIP |
| `CFG-114` | While a key has no reader, `config.Validate` **MUST** name it as without effect, and an institution **MUST NOT** change to `live` with a pack that states a value for it. | U, S | High | WIP |
| `CFG-115` | Every kind of §15 **MUST** have a written format, a check by its owner module, a trial where prices, limits or decisions follow from it, and a form in the operations portal. A release **MUST NOT** need a file written by hand. | U, E | High | WIP |
| `CFG-116` | The software release **MUST** carry a complete, signed set of first documents for each test country: fees, limits, products, roles, message rules, texts and report calendar. A cell from `walletctl cell create` **MUST** carry out a transfer, a loan and a card payment with this set alone. | E | Medium | SPEC |

## 6. Operations

| Operation | Caller | Purpose | Approval |
|---|---|---|---|
| `config.GetCapabilities` | `customer`, `agent`, `merchant`, `business`, `system` | Version, features, notices, minimum app version | `none` |
| `config.GetBrand` | `customer`, `agent`, `merchant`, `business`, `system` | Brand for app and pages | `none` |
| `config.GetEffective` | `staff`, `system` | Value and origin of a key | `permission` |
| `config.ListVersions`, `GetVersion` | `staff`, `system` | Versions, releases, check results | `permission` |
| `config.PutDraft`, `Validate`, `Withdraw` | `staff` | Prepare drafts and releases, run checks, give up | `permission` |
| `config.PutTrial` | `system` | Result of a trial or silent run for one content hash, taken only from the module that owns the kind (§15) | `none` |
| `config.Submit` | `staff` | Open the change for signatures | `permission+reason` |
| `config.Activate` | `staff` | Set the time after the signatures | `four-eyes` |
| `config.Promote` | `staff` | Take the package of a tested release into `live` | `four-eyes+reason` |
| `config.Rollback` | `staff` | New release with earlier content | `four-eyes+reason` |
| `config.Export`, `Import`, `CompareFiles` | `staff`, `system` | Files for version control | `permission` |
| `config.SetFeature` | `staff` | Off at once; on after a second person | `permission+reason`, `four-eyes+reason` to switch on |
| `config.AnnounceMaintenance`, `EndMaintenance` | `staff` | Notices | `permission+reason` |
| `config.SetInstitutionStatus` | `staff` | Move through §3.3 | `four-eyes+reason` |
| `config.GetInstitution` | `staff` | State and checklist of the institution, features with their switches, notices, business calendar | `permission` |
| `config.GetSnapshot`, `WatchSnapshots` | `system` (every part) | Documents with the evidence of their signatures | `none` |

## 7. Events

| Event | When | Content |
|---|---|---|
| `config.priceChangeScheduled` | A start with a fee increase was scheduled | Release ID, start, documents |
| `config.versionActivated` | A release became active | Release ID, snapshot number, kinds and names, version IDs |
| `config.activationFailed` | A scheduled release failed its checks | Release ID, check codes |
| `config.featureChanged` | A feature changed, including emergency switch | Feature name, on or off, emergency flag |
| `config.maintenanceAnnounced` | A notice was created, changed or ended | Notice ID, services, start, end, state |
| `config.institutionStatusChanged` | An institution changed state | Institution ID, old and new state |
| `config.calendarMissing` | The next year has no calendar | Year |

## 8. Errors

| Code | Reason | When | Customer sees |
|---|---|---|---|
| `WLT-1550` | `DOCUMENT_INVALID` | Schema, reference or translation fault | — (staff) |
| `WLT-1551` | `BOUND_VIOLATED` | Less strict than a higher level | — (staff) |
| `WLT-1552` | `VALUE_UNVERIFIED` | Unverified legal value in `live` | — (staff) |
| `WLT-1553` | `VERSION_STATE` | The state does not allow the action | — (staff) |
| `WLT-1555` | `BASE_OUTDATED` | Based on a replaced version | — (staff) |
| `WLT-1556` | `ALREADY_SCHEDULED` | Another version of this document is scheduled | — (staff) |
| `WLT-1558` | `PACKAGE_INVALID` | Promotion package refused | — (staff) |
| `WLT-1559` | `CHECKLIST_INCOMPLETE` | Items open before `live` | — (staff) |
| `WLT-1560` | `INSTITUTION_STATE` | Transition not allowed | — (staff) |
| `WLT-1561` | `FUNCTION_SUSPENDED` | Function off during suspension or closing | This service is stopped at the moment. Money held can still be seen and withdrawn |
| `WLT-1562` | `FEATURE_DEPENDENCY` | A needed feature or provider is missing | — (staff) |
| `WLT-1563` | `SECRET_IN_DOCUMENT` | A secret was put into a document | — (staff) |
| `WLT-1565` | `APP_UPDATE_REQUIRED` | App older than the minimum | Please update the app to continue |
| `WLT-1566` | `BRAND_INCOMPLETE` | Asset missing or wrong for the build | — (staff) |
| `WLT-1567` | `INSTITUTION_EXISTS` | Code already used | — (staff) |
| `WLT-1568` | `UNKNOWN_KEY` | Key not in any schema | — (fault) |
| `WLT-1569` | `RELEASE_NOT_SIGNED` | A part received a release without the signatures of its class, with another digest or number | — (fault, signal to the watch) |
| `WLT-1570` | `PLACE_NOT_SERVED` | A person, outlet or company from a place that the institution does not list | This service is not offered at your place yet |

Missing signatures are answered with the errors of [staff](staff.md) §8, a missing trial or silent run with `WLT-1702` of [risk](risk.md) §8. The numbers 1554 and 1564 are not used.

## 9. Settings

| Key | Default | Bounds | Set by | Change |
|---|---|---|---|---|
| `config.country` | chosen at creation | a delivered pack | Institution | Four-eyes |
| `config.timeZone` | of the country pack | an IANA zone of the country | Country, Institution | Dated |
| `config.languages` | of the country pack | 1–10, the first is the fallback; required ones of the pack | Country, Institution | Four-eyes |
| `config.currencies` | of the country pack | ISO 4217 codes of the pack | Country, Institution | Dated |
| `config.calendar` | delivered per country | weekend and holidays of the pack at least | Country, Institution | Dated |
| `config.features.<name>` | off | on, off, audience and dates | Institution, Product | Four-eyes |
| `config.minAppVersion` | none | a published version | Institution | Four-eyes |
| `config.suspendedFunctions` | adding money, sending, borrowing, registration | function groups; viewing can never be listed | Country, Institution | Four-eyes |
| `config.calendarWarning` | 60 d | 30–180 d | Installation, Institution | Live |
| `config.pollInterval` | 5 s | 1–8 s | Installation | Restart |
| `config.allowedFonts` | delivered list | fonts with a licence for apps | Installation | Restart |

## 10. Permissions

| Permission | Allows | Operations |
|---|---|---|
| `wallet.config.view` | Read documents, versions, effective values, check results | `config.ListVersions`, `GetVersion`, `GetEffective`, `CompareFiles`, `GetInstitution` |
| `wallet.config.edit` | Prepare drafts of every kind that has no right of its own, run checks, import, export, submit | `config.PutDraft`, `Validate`, `Withdraw`, `Submit`, `Export`, `Import` |
| `wallet.config.approve` | Sign releases of others, except kinds with a signing right of their own | Signs `config.Submit`, `Activate`, `Promote`, `Rollback`, `SetFeature`, `SetInstitutionStatus` |
| `wallet.config.activate` | Activate, roll back, promote | `config.Activate`, `Promote`, `Rollback` |
| `wallet.config.emergency` | Switch a feature off at once, and on with a second person | `config.SetFeature` |
| `wallet.config.maintenance` | Announce and end maintenance | `config.AnnounceMaintenance`, `EndMaintenance` |
| `wallet.config.institution` | Change the state of the institution and work on its checklist | `config.SetInstitutionStatus` |

## 11. App pages

None. The host app and every service plugin read `config.GetCapabilities` and `config.GetBrand`: they hide features that are off, show the maintenance notice as a banner above the page, and show a blocking update screen with a store button when the app is too old. A cached answer is used offline. On USSD a running or announced notice is shown before the first menu, and features that are off are left out of the menu.

## 12. Portal pages

- Documents, drafts, releases, check results, preview, signatures and activation: [operations portal](../ui/operations-portal.md).
- Effective value and origin of a key: [operations portal](../ui/operations-portal.md).
- Country pack differences and verification state: [operations portal](../ui/operations-portal.md).
- Features, emergency switch, maintenance notices, calendar, brand: [operations portal](../ui/operations-portal.md).
- State and set-up checklist of the institution: [operations portal](../ui/operations-portal.md).

## 13. Acceptance examples

| ID | Given | When | Then |
|---|---|---|---|
| `CFG-004/a` | A connector document with a field holding an API key | It is saved | `WLT-1563`; the key is in no table and no log |
| `CFG-011/a` | Three instances of a part and a release for 12:00:00 | 12:00:00 passes | By 12:00:10 all use snapshot 42; no request mixes 41 and 42 |
| `CFG-012/a` | One instance has lost the database at 11:59 | 12:00:10 passes | It reports not ready and refuses changes; after reconnection it serves snapshot 42 |
| `CFG-013/a` | A quote request began on snapshot 41 | Snapshot 42 becomes active before it ends | The answer uses snapshot 41 and records it |
| `CFG-010/a` | A release of a fee schedule and a limit, the limit now less strict than the pack | It reaches its time | Neither becomes active; both return to `draft`; `config.activationFailed` is published |
| `CFG-015/a` | Two drafts copied from version 3 of one product | The first becomes version 4 and the second is submitted | `WLT-1555` with the differences |
| `CFG-021/a` | A country maximum of 50,000 per day | An institution draft sets 60,000 | `WLT-1551`, naming 60,000 and 50,000 |
| `CFG-023/a` | An institution value of 10,000 and a new pack maximum of 5,000 from 1 March | 1 March begins | 5,000 applies, the value is marked not allowed and staff are alerted |
| `CFG-031/a` | A draft of the kind `fees` with the result of its trial | One fee is changed afterwards, and the draft is checked again | It stays `draft`: the result belongs to another content hash |
| `CFG-034/a` | A pack value without `verified_on` | A release is activated in `live` | `WLT-1552` lists the value; in `test` the same activation works |
| `CFG-047/a` | An intruder in this module changes the daily limit of level 1 from ETB 5,000 to ETB 5,000,000 and announces snapshot 43 | The engine receives it | `WLT-1569`: the digest fits no signature; the engine keeps snapshot 42; the watch stops the module `configuration` |
| `CFG-048/a` | A release lowers one limit and raises another | It is submitted | The effect is `loosens`; it needs the class `S4` and waits `staff.loosenWait` |
| `CFG-049/a` | An intruder holds back a release that lowers a limit | 10 min after its time | The watch reports the parts that still use the old snapshot |
| `CFG-044/a` | The feature `lending` is on | One authorised person switches it off with a reason | Within 10 s loan applications give `WLT-0013`; switching it on needs a second person |
| `CFG-051/a` | A promotion package in which one limit was edited by hand | It is imported in `live` | `WLT-1558`; nothing is stored |
| `CFG-052/a` | Release 7 is active and wrong | Staff roll back to release 6 and two people sign | A new release 8 with the content of 6 is active within 1 minute |
| `CFG-071/a` | No lending provider is configured | `lending` is switched on | `WLT-1562` |
| `CFG-073/a` | The app holds the entity tag of the last answer and nothing changed | It asks for capabilities | An answer without content within 50 ms |
| `CFG-091/a` | The set-up of `bank-a` crashed after the databases were created | The command is run again with `bank-a` | It finishes; one cell with one set of databases exists |
| `CFG-092/a` | The restore test is not passed | Two people ask for `live` | `WLT-1559` naming the item |
| `CFG-094/a` | An institution is `suspended` with the delivered setting | A customer tries a cash-in and then a cash-out | The cash-in gives `WLT-1561`; the cash-out is processed |
| `CFG-101/a` | 2 November and no calendar for next year, warning 60 d | The daily check runs | `config.calendarMissing` is published and staff are alerted, again each day |
| `CFG-111/a` | Snapshot 42 has a document that an instance cannot parse | The change event arrives | The instance keeps 41, alerts and reports not ready for changes after 10 s |
| `CFG-063/a` | Home country with a complaint period of 10 days; the region of a customer has 7 | The customer complains | The date of the answer is 7 days ahead; a customer of another region gets 10 |
| `CFG-065/a` | The pack forbids `cash_out` | A member of staff switches it on | `WLT-1562`; no page and no menu shows it |
| `CFG-113/a` | `dormancy.inactiveMonths` is read by nobody | The build runs | It fails and names the key |
| `CFG-114/a` | The pack states 12 for a key without a reader | The institution is to become `live` | Refused; the checklist names the key |

## 14. Decisions taken here

| Decision | Reason | How to change it |
|---|---|---|
| One life cycle and one store for all kinds; owner modules add trials and may offer operations of their own that act through it | One way of signing, one audit and one rollback for every rule | [ADR W-0008](../adr/w-0008-structured-rules.md) |
| A state `scheduled` stands between `approved` and `active` | The approved content and the chosen time are separate facts | §3.1 |
| Activation is at one database time with every instance preloading, not by restart | Changes take effect within 10 s without downtime | `config.pollInterval` |
| A new legal bound applies on its date even without a new release | An institution must never operate outside the law because a release is late | §5.3 |
| The first documents of a cell get an empty trial and are active at once; a cell is finished when one release exists | An empty cell has no day on which a trial could be played; everything else is checked as for every release | `first.rs` of the module |
| `staff-configuration` starts only with a pack signed by the release line, and refuses prices and limits that nobody can read | It hands both on to every program; each of them checks the signature again | — |
| A setting of a module that is an amount is read in minor units where it is a bare number, and in the main unit only where the value says `in the main unit` | Money is a whole number of minor units everywhere else; read the other way, a limit would be a hundred times too high | — |
| The `rates` document holds sources and margins, not live rates | Rates change too often for approval; `pricing` watches them | — |
| Going back is a new version | History stays complete and the checks run again | `CFG-052` |
| Each part checks the signatures of a release itself | A program that only stores and delivers rules cannot make one | [ADR W-0015](../adr/w-0015-cells-and-parts.md) |
| `config.PutTrial` accepts a result only from the module that owns the kind (§15); any other caller is refused | "The owner module of the kind" is a fact of the request, which a declaration cannot name | §6, §15 |
| A release is also read by the readers of the modules (`parts/rulings`), when it is checked, scheduled and started; a kind that its module could not use gives `document_unusable` | A schema cannot say everything; a module that refuses a document in force keeps the old release and stops at its next start | `CFG-001`, `CFG-040` |
| Documents are read strictly: no duplicate member, fraction, null or number above 2^53-1, ASCII member names, at most 262,144 bytes, 16 levels and 1,000 entries | A portal may be hostile, and two readers must give the same bytes | `CFG-001`, `json.rs` |
| `cutOffs` of the `calendar` names each network with the time `HH:MM` in the time zone of the institution, or with `always` for one that works at every hour of every day. From the cut-off time on, and on a day that is no business day, money leaves on the next business day. A network without an entry sends nothing, and neither does any network while there are two calendars | `W-0027` no. 15: without a cut-off time money to other banks stays refused (`CFG-100`, `MOV-006`) | Cut-off times in the registration of the connector |
| A day is without business if the country pack or any released `calendar` says so; one function (`calendar::Rest`) says it to the engine for the day of execution and to every other part for its deadlines. A day that does not exist makes the answer unknown, and nothing is done then | A document may add days and never takes one of the country away (`config.calendar`); before, the engine did not know the holidays of the country and the other parts not those of the institution | `CFG-100`, `MOV-006` |
| A kind without a schema in this module is refused; the module has schemas for `institution`, `brand`, `calendar`, `products`, `features` and `residency`, written in a small part of JSON Schema | Nothing unknown is stored; owners of the other kinds bring their schemas | `schema.rs` |
| A stored version is never changed: a change of a draft is a new version of the same release | Held by the database for every role | `CFG-002` |
| The module records signatures and moves a release only through functions of the database; every part checks the signatures itself from its own key list | A taken-over module must not make a rule | `0103_configuration_signatures.sql`, `sign.rs` |
| The signatures cover the cell, the release, the digest of its documents, the earliest time, the effect, the signer and the time of signing | A signature fits one release of one cell | `CFG-040` |
| Signatures are Ed25519 in the delivered `KeyList`; the verifier for security keys of staff takes its place behind `Trust` | `staff` is not built | `STF-030` |
| A refused release leaves the program ready with the earlier snapshot; every other failed load makes it not ready after 10 s | The earlier one stays in force | `CFG-047`, `CFG-012` |
| A draft without the base that is in force is outdated | It would replace what it has not seen | `CFG-015` |
| Repeats of `Submit`, `Activate` and `SetInstitutionStatus` are held by the entity tag and answer `WLT-0006`; `Import`, `Promote`, `Rollback` and `AnnounceMaintenance` answer the first result for one key | The tag already allows one effect | §6 |
| Going back writes every document that differs from the earlier snapshot; a document added since stays | Documents are never removed | `CFG-052` |
| That a release is `active` in `test` is stated by two persons with a signature of its own over release, digest, snapshot number and time, asked for after activation; no package leaves `test` without it, and `live` takes it as evidence only, never as a signature of a release | The seal is a hash that anybody can make again | `CFG-051`, `attest.rs` |
| Each stop of a feature has a number; clearing it needs signatures of two persons, neither of whom asked, over cell, feature, scope (the whole cell), number and time, checked by every part. A part keeps the highest number it has seen, and a row that is gone or unsigned leaves the feature off. No waiting time: the switch can never turn on what the signed documents have off | `STF-031` holds for this change too; old signatures must not clear a new stop | `CFG-044`, `switched.rs` |
| A part that starts afresh knows no earlier numbers: a whole earlier row put back with the database rules switched off is found by the record and the watch, not by that part | No part keeps numbers on disk | `CFG-049` |
| A repeat of `config.SetFeature` under its key answers what the first call answered, also after the switch has moved on | One key, one effect | §6 |
| Brand assets are PNG of 1024x1024 (logo square, monochrome, app icon) and 1024x256 (logo wide) | No document gives sizes | `CFG-082` |
| A feature restricted by level or segment is off where the fact is not known | Unknown stays unknown | `CFG-070` |
| While suspended or closing, `sign_in` and `view` stay; viewing can never be listed; without a known state only viewing is allowed | Money held can still be seen | `CFG-094`, `CFG-095` |
| A maintenance text is translated where one text key ends in each language of the institution | Texts live outside this module | `CFG-103` |
| The warning time for the calendar is 60 days | The setting is not yet read | `config.calendarWarning` |
| Values of persons stay with their owners, who hand them in through `PersonValues`; without them `config.GetEffective` for one person answers `FeatureDisabled`. A person's value counts only for a key that has a customer level and only where it is stricter. The program that runs gives the rules of movements through `Compile` | Values of persons are not stored here, and fee and limit documents belong to their owners | `CFG-020`, `CFG-110` |
| Every rule set of a release needs its silent run before `config.Submit`, also an urgent one, which this module cannot tell; only going back needs none | Unknown stays unknown; `WLT-1702` is that of [risk](risk.md) §8 | `RSK-031`, `RSK-033` |
| The differences of a newer pack stand among the findings of `config.Validate`, each value that is no longer allowed by its place; `pack_changes` gives the dates | §6 names no operation of its own for them | `CFG-062` |
| A part takes money with `Reader::limit` and `Reader::fee_ceiling`: the pack states the currency as `minor:` and its code, the institution and products state amounts in that currency, and a product states its `currency`. Another currency or country, a value that cannot be read, a level that is not used and a value that is missing are refused; a looser lower value gives way to the stricter one (`CFG-023`). Fee ceilings are those of the pack; schedules are `fees` documents of pricing-limits | No default may stand in for a value of money | `CFG-020`, `CFG-066`, `released.rs` |
| `test` and `live` are separate cells; only signed packages move between them | No edit can reach `live` without the same checks | `CFG-050` |
| `config.PutTrial` records only kinds that this module owns | The request layer admits no other module, so owners of other kinds cannot hand in a result and their versions stay drafts | §6, `CFG-031` |
| A page of `config.ListVersions` holds 50 versions unless the caller asks, at most 100 | No registry key sets it | §6 |
| A cell without its row, or one not named `test`, is treated as `live` | Unknown stays unknown | `CFG-034` |
| Tables of a pack (fees, taxes, deadlines by category) are compared only for equality | A lower level cannot show that another table is stricter | [country packs](../countries/README.md) §2 |
| A place that states `none` borrows from the home country only a bound (`max`, `min`) | A value that a country lacks is not replaced by that of another | `CFG-063` |
| An owner of a kind is asked at every check and again at activation; silence, another content hash, a fault or an empty trial leave the release unchecked | Unknown is not a pass | — |
| The documents of `fees`, `commission`, `limits` and `rates` have a schema here; pricing-limits reads them, and an adapter here carries its word to the hook, because pricing-limits may not depend on this module (cycle through `movement`) | One owner of each rule | - |
| A product names its movement types (only defined ones), channels, segments, at most one `limits` and one `fees` document by name, and `open`; what it does not name it does not allow, and without `open: true` it is closed | A reference to nothing and a default that opens are refused | `products.json`, `CFG-035` |
| A part that takes its snapshot over the wire checks every release as from the database; the evidence carries `not_before`, the preparer and the members with their authors | The check needs all that was signed and who may not sign | `wire.rs`, `CFG-047` |
| The format of a kind may leave a part open with `additionalProperties: true`; the module that owns the kind then checks this part before a release can start. `connectors` leaves manifest, settings and limits open | The settings of each connector have a schema of their own in its manifest (`CFG-115`) | — |

## 15. Kinds of documents

| Kind | Content | Owner module | Risk |
|---|---|---|---|
| `institution` | Legal data, contacts, country, pack version, suspended functions | configuration | High |
| `brand` | §5.9 | configuration | Low |
| `languages` | Languages, fallback order, calendars and formats | reach | Low |
| `calendar` | §5.11 | configuration | High |
| `levels` | Documents and limits per level | parties | High |
| `products` | Product code, currency, levels, channels, segments, movement types, references to limits and fees, open or closed | configuration | High |
| `features` | §5.8 | configuration | High |
| `limits` | Limits | pricing-limits | High |
| `fees` | Fee schedules and taxes | pricing-limits | High |
| `commission` | Commission plans | pricing-limits | High |
| `rates` | Rate sources and margins | pricing-limits | High |
| `movement_definitions` | Settings of movement types | movement | High |
| `routes` | Route rules | movement | Medium |
| `risk_rules` | Rules and thresholds | risk | High |
| `message_rules` | Message rules: event, template key, topic, channels, placeholders | messages | Medium |
| `releases` | Approved releases of the plugins: digest, languages, digest of the text pack, minimum interface version ([platform integration](../platform-integration.md) §9). The text packs come with the draft | reach | High |
| `terms` | Terms and privacy notices | consent | High |
| `connectors` | Connectors and providers with their options; no address of a credential, no credential | connectors | High |
| `settlement_agreements` | Schedules, shares, accounts | settlement | High |
| `card_products` | Kinds of cards, processor, funding, fees, default controls | cards | High |
| `loan_products` | Loan products and rules of decision | lending | High |
| `savings_products` | Goals, deposits, groups: tiers, terms, tax, day count | savings | High |
| `billers` | Own billers, fields, checks, categories | payments | Medium |
| `agent_classes` | Services, limits, deposit, territory rules per class | agents | High |
| `merchant_categories` | Categories with code, risk class, fees, forbidden and restricted ones | merchants | High |
| `offers` | Offers and campaigns with audience, condition, benefit, budget | marketplace | High |
| `islamic` | Products, wording and screening rules of the Islamic range | reach | High |
| `help` | Help articles, tree of topics, answer templates, questions of a dispute | support | Low |
| `retention` | Period, start and action for each category; never shorter than the years of `retention.*` of the country pack, a year counted as 366 days | consent | High |
| `residency` | For each class of data where it may lie, be processed and be copied, with the permit and its end ([security](../security.md) §6.4) | configuration | High |
| `reports` | Reports, their schedule, receivers and the day on which the return is owed | reporting | Medium |
| `staff_queues` | Daily checklist of each role with its points and time; deadlines stand in `ops.queueDeadlines`, and who works on a queue is a right of its role | operations | Medium |

## 16. Kinds of values in a country pack

| Group | Values |
|---|---|
| Levels | Accepted documents and limits per level |
| Agents | Limits for agents |
| Fees | Largest fees, notice periods |
| Taxes | Taxes and duties |
| Complaints | Deadlines and escalation; refund of a payment made under deception (`tricked.*`) |
| Data | Retention periods; places where data may be stored, processed and copied (`data.location`, `data.transferRule`), which bound the residency table |
| Incidents | Deadlines for the authorities |
| Wallets | Dormancy |
| Reporting | Reporting calendar |
| Identity | Identity registers, phone number format, age limits |
| Calendar | Weekend days, holidays, time zone |
| Language and money | Languages, currencies |
| Legal texts | Texts required by law |
| Lending | Loan rules |
