# Risk, Fraud and Money-Laundering Checks (`RSK`)

Before money moves, a person signs in or a member of staff does something sensitive, this module decides whether the act may go on. It compares the act with what happened before, applies rules that staff can read and change, uses an outside score and outside lists where they exist, and gives doubtful cases to a person. After a payment it searches for patterns of money laundering. Staff can see the reason for every answer. A customer learns only what to do next.

| | |
|---|---|
| Module | `risk` · prefix `RSK` · risk High |
| Runs in | Part `risk`: own identity, own database role, no key for money and no way out of the cell |
| Depends on | `parties`, `wallets` (kept amounts), `connectors` (screening, fraud monitoring), `configuration`, `watch` (stop of a person) |
| Used by | `movement`, `identity`, `onboarding`, `lending`, `agents`, `merchants`, `support`, `trust`, `operations` |
| Package and schema | `wallet/backend/modules/risk`, package `risk`, schema `risk` in `core` |
| Errors | `WLT-1700` to `WLT-1749` |

## 1. Scope

**In:** decisions before an act, the facts and signals for them, rules with trial and silent period, block, allow and watch lists, the outside fraud score, screening against sanctions and other lists, the risk rating of parties, monitoring of completed movements, alerts, cases, amounts kept at a receiver after a report, prepared reports of suspicion, the quality of rules.
**Out:** limits on amount and number, also the lower limits for new devices (`pricing-limits`); checking an approval or a PIN (`identity`); identity checks (`onboarding`); reserving and moving money (`movement`, `wallets`); texts of warnings, the emergency stop and fraud reports of customers (`trust`); complaints and disputes (`support`); sending a report to the authority (`reporting`); a machine-learning model of its own.

## 2. Data

The schema holds no personal data, so no field is marked `personal`. A person is a party ID, an account outside the institution an `xac_` reference with a keyed hash, a text an `nte_` reference in the vault, and a file a reference to the object storage. Names, dates of birth and identity numbers are read from `parties` for one screening or one open case and are not kept. Entities without a prefix in [types](../contracts/types.md) §2 have a plain UUIDv7. Retention follows the category `cases` of `consent.retention`.

### 2.1 `decision`

| Field | Type | Notes |
|---|---|---|
| `id` | UUIDv7 | Never shown to customers |
| `request_key` | UUID | Idempotency key of the asking module |
| `kind` | code | §4.1 |
| `subject_id` | ID | Movement, session, device, application, approval or staff request |
| `party_id`, `acting_for`, `role`, `channel`, `device_id`, `assurance` | | From the principal of the act |
| `facts` | object | Value of every field of §15; `unknown` where there was none |
| `versions` | list | Rule set, lists, signals and country pack used |
| `matches` | list | Every rule that matched: rule ID, mode, outcome, priority, and the allow entry that exempted it |
| `score`, `score_state` | 0–1,000 or empty; `used`, `late`, `failed`, `off` | |
| `decision` | `allow`, `challenge`, `hold`, `refuse` | |
| `challenge` | object or empty | `approval_level`, `warning`, `second_person`; what is still missing |
| `not_before` | instant or empty | Waiting time that the customer has chosen |
| `reason_code`, `customer_class` | code, §4.5 | The reason is for staff only |
| `duration_ms`, `case_id` | integer, `cas_` ID or empty | |
| `result` | `open`, `confirmed`, `false`, `unclear`, `missed` | Set later by a case, a report or a dispute |

### 2.2 `signal_entry` and `signal_bucket`

| Field | Type | Notes |
|---|---|---|
| `code`, `version` | text, integer | Definition in §16 |
| `key` | ID or keyed hash | Party, device, payee, outlet, till, member of staff, network class, or a pair named in §16 |
| `at` | instant | Time of the act (§4.3) |
| `amount`, `value` | `Money`, keyed hash | For sums; for the number of different values |
| `source` | decision ID, movement ID with state, or event ID | Unique with code and key, so a repeat adds nothing |

Entries are only added. An act is taken out by an entry with the opposite sign. A `signal_bucket` holds the count, sum and values of a closed bucket and is made in the background. The value of a window is the total of its buckets and of the entries that are not yet in a bucket, so a busy payee or outlet does not cause waiting.

### 2.3 `profile`

Facts that are not counters, kept per party, device, pair of party and payee, outlet, shop and member of staff.

| Field | Type | Notes |
|---|---|---|
| `first_seen_at`, `last_act_at` | instants | |
| `first_payment_at`, `payments` | instant, integer | Completed payments of a pair |
| `security_event`, `security_event_at` | code, instant | Latest of `new_device`, `recovery`, `pin_changed`, `phone_changed` |
| `limit_raised_at`, `staff_changed_at` | instants | Own limit raised; phone number, device, limit or block changed by staff |
| `sim_changed_at`, `sim_checked_at` | instants or empty | Given by `identity`, which asks the connector `sim_status` |
| `countries` | list | Countries of the acts of the last 90 d with the last time |
| `protection` | object | Choices of the customer given by `trust`: `stop`, `trusted_person` with amount and kinds, `first_payment` (`at_once`, `wait` with a duration, `off`); each with the hash of the evidence it came with |

### 2.4 `rule_set`

| Field | Type | Notes |
|---|---|---|
| `version`, `state`, `based_on` | integer, §3.1, integer | |
| `rules` | list | Below |
| `trial`, `silent_result` | objects | `RSK-030`, `RSK-031` |
| `prepared_by`, `approved_by`, `active_from` | staff IDs, instant | |

A rule has these parts:

| Field | Type | Notes |
|---|---|---|
| `id`, `pack` | text | For example `takeover_new_device` in the pack `takeover` |
| `runs` | `before`, `hourly`, `daily` | Before the act, or later over completed movements |
| `kinds`, `types` | lists | Kinds of decision and movement types it applies to |
| `when`, `when_unknown` | condition; `no_match`, `match` | §4.4. The default is `no_match` |
| `outcome` | object | `challenge` (with approval level or warning), `hold` (with queue), `refuse`; for later runs `alert`. `open_case` adds a case of a kind |
| `reason_code`, `priority` | code, 1–1,000 | |
| `mode` | `silent`, `active` | |
| `valid_from`, `valid_until` | instants | The end may be empty |
| `mandatory` | yes, no | Set only by the country pack |
| `owner`, `purpose` | staff ID, text | Why the rule exists; never about a person |

### 2.5 `list_entry`

| Field | Type | Notes |
|---|---|---|
| `list` | `block`, `allow`, `watch` | A watch entry changes no answer by itself. It sets the field `watched`, which rules use |
| `subject_kind`, `subject` | `party`, `account`, `device`, `outlet`, `region` | ID, region code, or the keyed hash of the normal form of the account or alias |
| `exempts`, `amount_max` | list, `Money` | Only `allow`: rules or packs, and the largest amount |
| `state` | §3.4 | |
| `reason_code`, `note_ref`, `owner`, `confirmed_by` | | Owner and confirming person are staff IDs |
| `starts_at`, `expires_at` | instants | An end is always required |

### 2.6 `screening` and `clearance`

| Field | Type | Notes |
|---|---|---|
| `subject` | party ID or `xac_` reference | |
| `cause`, `movement_id` | `registration`, `name_change`, `list_update`, `payment`, `staff` | |
| `state` | §3.3 | |
| `list_versions` | list | From the connector |
| `hits` | list | List, entry, class (§4.7), similarity, and for each attribute: agrees, contradicts, missing |
| `case_id`, `decided_at` | | |

A `clearance` remembers a false match: subject, list, entry, fingerprint of the entry, fingerprint of name and date of birth (keyed hash), reason, both staff IDs, `valid_until`.

### 2.7 `rating`

| Field | Type | Notes |
|---|---|---|
| `party_id`, `rating` | `low`, `medium`, `high`, `prohibited` | |
| `state` | §3.5 | |
| `points`, `factors` | 0–100, list | Factor, class, points, weight. The class is kept, never the value: `cash_intensive`, not the occupation |
| `set_by`, `review_at` | `calculation`, `staff`, `screening`; date | |

### 2.8 `alert`

| Field | Type | Notes |
|---|---|---|
| `rule_id`, `subject_id`, `period_start`, `period_end` | | Unique together |
| `movement_ids`, `movement_count` | list of at most 500, integer | |
| `facts`, `case_id` | object, `cas_` ID | |

### 2.9 `case`

| Field | Type | Notes |
|---|---|---|
| `id` | `cas_` ID | |
| `kind`, `queue`, `state` | §4.6, §3.2 | |
| `subject_id`, `party_ids` | ID, list | |
| `assigned_to`, `proposed_by`, `decided_by` | staff IDs | |
| `due_at`, `paused_since`, `raised_at` | instants | `raised_at`: given to the team leader |
| `evidence` | list | Kind (`decision`, `movement`, `screening`, `note`, `document`, `other`), reference, person, time. Only added |
| `links` | list | Other case and relation: `same_person`, `same_payee`, `same_device`, `follows` |
| `result`, `measures`, `note_ref` | code, list, `nte_` ID | The reasoning is a note |
| `authority_by` | instant or empty | `RSK-104` |

### 2.10 Further entities

| Entity | Content |
|---|---|
| `information_request` | Case, party, what is asked for (`identity_document`, `source_of_money`, `purpose_of_payment`, `contract_or_invoice`, `relation_to_receiver`, `other_document`), `answer_by`, state, references of files and note |
| `suspicion_report` | Case, party IDs, movement IDs, grounds as codes, note with the reasoning, `due_at`, state, `rpt_` ID given by `reporting` |
| `staff_link` | Staff ID, own party ID and party IDs of declared relations of this member of staff |
| `monitoring_run` | Rule set version, period, state, position reached, numbers |

## 3. States

### 3.1 Rule set

A rule set is a configuration document of the kind `risk_rules` and follows the life cycle of [configuration](configuration.md) §3.1. This module supplies the validator and the trial run, and adds the silent run of a version that is `checked`:

| From | To | When |
|---|---|---|
| — | `running` | `risk.StartSilentRun` for a `checked` version; it is evaluated beside the active one, without effect |
| `running` | `ready` | `risk.silentPeriod` has passed |
| `running`, `ready` | `ended` | The content changed, the version was activated or withdrawn |

The signatures for a version are refused with `WLT-1702` until its silent run is `ready`. Two cases need none: a return to earlier content (`config.Rollback`) and an urgent rule (`RSK-033`). Exactly one version is active at any time.

### 3.2 Case

```mermaid
stateDiagram-v2
  [*] --> open
  open --> assigned
  assigned --> open
  assigned --> waiting
  waiting --> assigned
  assigned --> proposed
  proposed --> assigned
  assigned --> decided
  proposed --> decided
  open --> decided
  waiting --> decided
  decided --> [*]
```

| From | To | When |
|---|---|---|
| — | `open` | A hold, an alert, an unclear screening, a report of a customer, a rating to accept, or staff |
| `open` | `assigned` | A member of staff claims it or receives it from the team leader |
| `assigned` | `open` | Given back, or not touched for `risk.claimTimeout` |
| `assigned` | `waiting` | The customer or another party was asked for information |
| `waiting` | `assigned` | The answer arrived, or the time for it has passed |
| `assigned` | `proposed` | A decision that needs a second person was prepared |
| `proposed` | `assigned` | The second person sent it back with a reason |
| `proposed` | `decided` | The second person approved |
| `assigned` | `decided` | A decision that needs one person |
| `open`, `assigned`, `waiting`, `proposed` | `decided` | The deadline of a held movement passed, or a late screening was clear |

Final: `decided`.

### 3.3 Screening

```mermaid
stateDiagram-v2
  [*] --> requested
  requested --> clear
  requested --> unclear
  unclear --> clear
  unclear --> no_match
  unclear --> match
  clear --> [*]
  no_match --> [*]
  match --> [*]
```

| From | To | When |
|---|---|---|
| — | `requested` | A cause of §2.6 |
| `requested` | `clear` | No hit, or only hits that are remembered as false or lie below `risk.screeningHoldFrom` |
| `requested` | `unclear` | A hit from that class upwards, no answer in time, or no usable list |
| `unclear` | `clear` | A late answer without such a hit |
| `unclear` | `no_match`, `match` | Staff decided: another person, or the same person |

Final: `clear`, `no_match`, `match`. A new cause makes a new screening.

### 3.4 List entry

```mermaid
stateDiagram-v2
  [*] --> proposed
  [*] --> provisional
  proposed --> active
  provisional --> active
  proposed --> ended
  provisional --> ended
  active --> ended
  ended --> [*]
```

| From | To | When |
|---|---|---|
| — | `proposed` | An allow entry was prepared; it has no effect yet |
| — | `provisional` | A block or watch entry was set by one person; it acts at once |
| `proposed`, `provisional` | `active` | A second person confirmed |
| `proposed` | `ended` | Refused, or not confirmed within 7 d |
| `provisional` | `ended` | Not confirmed within `risk.blockConfirmTime` |
| `active` | `ended` | Its end was reached, or it was removed with a reason |

Final: `ended`.

### 3.5 Rating, information request, report of suspicion

```mermaid
stateDiagram-v2
  state "Rating" as R {
    [*] --> current
    current --> awaiting_acceptance
    awaiting_acceptance --> current
  }
  state "Information request" as I {
    [*] --> asked
    asked --> answered
    asked --> closed
  }
  state "Report of suspicion" as S {
    [*] --> prepared
    prepared --> approved
    prepared --> dropped
    approved --> handed_over
  }
```

| Entity | From | To | When |
|---|---|---|---|
| Rating | `current` | `awaiting_acceptance` | The calculated or chosen rating became `high` |
| Rating | `awaiting_acceptance` | `current` | Two persons accepted it, or refused it; a refusal sets `prohibited` |
| Information request | `asked` | `answered` | The customer sent the answer |
| Information request | `asked` | `closed` | `answer_by` passed, the case was decided, or staff withdrew it |
| Report of suspicion | `prepared` | `approved` | A second person of the authorised group approved it |
| Report of suspicion | `prepared` | `dropped` | The second person did not agree; the case returns to `assigned` |
| Report of suspicion | `approved` | `handed_over` | `reporting` has taken it and given its report ID |

Final: `answered`, `closed`, `dropped`, `handed_over`. A rating has no final state.

## 4. How a decision is made

### 4.1 Kinds of decision

| Kind | Asked by, and when | Possible answers | Without an answer in time |
|---|---|---|---|
| `payment` | `movement`: as a preview for the quote, at submission, and when an incoming payment arrives | all four; incoming without `challenge` | `whenDecisionMissing` of the movement definition |
| `agent_service` | `movement` for cash and float; `agents` for a registration at the outlet, a new assistant, a moved outlet | all four | as above; for `agents` `refuse` |
| `merchant_refund` | `movement` for the type `refund` | all four | as above |
| `sign_in` | `identity`, after the credentials were checked | `allow`, `challenge`, `refuse` | `challenge` |
| `new_device` | `identity`, before a device is tied to a person | all four | `challenge` |
| `recovery` | `identity`, at the start and before the end of a recovery | all four | `hold` |
| `new_payee` | `identity`, when it prepares the approval | `allow`, `challenge`, `refuse` | `challenge` |
| `phone_change` | `identity`, when it prepares the approval | all four | `hold` |
| `limit_change` | `identity`, when it prepares the approval of a higher own limit, of the lift of an emergency stop, or of any other step to less protection | all four | `hold` |
| `card_online` | `identity`, when it prepares the approval of an online card payment | `allow`, `challenge`, `refuse` | `challenge` |
| `onboarding` | `onboarding`, `agents`, `merchants`, before an application is approved | all four | `hold` |
| `staff_action` | `operations`, before a sensitive action | all four | `refuse` |

- The last column is the setting `risk.missingAnswer`, except for movements. It can never be `allow`. A missing preview does not stop a quote.
- `challenge` means `approve+` or a named warning for payments, one more factor for `sign_in`, `new_device` and `recovery`, more proof for `onboarding`, and a new confirmation with the security key plus a reason for `staff_action`.
- A `hold` on a movement opens a case here. Every other held act waits in the queue of the asking module, whose staff read the reasons with `risk.GetDecision`.
- An outcome that a kind does not offer is replaced by the next stricter one. The same applies to a `challenge` when no person is present, for example for a scheduled payment.

### 4.2 Order

From mild to strict: `allow`, `challenge`, `hold`, `refuse`. All steps are carried out and stored, even if an early one refuses.

1. **Own protection.** An active stop of the person who acts, of a person who approved, or of the owner of the source gives `refuse` for outgoing movements, `new_payee`, `phone_change`, `card_online` and `limit_change`, except for lifting the stop itself. Movements that the institution starts (`fee`, `interest`, `reversal`, `adjustment`, `dormancy_transfer`) and the agreed repayment of a loan of this institution are not stopped. A trusted person whose condition is met gives `challenge` with `second_person`. A waiting time for first payments sets `not_before`; with `off` a first payment gets `refuse` with `NEW_PAYEES_OFF`.
2. **Block entries** give `refuse`.
3. **Rating `prohibited` or a confirmed match** gives `refuse` for outgoing and `hold` for incoming movements.
4. **Unclear screening** of the party or of this payment gives `hold`.
5. **Rules.** Every rule of the kind is evaluated. An allow entry takes out the matches of the rules it names.
6. **Result.** The strictest outcome wins. Among equal outcomes the highest priority gives the reason, the warning and the queue.
7. **Challenge already met.** If everything a `challenge` asks for has been done, then the answer is `allow`.

The fixed reasons of the steps 1 to 4 are `OWN_STOP`, `SECOND_PERSON`, `NEW_PAYEES_OFF`, `BLOCK_LIST`, `RATING_PROHIBITED`, `SCREENING_MATCH` and `SCREENING_UNCLEAR`.

### 4.3 Signals and windows

1. The time of an act is the time at which its state was stored; for an event it is the `time` of the event.
2. Time is cut into buckets: 1 min for windows up to 1 h, 15 min for windows up to 24 h, 1 day for longer ones. A day starts at midnight in the time zone of the institution.
3. The value of a window of length W at the time t is the total of the bucket that contains t and of every earlier bucket that ends after t − W. A window is therefore never shorter than W and at most one bucket longer.
4. The act under decision is included, as if it had been allowed.
5. Sums are in the currency of the institution. The asking module converts with the reference rate of the business day.
6. The number of different values is exact up to `risk.distinctMax`; above it the value stays at that number.
7. An average is the sum divided by the count of the same window. It is `unknown` below 5 acts.
8. Facts about the person, the device and the SIM belong to the person who acts. Signals about money belong to the owner of the source, which can be a company, a shop or an outlet.
9. A payment counts from the decision `allow` or `hold` on, because the entry is written with the decision. If the movement ends as `failed`, `refused`, `cancelled` or `expired`, then its event takes it out. A returned, refunded or reversed movement stays. If no event has come after 10 min, then the module asks `movement` for the state.
10. When two parties are merged, the acts of both count for the surviving party.

### 4.4 Rules

```json
{
  "id": "takeover_device_sim",
  "pack": "takeover",
  "runs": "before",
  "kinds": ["payment"],
  "when": {
    "all": [
      { "field": "first_payment", "operator": "is", "value": true },
      { "field": "device_age", "operator": "below", "value": { "threshold": "deviceAgeLong" } },
      { "field": "sim_class", "operator": "in", "value": ["under_24h", "under_3d", "under_7d"] }
    ]
  },
  "when_unknown": "no_match",
  "outcome": { "decision": "hold", "queue": "held_movements" },
  "reason_code": "TAKEOVER_DEVICE_SIM",
  "priority": 800,
  "mode": "active",
  "valid_from": "2027-01-01T00:00:00Z",
  "valid_until": null
}
```

| Kind of field | Operators |
|---|---|
| Code, ID, yes or no | `is`, `is_not`, `in`, `not_in`, `known` |
| Number, share, amount, duration | `below`, `at_most`, `at_least`, `above`, `between`, `known` |

- A value is a constant, a threshold of the pack, or a share of a key of the country pack.
- `all`, `any` and `not` join conditions, at most three levels deep.
- A condition on an `unknown` value is neither true nor false. `any` is true if one condition is true; `all` is false if one is false; otherwise the result is `unknown`, also under `not`. Only `known` always gives a clear result.

### 4.5 Answer and neutral class

| Decision | The asking module | Class | The customer reads |
|---|---|---|---|
| `allow` | goes on, not before `not_before` | `none` | Nothing |
| `challenge` | asks for what `challenge` names, then asks again; for a payment with a new quote and `WLT-0012` | `confirm` | The warning, or "Please confirm once more" |
| `hold` | keeps the act waiting; money stays reserved | `review` | "This is being checked. A message follows by the time shown" |
| `refuse` | ends the act; for a payment with `WLT-1110` | `stopped` | "This could not be done. Contact the bank and give the reference" |
| `refuse` by the customer's own stop | ends the act | `own_stop` | The text of `trust` for an active stop |

### 4.6 Kinds of case

| Kind | Opened by | Queue | Deadline | Results | Second person |
|---|---|---|---|---|---|
| `held_movement` | `hold` on a movement | `held_movements` | `risk.reviewDeadline` | `release`, `reject` | Release above `risk.releaseLimit` |
| `screening` | Unclear screening | `screening_hits` | 24 h | `no_match`, `match` | For `match` and for a remembered false match |
| `fraud` | Alert on a pattern of fraud | `aml_alerts` | 2 bd | `confirmed`, `false_alarm`, `unclear` | If a measure is taken |
| `aml` | Alert on a pattern of money laundering | `aml_alerts` | 5 bd | `no_suspicion`, `watch`, `suspicion` | For `suspicion` |
| `insider` | A rule on staff actions | `aml_alerts` | 2 bd | `confirmed`, `false_alarm`, `unclear` | Always |
| `customer_report` | `trust`, for a fraud report | `fraud_reports` | given by `trust` | `confirmed`, `not_confirmed`, `false_report`, `withdrawn` | If money is given back or a wallet stays blocked |
| `rating` | A rating became `high` | `aml_alerts` | 10 bd | `accepted`, `not_accepted` | Always |

- The deadlines without a setting of their own form `risk.caseDeadlines`. When one of them passes, the case goes to the team leader and stays open; time decides nothing except for a held movement.
- Measures that can go with a result: block entry, watch entry, new rating, restriction of the party with `party.SetStatus`, report of suspicion.
- The kinds `aml` and `insider` are restricted. They appear in the queue only for staff with the right for them.

### 4.7 Classes of a match

| Class | Rule |
|---|---|
| `exact` | The names are equal after normalising, and the date of birth or an identity or registration number is equal |
| `close` | The names are at least as similar as `risk.nameSimilarity`, and no other attribute contradicts |
| `weak` | Every other hit of the provider |

Normalising removes marks, titles, punctuation and the order of name parts, and compares each script with its transliteration. A date of birth contradicts if the years differ by more than one. A country contradicts if the entry names countries and the country of the person is not one of them. A missing attribute does not contradict.

### 4.8 A payment with a hold

```mermaid
sequenceDiagram
  participant M as movement
  participant R as risk
  participant X as Outside services
  participant S as Staff
  M->>R: Decide, preview for the quote
  R-->>M: challenge: approve+, warning remote_access
  M->>R: Screen, for another institution or country
  R->>X: ScreenPayment, at most screeningDeadline
  M->>R: Decide at submission
  R->>X: ScorePayment, at most scoreTimeout
  R->>R: facts, signals, lists, all rules
  R-->>M: hold, class review
  R->>S: case in held_movements
  S->>R: DecideCase: release
  R-->>M: risk.movementReleased
  M->>R: Decide again
  R-->>M: allow, covered by the release
```

The screening of a payment has its own time limit, because the answer comes from outside. `risk.Decide` uses the stored result and does not wait for it.

### 4.9 If this part is taken

| It could | Bound by |
|---|---|
| Answer `allow` to everything | The person's confirmation, limits, the caps of the guard and the cover do not depend on this part. A sample of its answers is computed again every night by a fresh instance (`RSK-110`) |
| Hold or refuse everything | Payments wait; the watch sees the surge within a minute and the instance is replaced |
| Lower the protection of a person | It could ignore a stop, but the guard enforces the same stop with evidence of its own |
| Change rules | Rules act only with the signatures of the release, which every instance checks |
| Learn about persons | IDs, amounts and patterns; names only for screenings, at the rate of its row in the [breach analysis](../breach-analysis.md) |
| Keep amounts or stop persons | Both are counted; above `watch.autoStopLimit` only staff can do it |

## 5. Requirements

### 5.1 Decisions

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `RSK-001` | When a module asks with `risk.Decide`, the module **MUST** answer within `risk.decisionDeadline` with exactly one of `allow`, `challenge`, `hold` and `refuse`, found in the order of §4.2. | U, L | High | WIP |
| `RSK-002` | If no answer is ready at `risk.decisionDeadline`, then the module **MUST** return `WLT-1700` at that moment and count the missing decision. It **MUST NOT** answer `allow` because of a fault; the asking module acts as §4.1 says. | F, L | High | WIP |
| `RSK-003` | The answer **MUST** contain only the decision ID, the decision, what a challenge asks for, `not_before` and the neutral class, which depends only on the decision and the customer's own stop. Reasons, values and scores **MUST** be readable only with `risk.GetDecision`. | P, S, C | High | WIP |
| `RSK-004` | Every decision **MUST** be stored before the answer is given, with all facts, every rule that matched, the versions and the time taken. If it cannot be stored, then `RSK-002` applies. | I, F | High | WIP |
| `RSK-005` | When a request key arrives again, the module **MUST** return the stored answer and count nothing twice. The same key with other content **MUST** be refused with `WLT-0007`. | P, I, F | High | WIP |
| `RSK-006` | A preview for a quote **MUST** follow the same rules as the decision. It **MUST NOT** store a decision, change a signal, open a case or call an external system. | I, P | High | WIP |
| `RSK-007` | When the approval level was reached and the named warning was answered with `goes_on` for this quote, the module **MUST** answer `allow` instead of `challenge`; if a part is missing, then the answer **MUST** name it. The answer to a warning **MUST** count only with the pass of the person's phone or the person's USSD session, which this module checks itself. | U, S, E | High | WIP |
| `RSK-008` | When a customer has an active stop, a trusted person, a waiting time or a ban for first payments, the module **MUST** apply it to every outgoing movement of this customer, in every channel and role, as §4.2 says. | I, E | High | WIP |
| `RSK-009` | A stricter protection **MUST** act within 1 s of `risk.SetProtection` without evidence. A looser one, and the end of a stop, **MUST** be refused with `WLT-1713` unless it comes with evidence of `approve+` of this person or two staff signatures over the same content, which this module checks itself. | S, U | High | WIP |

### 5.2 Facts and signals

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `RSK-010` | A decision **MUST** use only the fields of §15; a request with another field **MUST** be refused with `WLT-0002`. The module **MUST NOT** store or log a name, phone number, account number, identity number or free text, also not one that it reads for a screening. | U, S | High | WIP |
| `RSK-011` | A signal **MUST** give the count, the sum or the number of different values over windows from 1 min to 90 d, for a party, device, payee, outlet, till, member of staff or network class, exactly as §4.3 and §16 define it. | P, U | High | WIP |
| `RSK-012` | When the module answers `allow` or `hold`, the entries of the act **MUST** be written in the transaction of the decision. The state events of the movement **MUST** confirm them or take them out, and every other act **MUST** be counted from its event, each event once. | I, F | High | WIP |
| `RSK-013` | When two acts of one party or one device are decided at the same time, the second decision **MUST** include the first act, on every instance. Acts at one payee, outlet or till **MUST** be visible to decisions about other parties within 1 s. | P, I, L | High | WIP |
| `RSK-014` | After a restart, a restore, a late event or a recalculation from the events, a signal **MUST** have the value that §4.3 defines. A daily check **MUST** recalculate `risk.signalSample` signals and report every difference to staff. | P, I, F | High | WIP |
| `RSK-015` | If a fact or signal cannot be read, or the processing of events is more than `risk.signalMaxLag` behind, then its value **MUST** be `unknown` and never zero, and staff **MUST** be alerted. | F, U | High | WIP |
| `RSK-016` | What the phone reports **MUST** only be able to make a decision stricter. If a hint is missing or older than `trust.hintMaxAge`, then it **MUST** count as `unknown`. | P, S | High | WIP |

### 5.3 Rules

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `RSK-020` | A version **MUST** be refused with `WLT-1701`, naming the rule, if a rule contains an expression or script or more than three levels, uses an unknown field, operator, warning or threshold, has a value outside its bounds, can never match, refuses every act of a kind, or loosens a mandatory rule of the country pack. | U, P, S | High | WIP |
| `RSK-021` | Every rule of the kind **MUST** be evaluated, also after a match. The strictest outcome **MUST** win; among equal outcomes the highest priority gives the reason, the warning and the queue. | P, U | High | WIP |
| `RSK-022` | If a value is `unknown`, then a condition on it **MUST** be neither true nor false. The rule **MUST** match only if its other conditions decide the result or its `when_unknown` is `match`. | P, U | High | WIP |
| `RSK-023` | The same facts and versions **MUST** give the same answer in a decision, a preview, a trial and a later check, on every instance and build with the same evaluator version. | P | High | WIP |
| `RSK-024` | A silent rule **MUST** be evaluated and recorded like an active one. It **MUST NOT** change an answer, a text, a case or a signal. | P, I | High | WIP |
| `RSK-025` | The packs of §17 **MUST** be delivered as rules, each with one example that matches and one that does not, run as tests. | U | High | WIP |

### 5.4 Changing rules

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `RSK-030` | Before a version can act, a trial over the last 30 days **MUST** show for each new or changed rule the acts affected, challenged, held and refused, their value, the overlap with other rules and the confirmed fraud it would have met. With less history the reference data **MUST** be used. | I | Medium | WIP |
| `RSK-031` | A new or changed rule **MUST** run silently for `risk.silentPeriod` before it may act. Signing the release earlier **MUST** be refused with `WLT-1702`. | U, I | High | WIP |
| `RSK-032` | A version **MUST** act only as a release of `configuration` whose signers saw the trial and the silent result. Every instance **MUST** check the signatures itself, use the version within 10 s, and use one version from start to end of a decision. | I, S, F | High | WIP |
| `RSK-033` | Where two persons mark a rule as urgent and give a reason, the module **MUST** let it act without a silent period, and the rule **MUST** end by itself after at most `risk.urgentRuleLife`. | I, S | High | WIP |
| `RSK-034` | Staff **MUST** be able to return to earlier content with `config.Rollback` and two signatures, without a trial or silent run. The new version **MUST** act within 10 s; open cases stay open. | I, F | High | WIP |
| `RSK-035` | If the share of challenged, held and refused acts over 15 min exceeds `risk.surgeFactor` times the share of the last 7 days, then the module **MUST** alert staff and name the rules that cause it. | I, U | Medium | WIP |

### 5.5 Lists

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `RSK-040` | A list entry **MUST** have one subject, a reason, an owner and an end within `risk.listEntryLife`; otherwise it **MUST** be refused with `WLT-1704`. After its end it **MUST NOT** have any effect. The owner is told 7 d before. | U, I | Medium | WIP |
| `RSK-041` | While a block entry is in effect, every act of its subject and every payment to it **MUST** be refused, whatever the rules and allow entries say. | I, S | High | WIP |
| `RSK-042` | A block or watch entry of one person **MUST** act at once and **MUST** end after `risk.blockConfirmTime` unless a second person confirms it. An allow entry **MUST** act only after a second person has approved it. | I, S | High | WIP |
| `RSK-043` | An allow entry **MUST** exempt its subject only from the rules it names and up to its amount. It **MUST NOT** act against a screening, a block entry, the rating `prohibited`, a mandatory rule or a customer's own stop. | U, S | High | WIP |

### 5.6 Outside score

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `RSK-050` | Where the connector `fraud_monitoring` is active, the module **MUST** ask it for a score at submission, beside its own evaluation, for at most `risk.scoreTimeout`. If no score arrives in time, then the field `score` **MUST** be `unknown` and the decision **MUST** go on; a late score **MUST NOT** change it. | C, F, L | High | WIP |
| `RSK-051` | Every decision and every confirmed result **MUST** be reported to this connector until it accepts them, with IDs, codes and amounts only. | C, F, S | Medium | WIP |
| `RSK-052` | If an application would be refused or a customer relation ended only because of the score, then the answer **MUST** be `hold`, and a person **MUST** decide. | U, P | High | WIP |

### 5.7 Screening

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `RSK-060` | Persons and organisations **MUST** be screened before the first level is granted, after a change of name and after every update of a list. Payer and payee **MUST** be screened for every payment to or from another institution or country. | I, C | High | WIP |
| `RSK-061` | Each hit **MUST** get exactly one class of §4.7. A hit from `risk.screeningHoldFrom` upwards **MUST** make the screening `unclear`; a lower one **MUST** be kept and shown to staff. | U, C | High | WIP |
| `RSK-062` | If a screening is `unclear`, has no answer after `risk.screeningDeadline`, cannot run, or rests on a list older than `risk.screeningListMaxAge`, then the payment **MUST** be held. It **MUST NOT** go on before the screening is `clear` or `no_match`; an earlier release **MUST** be refused with `WLT-1709`. | F, S, E | High | WIP |
| `RSK-063` | When a late answer is clear and nothing else holds the payment, the module **MUST** release it without a person. | F, E | Medium | WIP |
| `RSK-064` | When a list was updated, all parties **MUST** be compared with its new and changed entries within `risk.rescreenTime`. If the run is interrupted, then it **MUST** continue and miss no party. | L, I, F | High | WIP |
| `RSK-065` | A false match **MUST** be remembered only with the approval of a second person, for one person and one list entry. It **MUST** end when the entry, the name or the date of birth changes, and after `risk.clearanceLife`. | U, S, I | High | WIP |
| `RSK-066` | When a match is confirmed, the module **MUST** record one order that sets the rating `prohibited`, sets the party to `restricted` with `party.SetStatus` and prepares a report of suspicion, and **MUST** repeat its steps until all are done; the own rating acts at once. If the match proves wrong, then two persons **MUST** be able to restore the earlier rating and state. | E, I, S | High | WIP |

### 5.8 Rating of parties

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `RSK-070` | The rating **MUST** be calculated from the classes, points, weights and limits of §18, show its parts to staff, and always be the same for the same classes. | U, P | High | WIP |
| `RSK-071` | A public function or a country in `risk.highRiskCountries` **MUST** give at least `high`, and a confirmed match **MUST** give `prohibited`, whatever the points are. | U | High | WIP |
| `RSK-072` | The rating **MUST** be calculated at registration, when a factor changes, when a case is decided and on its review date. Every change **MUST** announce `risk.partyRatingChanged`. | I, U | High | WIP |
| `RSK-073` | When a rating becomes `high`, two persons **MUST** accept it. Until then `risk.GetPartyRating` **MUST** say `awaiting_acceptance`, so that a new relation, level or product waits, while existing services go on under the rules for `high`. | I, E | High | WIP |

### 5.9 Monitoring for money laundering

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `RSK-080` | Every completed movement **MUST** be examined exactly once by each hourly and each daily rule. If a run is interrupted or missed, then it **MUST** be repeated for its own period and create the same alerts, none twice. | I, P, F | High | WIP |
| `RSK-081` | Alerts about one person **MUST** be added to the open case of the same kind; without one, a new case **MUST** be opened. | I | Medium | WIP |
| `RSK-082` | A decision on a case of the kind `aml` **MUST** contain the reasoning and the evidence; otherwise it **MUST** be refused with `WLT-1708`. The result `suspicion` **MUST** need a second person. | I, S | High | WIP |
| `RSK-083` | When a suspicion is decided, the module **MUST** prepare a report with persons, movements, grounds and reasoning for `reporting`, and **MUST** alert the authorised group at 50% and 80% of `risk.reportDeadline` until it is handed over. | I, F | High | WIP |
| `RSK-084` | A person without the right `wallet.risk.aml` **MUST NOT** be able to learn that a case of the kind `aml` or a report of suspicion exists, neither from lists, counts, errors, events, logs and answer times nor from the data of the customer. | S | High | WIP |
| `RSK-085` | A customer **MUST NOT** learn from any text, error, message or reference that monitoring, a screening, a case or a report exists. The texts **MUST** be the neutral ones of §4.5, equal to those of every other refusal. | S, E | High | WIP |
| `RSK-086` | A suspicion **MUST NOT** stop payments by itself. The authorised group **MUST** choose and record one of three ways: go on, hold each payment, restrict the party. | I, S | High | WIP |

### 5.10 Cases

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `RSK-090` | When the answer for a movement is `hold`, the module **MUST** open a case in the same transaction, with kind, queue, evidence and deadline. | I, F | High | WIP |
| `RSK-091` | If two members of staff, or a member of staff and the deadline, decide a case at the same time, then exactly one **MUST** succeed. The other **MUST** receive `WLT-0006`, and only one event **MUST** be sent. | P, I, F | High | WIP |
| `RSK-092` | A member of staff **MUST NOT** claim, propose or decide a case about themselves, about a relation, or about an act that they prepared; the attempt **MUST** be refused with `WLT-1705`. A case about themselves **MUST NOT** be visible to them. | S, I | High | WIP |
| `RSK-093` | When a held movement is released or rejected, the module **MUST** announce `risk.movementReleased` or `risk.movementRejected` in the transaction of the decision. A release above `risk.releaseLimit` **MUST** need two staff signatures, which the module checks itself (`STF-030`). | I, S | High | WIP |
| `RSK-094` | A release **MUST** cover only this movement, unchanged, and the reasons known when it was given. If a block entry, a match or a stop has been added since, then the new check **MUST** refuse or hold again. | I, S | High | WIP |
| `RSK-095` | If `risk.reviewDeadline` passes without a decision, then the held movement **MUST** be rejected, and the customer is told with the neutral text. An incoming payment held by a screening **MUST** stay held, and its case **MUST** go to the team leader. | F, E | High | WIP |
| `RSK-096` | When staff ask the customer for documents or an explanation, the request **MUST** arrive in the inbox in neutral words, and the answer **MUST** become evidence. The deadline of the case **MUST** stand still meanwhile, for at most `risk.informationTime` in total. | E, I | Medium | WIP |
| `RSK-097` | A decided case and its evidence **MUST NOT** change. New information **MUST** open a new case that is linked to the old one. | M, S | High | WIP |
| `RSK-098` | `risk.KeepAmount` **MUST** act only for an open report of `trust` that carries the confirmation of the person, and only if every condition of [trust](trust.md) §4.6 holds in the data of this module and of `movement`; otherwise `WLT-1712`. It **MUST** set a restriction of the side `amount` with an end of at most `trust.keepTime`. | S, P, I | High | WIP |
| `RSK-099` | A kept amount **MUST** be free again at its end by itself. Only two staff **MUST** be able to prolong it, with the case and a reason, and `risk.ReleaseAmount` **MUST** free it at once when the case ends without `confirmed`. | F, S, I | High | WIP |

### 5.11 Staff actions and quality of rules

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `RSK-100` | Every staff action that `operations` marks as sensitive **MUST** be decided as `staff_action` before it runs, with the signals of this member of staff. | I, S | High | WIP |
| `RSK-101` | If a member of staff opens, changes or decides something about themselves or a person in `staff_link`, then the action **MUST** be refused with the neutral text, and a case of the kind `insider` **MUST** be opened, visible only with the right `wallet.risk.insider`. | S, I | High | WIP |
| `RSK-102` | The result of every case, fraud report and dispute **MUST** be attached to each rule that matched the act. The report per rule **MUST** show hits, confirmed, false, open and missed acts, and the value saved. | I, U | Medium | WIP |
| `RSK-103` | A rule without a confirmed hit for `risk.ruleReviewAge` **MUST** be listed for review with its hits and its false hits. | U | Low | WIP |
| `RSK-104` | When a fraud is confirmed, the case **MUST** carry the time by which the authority must be told, from `incidents.fraudReportHours` of the country pack. Staff **MUST** be alerted at half of it, until `reporting` has sent the report. | I, F | High | WIP |
| `RSK-110` | Every night a freshly started instance **MUST** compute at least `risk.recheckShare` of the decisions of the day again from their stored facts and versions, chosen with the root that the watch published for midnight. Every difference **MUST** be reported to the watch as a security signal. | I, S | High | WIP |
| `RSK-111` | After a decision signed by two staff, an account confirmed as used for fraud **MUST** be entered in the register of `networks.fraudRegister` within `complaints.fraudNotifyMinutes`. An entry that proves wrong **MUST** be withdrawn within 24 h, the person **MUST** be told, and both steps **MUST** stay in the record. | I, C, S | High | WIP |
| `RSK-112` | Every score or model of an outside system **MUST** have an owner, a version and a check against the own results at least every `aml.modelReviewMonths`: hits, false alarms, change over time and difference between groups of people. Without a valid check its answer **MUST** count as no answer, and the own rules decide. | U, I, R | High | WIP |
| `RSK-113` | Every alert **MUST** have a longest handling time by its severity (`aml.alertHours`), **MUST** rise to the next level when it has passed, and **MUST NOT** be closed by time or by a model. | F, I | Medium | WIP |

## 6. Operations

| Operation | Caller | Purpose | Approval |
|---|---|---|---|
| `risk.Decide` | `system` (`movement`, `identity`, `onboarding`, `lending`, `agents`, `merchants`, `support`, `trust`, `risk`, `operations`) | Decide an act, or preview it for a quote | `none` |
| `risk.SetProtection` | `system` (`trust`) | Stop, trusted person, choice for first payments; looser only with evidence (`RSK-009`) | `none` |
| `risk.RecordWarningAnswer` | `system` (`trust`) | Answer to a warning with the pass of the person | `none` |
| `risk.KeepAmount` | `system` (`trust`) | Keep an amount at a receiver for an open report | `none` |
| `risk.ReleaseAmount` | `system` (`trust`), `staff` | Free a kept amount, `system` when the report ends; staff also prolong it | `none`; `four-eyes+reason` |
| `risk.Screen` | `system`, `staff` | Screen a party or both sides of a payment; answers `clear` or `unclear` | `none`, `permission+reason` |
| `risk.GetPartyRating` | `system`, `staff` | Rating, its state and review date | `none`, `permission` |
| `risk.SetRating` | `staff` | Raise a rating alone; accept or lower it with a second person | `permission+reason`, `four-eyes+reason` to accept or lower |
| `risk.GetDecision` | `staff` | Facts, matches and reasons of a decision | `permission` |
| `risk.OpenCase` | `system`, `staff` | Open a case for another module or by hand, with a text and files | `none`, `permission+reason` |
| `risk.ListCases`, `GetCase` | `staff` | Cases that the person may see | `permission` |
| `risk.AssignCase` | `staff` | Claim a case with the right that decides its kind; give it to somebody else as team leader | `permission` |
| `risk.ReturnCase`, `LinkCases`, `AddEvidence` | `staff` | Work on a case | `permission` |
| `risk.DecideCase` | `staff` | Propose, approve or decide, as §4.6 says | `permission+reason`, `four-eyes+reason` where §4.6 asks for a second person |
| `risk.RequestInformation`, `CloseInformationRequest` | `staff` | Ask the customer, or end the request | `permission+reason` |
| `risk.GetInformationRequest`, `AnswerInformationRequest` | `customer`, `agent`, `merchant`, `business` | Read and answer a request | `session` |
| `risk.PutListEntry` | `staff` | Block, allow and watch lists; an entry that allows waits for its confirmation | `permission+reason` |
| `risk.ConfirmListEntry` | `staff` | Confirm the entry of another person | `four-eyes+reason` |
| `risk.EndListEntry` | `staff` | End an entry | `permission+reason`, `four-eyes+reason` for a block or watch entry |
| `risk.FindListEntries` | `staff` | Search by ID or by the full account number, which is not shown back | `permission` |
| `risk.TrialRules`, `StartSilentRun`, `StopSilentRun` | `staff` | Trial, and silent run of a checked version. Each result goes to `config.PutTrial`. Drafts, signatures and activation are operations of `config` for the kind `risk_rules` | `permission` |
| `risk.GetRuleQuality` | `staff` | Report per rule | `permission` |
| `risk.ApproveSuspicionReport` | `staff` | Second approval of a report of suspicion | `four-eyes+reason` |
| `risk.GetSuspicionReport` | `staff`, `system` | Read; `reporting` takes it over and gives its report ID | `permission`, `none` |
| `risk.PutStaffLink` | `staff` | Persons related to a member of staff | `four-eyes+reason` |
| `risk.ListStaffLinks`, `ListSuspicionReports` | `staff` | Only for holders of `wallet.risk.insider` and of `wallet.risk.aml` | `permission` |
| `risk.CheckStaffLink` | `system` (`onboarding`, `agents`, `merchants`, `support`) | Whether a party is this member of staff or a declared relation, before a module lets the person decide about it (`STF-015`) | `none` |
| `risk.ReceiveListUpdate`, `ReceiveScreeningResult` | `connector` | Callbacks of the connector `screening` | `none` |

Operations for customers need the assurance level `AL1`.

## 7. Events

| Event | When | Content |
|---|---|---|
| `risk.decisionTaken` | A decision was stored | Decision ID, kind, subject ID, decision, neutral class |
| `risk.caseOpened` | A case was opened | Case ID, kind, queue, subject ID, deadline |
| `risk.caseClosed` | A case was decided | Case ID, kind, subject ID, result, queue |
| `risk.partyRatingChanged` | A rating or its state changed | Party ID, rating, state, review date |
| `risk.alertRaised` | An hourly or daily rule matched | Alert ID, pack, outlet or shop ID if there is one |
| `risk.movementReleased`, `risk.movementRejected` | A held movement was decided | Movement ID, case ID, cause: `staff`, `late_screening`, `deadline` |
| `risk.informationRequested` | The customer is asked for something | Request ID, party ID, codes of what is asked for, date |

- For the restricted kinds `aml` and `insider`, the events carry only the case ID and the queue, and only `operations` and `reporting` receive them.
- No event of this module goes to the app stream or to a receiver outside the institution. Reasons are never part of an event.

## 8. Errors

| Code | Reason | When | Customer sees |
|---|---|---|---|
| `WLT-1700` | `DECISION_NOT_AVAILABLE` | No decision within `risk.decisionDeadline` | — (the asking module acts as §4.1 says) |
| `WLT-1701` | `RULE_SET_INVALID` | A check of `RSK-020` failed; rule and condition are named | — (staff) |
| `WLT-1702` | `RULES_NOT_READY` | Trial result or silent run is missing; the earliest time is named | — (staff) |
| `WLT-1703` | `ACT_NOT_POSSIBLE` | `refuse` for an act that is not a movement | This is not possible at the moment. Contact the bank and give the reference |
| `WLT-1704` | `LIST_ENTRY_INVALID` | Subject, reason, owner or end is missing, or the end is too far ahead | — (staff) |
| `WLT-1705` | `CONFLICT_OF_INTEREST` | Own case, case of a relation, or an act prepared by the same person | — (staff) |
| `WLT-1706` | `ACT_IN_REVIEW` | `hold` for an act that is not a movement | The request is being checked. A message follows by the time shown |
| `WLT-1707` | `CASE_NOT_ASSIGNED` | The person decides a case that they have not claimed | — (staff) |
| `WLT-1708` | `REASONING_MISSING` | Reasoning or evidence that the kind needs is missing | — (staff) |
| `WLT-1709` | `SCREENING_NOT_CLEAR` | Release of a payment whose screening is not decided | — (staff) |
| `WLT-1710` | `FILE_NOT_ACCEPTED` | Wrong type, too large, or harmful content found | This file cannot be used. Allowed are PDF, JPEG and PNG up to the size shown |
| `WLT-1711` | `REQUEST_CLOSED` | An answer to a request that has ended | This request is closed. Nothing more is needed |
| `WLT-1712` | `AMOUNT_NOT_KEPT` | A condition of `RSK-098` is missing | — (the report goes on without it) |
| `WLT-1713` | `EVIDENCE_MISSING` | Less protection without valid evidence | — (a security signal) |

## 9. Settings

| Key | Default | Bounds | Set by | Change |
|---|---|---|---|---|
| `risk.decisionDeadline` | 80 ms | 20–500 ms | Institution | Live |
| `risk.missingAnswer` | §4.1 | `challenge`, `hold`, `refuse` | Institution, by kind | Four-eyes |
| `risk.scoreTimeout` | 40 ms | 10–400 ms, below `risk.decisionDeadline` | Institution | Live |
| `risk.baseAmount` | `devices.newDeviceMax` of the country pack | above 0, at most 10 times the country value | Country, Institution | Four-eyes |
| `risk.packs.<pack>.<threshold>` | §17 | §17 | Country, Institution | Four-eyes |
| `risk.silentPeriod` | 7 d | 1–30 d | Institution | Four-eyes |
| `risk.urgentRuleLife` | 72 h | 1 h–7 d | Institution | Four-eyes |
| `risk.surgeFactor` | 3 | 1.5–10 | Institution | Live |
| `risk.signalMaxLag` | 60 s | 5 s–15 min | Institution | Live |
| `risk.signalSample` | 1,000 | 100–100,000 | Installation | Live |
| `risk.distinctMax` | 1,000 | 100–10,000 | Installation | Restart |
| `risk.simStatusMaxAge` | 72 h | 1 h–30 d | Country, Institution | Four-eyes |
| `risk.listEntryLife` | block 730 d, allow 90 d, watch 365 d | 1–1,825 d; allow at most 365 d | Institution, by list | Four-eyes |
| `risk.blockConfirmTime` | 24 h | 1–72 h | Institution | Four-eyes |
| `risk.screeningDeadline` | 3 s | 500 ms–30 s | Institution | Live |
| `risk.screeningHoldFrom` | `close` | `weak`, `close` | Country, Institution | Four-eyes |
| `risk.nameSimilarity` | 85% | 70–95% | Country, Institution | Four-eyes |
| `risk.screeningListMaxAge` | 48 h | 1 h–7 d | Country, Institution | Four-eyes |
| `risk.rescreenTime` | 24 h | 1–72 h | Country, Institution | Four-eyes |
| `risk.clearanceLife` | 365 d | 30–1,095 d | Country, Institution | Four-eyes |
| `risk.ratingFactors`, `risk.ratingThresholds` | §18 | §18, not milder than the country pack | Country, Institution | Dated |
| `risk.ratingReview` | high 365 d, medium 1,095 d, low 1,825 d | 90–1,825 d | Country, Institution | Four-eyes |
| `risk.highRiskCountries` | public lists of the Financial Action Task Force at the time of the release | an institution can only add | Country, Institution | Four-eyes |
| `risk.monitoringTimes` | hourly at minute 10, daily at 02:00 | any time after the closing time | Institution | Live |
| `risk.reviewDeadline` | 8 h | 15 min–72 h | Country, Institution, by type | Four-eyes |
| `risk.caseDeadlines` | §4.6 | 1 h–30 bd | Country, Institution, by kind | Four-eyes |
| `risk.releaseLimit` | 10 times `risk.baseAmount` | 0 to 100 times `risk.baseAmount` | Country, Institution | Four-eyes |
| `risk.claimTimeout` | 60 min | 10 min–8 h | Institution | Live |
| `risk.informationTime` | 5 d | 1–30 d | Institution | Live |
| `risk.fileMax` | 10 MB | 1–25 MB | Institution | Live |
| `risk.reportDeadline` | `aml.strHours` of the country pack | 1 h up to the country value | Country, Institution | Four-eyes |
| `risk.ruleReviewAge` | 90 d | 30–365 d | Institution | Live |
| `risk.recheckShare` | 1% | 0.1–10% | Institution | Live |
| `risk.ruleSetMaxBytes` | 262,144 | up to 1,048,576 | Installation | Restart |
| `risk.ruleMaxCount` | 500 | up to 2,000 | Installation | Restart |
| `risk.ruleMaxConditions` | 64 | up to 128 | Installation | Restart |
| `risk.ruleListMax` | 100 | up to 500 | Installation | Restart |
| `risk.upkeepBatch` | 1,000 | 100–10,000 | Installation | Live |

A threshold belongs to the rule set. Changing it makes a new version that goes through §3.1. The three settings of a report (`trust.keepTime`, `trust.keepWindow`, `trust.keepPerReporter`) belong to `trust`.

## 10. Permissions

| Permission | Allows | Operations |
|---|---|---|
| `wallet.risk.view` | Read decisions with their reasons, cases that are not restricted, ratings, lists and rule quality | `risk.GetDecision`, `ListCases`, `GetCase`, `GetPartyRating`, `FindListEntries`, `GetRuleQuality` |
| `wallet.risk.decide` | Work on and decide the kinds `held_movement`, `fraud` and `customer_report` | `risk.AssignCase`, `OpenCase`, `LinkCases`, `AddEvidence`, `DecideCase`, `RequestInformation`, `CloseInformationRequest`, `KeepAmount`, `ReleaseAmount` |
| `wallet.risk.screening` | Work on screening hits; prepare or approve a match or a remembered false match | `risk.AssignCase`, `Screen`, `DecideCase` |
| `wallet.risk.aml` | See and decide the kind `aml`; prepare and approve reports of suspicion | `risk.AssignCase`, `DecideCase`, `ListSuspicionReports`, `GetSuspicionReport`, `ApproveSuspicionReport`; signs `risk.DecideCase`, `KeepAmount`, `ReleaseAmount` |
| `wallet.risk.insider` | See and decide the kind `insider`; keep the links of staff | `risk.AssignCase`, `DecideCase`, `PutStaffLink`, `ListStaffLinks` |
| `wallet.risk.open_aml` | Open a case of the kind `aml` by hand, with a reason code (W-0022, P1 15) | `risk.OpenCase` |
| `wallet.risk.open_insider` | Open a case of the kind `insider` by hand, with a reason code; it is not shown to the person it concerns nor to those who lead that person | `risk.OpenCase` |
| `wallet.risk.rating` | Accept, raise or lower a rating | `risk.SetRating` |
| `wallet.risk.lists` | Prepare or confirm list entries | `risk.PutListEntry`, `ConfirmListEntry`, `EndListEntry` |
| `wallet.risk.rules` | Prepare drafts of the kind `risk_rules`, trials and silent runs | `risk.TrialRules`, `StartSilentRun`, `StopSilentRun`; drafts of `risk_rules` |
| `wallet.risk.approve_rules` | Sign a release of this kind, an urgent rule or a return | Signs `config.Submit` and `config.Activate` for the kind `risk_rules` |
| `wallet.risk.lead` | Team leader: assign cases to others, receive cases whose deadline has passed | `risk.AssignCase`, `ReturnCase` |

## 11. App pages

The module has one page of its own. All other texts appear in the pages of the asking service with the classes of §4.5.

| Plugin / page | Purpose | Guard | Special states |
|---|---|---|---|
| `inbox` / `information_request` | Answer a request for documents or an explanation | signed in | Answered, closed, file not accepted |

**`information_request`.** From top to bottom: the subject (the payment with amount, payee and date, or "Customer relation"); the list of what is needed in plain words; the date by which the answer helps; one `FileUploader` for each document (PDF, JPEG, PNG, up to `risk.fileMax`, checked for harmful content before staff can open it); a text field of up to 1,000 characters; the action "Send". The page says "The bank needs this to finish the request" and never names a reason. After sending, a `StatusTimeline` shows received, being checked, finished. The page is marked `secure`.

**USSD:** only the note that a request is waiting, its date, and where it can be answered: in the app, at an agent or in a branch.

## 12. Portal pages

- Held movements: amount, age, time left, reasons, facts, history; release, reject, ask the customer.
- Alerts and cases: queue by kind, case detail with evidence, links, timeline, proposal and second decision.
- Screening hits: person and list entry side by side, attributes that agree or contradict, decision, remembered false matches.
- Reports of suspicion (authorised group only): text, movements, time left, state of the hand-over.
- Risk view of a party: rating with its parts, decisions, lists, review date.
- Rules: packs and thresholds, form for conditions, trial, silent comparison, activation, history, return.
- Lists: search, entries by owner and end, entries to confirm.
- Quality: report per rule, rules to review, missing decisions, difference between recalculated and stored signals, monitoring runs.
- Links of staff (restricted).

All pages: [operations portal](../ui/operations-portal.md).

## 13. Acceptance examples

The amounts use ETB and `risk.baseAmount` ETB 5,000.

| ID | Given | When | Then |
|---|---|---|---|
| `RSK-002/a` | The signal store answers after 300 ms; the definition says `whenDecisionMissing: hold` | A transfer is submitted | After 80 ms the module returns `WLT-1700`; the movement is `held`; no decision `allow` exists |
| `RSK-003/a` | One payment is held because of a new device, another because of a screening hit | The two answers are compared | Both contain `hold` and the class `review`; neither contains a reason |
| `RSK-005/a` | One submission reaches two instances with the same request key | Both ask for a decision | One decision is stored; `out_count@1h` rises by 1 |
| `RSK-006/a` | A quote is asked for 100 times without a submission | The signals and calls are read | No signal has changed, no decision is stored, no external call was made |
| `RSK-007/a` | The quote asked for `approve+` and the warning `remote_access`; `approve+` was given, the warning was not answered | The payment is submitted | `challenge`, naming only the warning |
| `RSK-009/a` | A taken-over `trust` reports the end of a stop without evidence | A payment is submitted | `WLT-1713` for the report, `refuse` with `OWN_STOP` for the payment, a signal at the watch |
| `RSK-011/a` | Payments at 10:00:30, 10:05:10 and 10:10:20; window 10 min, buckets of 1 min | The count is read at 10:10:20 and at 10:11:05 | 3, because the bucket of 10:00 ends after 10:00:20; then 2, because it ends before 10:01:05 |
| `RSK-013/a` | `takeover_new_payees` holds from the third new payee in 24 h; one was paid | Two first payments to two other payees arrive in the same millisecond on two instances | One is allowed and one is held |
| `RSK-014/a` | The process is killed after a movement was stored as `completed` | It starts again and all signals are recalculated from the events | `out_sum@24h` is equal to the stored value to the last cent |
| `RSK-015/a` | The events are 90 s behind, `risk.signalMaxLag` is 60 s | A payment to a payee with one fraud report is decided | `payee_reports@90d` is `unknown`, not 0; staff are alerted |
| `RSK-016/a` | A changed app reports `phone_call: no` and `remote_control: no` | The payment matches `takeover_device_sim` | `hold`, as without the hints |
| `RSK-020/a` | A condition is written as the text `amount > 5000 && hour < 6` | The version is checked | `WLT-1701` with the name of the rule; the version stays `draft` |
| `RSK-021/a` | Three rules match: `challenge` with priority 900, `hold` with 10, `hold` with 500 | The payment is decided | `hold` with the reason of the third rule; three matches are stored |
| `RSK-022/a` | A rule needs `score` at least 800 and `amount` at least ETB 5,000; no score arrived | A payment of ETB 9,000 is decided | The rule does not match; with `when_unknown: match` it would |
| `RSK-024/a` | A silent rule that refuses every payment | 1,000 payments are made | All are allowed; the rule has 1,000 recorded hits |
| `RSK-031/a` | A rule has run silently for 3 d of 7 d | Its activation is asked for | `WLT-1702` with the time from which it is possible |
| `RSK-034/a` | Version 12 holds 30% of all payments because of a mistake | The second of two persons signs the return to the content of version 11 at 14:05:00 | Version 13 with the content of 11 acts by 14:05:10; the held movements stay in the queue |
| `RSK-042/a` | One person blocks a device on Monday at 09:00 | Nobody confirms until Tuesday 09:00 | The entry is `ended`; the device can be used again; the owner is told |
| `RSK-043/a` | The payer has an allow entry for the pack `pressure`; the account of the payee is blocked | A payment is submitted | `refuse` with the reason `BLOCK_LIST`; the customer reads the text of `WLT-1110` |
| `RSK-050/a` | The score 910 arrives after 120 ms; `risk.scoreTimeout` is 40 ms | A payment is decided | An answer within 80 ms with `score` `unknown`; the late score is stored and changes nothing |
| `RSK-052/a` | The only match against an application is a score of 990 | The application is decided | `hold`; a person decides in the queue `identity_review` |
| `RSK-062/a` | A `close` hit on the payee; the payment is `held` | Staff release it before the hit is decided | `WLT-1709`; the payment stays `held` |
| `RSK-063/a` | The connector `screening` answers after 8 s without a hit; `risk.screeningDeadline` is 3 s | A transfer to another bank is submitted | `held` after 3 s, released without a person after 8 s, then sent |
| `RSK-065/a` | A false match of a person with an entry is remembered | The list changes the date of birth of this entry | The next screening is `unclear` again |
| `RSK-066/a` | A match is confirmed for a party with ETB 3,200 | ETB 500 arrive and ETB 100 are to be sent | The incoming payment is `held`, the outgoing one `refused` with `WLT-1110`; no text names a list |
| `RSK-070/a` | Classes: country `home`, occupation `cash_intensive`, product `cross_border`, channel `agent_assisted`, behaviour `raised`, public function `none` | The rating is calculated | 0 + 12 + 10.5 + 5 + 18 + 0 = 45.5, rounded to 46: `medium` |
| `RSK-080/a` | A daily run stops after 60%; a movement of 23:59:59.900 was stored during the run | The run is repeated and the next day runs | The alerts of the first part exist once; the movement belongs to exactly one of the two periods |
| `RSK-084/a` | A customer with an open case of the kind `aml` and one without | A member of the support staff opens both, lists cases and searches by the case ID | Both views, counts, errors and answer times are the same; the case ID gives `WLT-0004` |
| `RSK-091/a` | A case in `assigned` whose deadline passes at 17:00:00.000 | "Release" is pressed at that moment, in 10,000 runs | Each run has one result and one event; the losing side is refused or has no effect |
| `RSK-092/a` | The sister of an analyst is in `staff_link` | The analyst claims the case about her | `WLT-1705`; the case stays `open` |
| `RSK-094/a` | ETB 60,000 were held and released by two persons at 10:00:00 | The account of the payee is blocked at 10:00:01, before the new check | The new check answers `refuse`; the money is free again |
| `RSK-095/a` | A payment is held at 09:00 with `risk.reviewDeadline` 8 h | Nobody decides until 17:00 | `risk.movementRejected` with the cause `deadline`; the movement is `refused`; the message is neutral |
| `RSK-098/a` | A report names a payment of ETB 3,000 to a shop | `risk.KeepAmount` is asked | `WLT-1712`; nothing is kept; the case goes on |
| `RSK-110/a` | An intruder answers `allow` to every payment since 09:00 | The nightly check computes 1% of the decisions again | At least one `hold` differs with a probability above 99% when 500 answers were changed; the watch opens a finding |
| `RSK-101/a` | A member of staff is also a customer | This person opens the own customer record | Refused with the neutral text; a case `insider` exists; neither this person nor the own team can see it |
| `RSK-112/a` | The check of the outside score is 13 months old, the pack allows 12 | A payment is judged | The score is left out, the own rules decide, the owner is alerted |

## 14. Decisions taken here

| Decision | Reason | How to change it |
|---|---|---|
| What is known of a merged party is added to the one that stays and is not removed from the other | History is never deleted, and nobody loses a sign by a merger | §19 |
| A program without a base amount knows no threshold of money, and one outside its bounds keeps the earlier release in force | A rule that names an unknown threshold is refused, never guessed | `risk.baseAmount` |
| The severity of an alert is that of its case: `fraud`, `insider` and every person rated `high` or not rated at all count as high, the rest of `aml` as medium; the earlier of this time and the deadline of the kind holds. An alert that joins an open case may make its deadline earlier, nothing makes it later | `RSK-113` names no scale; the stricter reading | A field for the severity in the rules |
| The program of `risk` reads the newest release every 4 s and checks both signatures against the lines `staff` of the file `trust` in its folder of keys; a missing or unreadable file trusts nobody | `RSK-032`; a key that two persons share is refused | Settings of the installation |
| `operations` asks `risk.Decide` as itself, only for the kind `staff_action`; no other module asks that kind, and `operations` calls nothing else without a pass | §4.1 names it as the caller; `risk.Decide` is for `system`, so no pass is handed on | Decision record |
| The asking module gets no reason, only a decision and a neutral class | A reason in a text, a log or a movement would warn the person concerned | Decision record |
| All rules are evaluated, also after a refusal | The trial, the quality report and the staff need the whole picture; the cost is small | — |
| Windows consist of whole buckets | The value is exact, cheap to read and can be recalculated from the events | New version of the signals |
| Money thresholds are multiples of one base amount | One value fits the packs to a currency and a country | `risk.baseAmount` |
| Rule sets use the one life cycle of `configuration`; only the silent run is added here | One way of signing and returning for every rule | [ADR W-0008](../adr/w-0008-structured-rules.md) |
| An act counts from the decision, not from the state of the movement | Two parts share no transaction; without this, two payments at the same moment would not see each other | `RSK-012` |
| Rules cannot be written as text or script | They can be checked, explained and compared | [ADR W-0008](../adr/w-0008-structured-rules.md) |
| `identity` asks for new payees, changed numbers, higher limits and online card payments | It prepares every approval without money, and the services concerned do not call this module | Module map |
| `identity` gives the time of the last SIM change | It knows the phone number; this module does not | — |
| A held act that is not a movement stays in the queue of the asking module | Otherwise two teams would decide the same act | — |
| A release leads to a new check, not directly to the payment | The world can have changed while the case was open | — |
| A suspicion does not stop payments automatically | A sudden stop can warn the person; the authorised group decides | `RSK-086` |
| Closing a relation is not stopped by an open restricted case | A refusal would reveal the case; data stay as long as the category `cases` asks | — |
| No machine-learning model in the module | An outside score is one field among others and never decides alone about a customer relation | Decision record |
| A movement that is asked again with another amount or payee for a signal is refused with `WLT-0002` | A small first ask must not hide a large one | — |
| Acts of one party, device and owner of money are decided one after the other by a lock in the database | `RSK-013` on every instance | — |
| Evidence for less protection covers the key and the request, and counts once | An old stop-lift must not be played again | — |
| Only a fresh `yes` of a phone hint is a fact; `no` is `unknown` | `RSK-016`: a changed app can only make a decision stricter | — |
| While events are behind, every signal and every fact from events is `unknown` | `RSK-015` | — |
| An account on a list is matched through the account number behind the payee, which the module is given | `risk.Decide` carries no account number (`RSK-010`) | Interface change |
| A rule set has at most 256 KiB and 500 rules, a rule at most 64 conditions, a list 100 values | A limit of work; to move into the registry of limits (`LIM-001`) | Registry |
| A record writes a signal `out_sum@24h` as `out_sum.24h` and groups digits with `_` | A code takes no `@` and no long run of digits | — |
| A rule "refuses every act of a kind" if it names no type and its condition holds for every value that its tests tell apart; one with more than 10,000 such combinations is taken as one that does | A check that can be computed and sees the rule itself | — |
| Without an adopted release there is no decision (`WLT-1700`); rules enter only as a release with two signatures that each instance checks | Settings can never carry rules | — |
| A payment to an external account or another country needs a clear screening of this movement and payee; a script without a transliteration counts as alike; every known list must be fresh and searched in its current version | `RSK-062`: what cannot be compared is never clean | — |
| Cases of kind `aml` and `insider` are in no list and are not read, returned or linked; they are opened by hand only with the rights of their own | Listing and reading carry no right of those kinds; deny | Permissions of the operations |
| A member of staff opens a case `aml` about a party and `insider` about a member of staff only, and not as a leader of that member; who leads whom must be known | `RSK-092`, W-0022 P1 15 | Say how else such a case names whom it concerns |
| `risk.OpenCase` opens a fraud case or a customer report only; a report of a customer needs the deadline of `trust` | Every other kind is opened by what it is about or needs a right the operation cannot read | — |
| Text and files of a case are kept by ports that refuse until the vault and file store are joined | No personal content lies in this schema | — |
| An amount is kept only where the parts answer who reported, who holds the wallet and what was restricted; none is joined yet, so every report is refused (`WLT-1712`) | Unknown is never a yes | `trust`, `movement`, `party` |
| "First payment" counts the movements the module has taken in | It has no other record | History from `movement` |
| A request for information is closed when its case is decided; the person asked must be a party of the case | — | — |
| `risk.GetSuspicionReport` answers staff only; no module reads or takes over a report, so none is handed over | Which module may is not decided | Decision on the callers |
| `risk.GetPartyRating` never shows the factor of behaviour, and its points leave it out | It tells of cases of money laundering, and the operation cannot read `wallet.risk.aml` | Permissions of the operation |
| A public function `former` counts as one; a person raises a rating alone, and whoever raised it takes no part in accepting or lowering it | The stricter reading of `RSK-071` and `risk.SetRating` | — |
| A rule that watches completed movements uses signals of the owner of money only; a movement belongs to the period in which it was taken in | Any other field would never be known; a late event is examined once | New fields |
| A report that the second person does not approve leaves the decided case and opens a linked one for its preparer | A decided case stays (`RSK-097`) | — |
| A trial with less than 30 days of history uses the reference data and is refused without them | `RSK-030` | — |
| A held movement is released without a person only where `SCREENING_UNCLEAR` is the one reason of the case and of the latest hold, and no rule matched | `RSK-063`: whatever else holds it needs its person | — |
| Every prolongation of a kept amount is an added row with end, case, reason and two persons, neither of them concerned with the reporter or the holder of the wallet; the end grows only with the row of the same transaction | `RSK-099`; history is never changed | — |
| `risk.ReturnCase` and `risk.LinkCases` ask what claiming asks: the right of the kind, no relation and no preparer; linking carries no right of screening, so such a case is not linked | The stricter reading of `RSK-092` | Permissions of the operations |
| The decision `match` needs a note, and the report of suspicion of a match carries it | `RSK-066` asks for the report, `RSK-083` for its reasoning | — |
| A match that is lifted before the party is restricted restricts nothing | It proved wrong | — |
| A preview keeps nothing under its key, but is refused under a key that stands for other content | `types.md` §3: one key is one intention | — |
| A key that was answered with "no decision" may be asked again: nothing of the missing decision is kept, and a decision that was stored after all is the first answer of the key | `RSK-005`; a fault is never read as a yes | — |
| A rule "refuses every act of a kind" also if it names types, and if its condition holds when only the kind is known | A type is a kind of act of its own; unknown facts must not refuse everything | — |
| The amount and the parties of a held movement come from the stored decision; without a readable amount or `risk.releaseLimit` two persons release it; the lower of the limit at the hold and now counts | `RSK-093` in the database | — |
| A release covers the reasons known when the movement was held, never an unclear screening | `RSK-094` | — |
| The delivered packs hold the rules that the fields and signals can express; a rule that compares two signals or needs a signal without a source is not delivered yet | Nothing is guessed | New operators and signal sources |
| `staff_action` about a linked party is refused with the reason of an own stop, and one case `insider` about the member of staff is open at a time; `operations` reports an attempt to open such a record the same way | `RSK-101`: the text tells nothing | — |
| The report per rule counts acts, not decisions. `missed`: confirmed acts of the kinds in which the rule hits, that it did not match. Value saved: confirmed acts it held or refused. Results of disputes are not attached yet | `RSK-102`; disputes belong to another module | Its event |
| The report per rule reads the acts of the last 365 days | The report stays bounded as volumes grow | A setting for the period |
| The recheck recomputes the rules on the stored facts: matched rules must be the stored ones and a hold or refusal of them must stand; a decision of another rule version is reported; challenges, lists and protections are not recomputed; the watch is told through the port `decisions_differ` | A challenge that was met ends in `allow`; what is not recomputed is not claimed | — |
| A confirmed case `fraud` or `customer_report` gets its report time; without `incidents.fraudReportHours` it is due at once. `reporting` ends the alert with `fraud_report_sent`, naming the case, because its events name no case | Unknown is never later | An event of `reporting` that names the case |
| The information request has no file upload and names no payment amount | Upload needs a function of the platform | Build the element from the platform's widget and test it on a device |
| An entry that blocks an account names the institution where it is to go to the register of reported accounts. The signature of the second person starts the time, and the end of the entry by two persons takes the report back; an entry that runs out takes nothing back (`RSK-111`) | One decision for both, so none is forgotten. A block that has run out was not wrong | A decision of its own for the register |
| Until the register needs it no more, the full number stands sealed beside the entry; after that only the keyed hash stays. An attempt counts before it is made, and a report that may have arrived is withdrawn only after its answer | A connector needs the number at every attempt, and a lost answer is not a "no" | Keep the number in the vault of `parties` |
| A report that was taken back rings an alarm, and staff tell the person | The account is mostly kept by another institution, which alone knows the person | A notice, where the account is one of this institution |

## 15. Fields

"Own" means that the module knows the value from its signals, its profiles and events. B is `risk.baseAmount`.

| Field | Values | Given by | Meaning |
|---|---|---|---|
| `kind`, `type`, `role`, `channel`, `assurance` | codes | asking module | `assurance` is the level of the device, `AL1` to `AL3` |
| `started_by` | `person`, `schedule`, `mandate`, `institution` | asking module | Whether a person is present |
| `amount` | amount | asking module | In the currency of the institution |
| `source_kind`, `destination_kind`, `destination_country` | codes | asking module | Endpoints of [movement](movement.md) §2.3 |
| `approval_level`, `warning_answers` | code, list | asking module, `trust` | Reached and confirmed for this quote |
| `action`, `limit_share` | permission, share | `operations` | Staff action; amount as a share of the person's own limit |
| `party_age`, `last_act_age` | durations | own | Since registration; since the last act of the person |
| `party_level`, `party_rating`, `watched` | codes, yes or no | own | |
| `security_event`, `security_event_age` | §2.3, duration | own | The latest one |
| `limit_raise_age`, `staff_change_age` | durations | own | Since the own limit was raised; since staff changed phone number, device, limit or block |
| `amount_ratio` | number | own | Amount divided by the average outgoing payment of 90 d |
| `first_payment`, `payee_known`, `payee_payments` | yes or no, duration, count | own | Completed payments of this party to this payee |
| `payee_added_age`, `payee_told_age` | durations | own | Since the payee was saved; since the customer answered a warning with "Someone told me to do this" |
| `payee_check` | `match`, `close`, `no_match`, `not_done` | asking module | Result of the name check |
| `related`, `shop_age` | yes or no, duration | own | The two sides are linked by a relation; since the shop was registered |
| `device_age`, `session_age` | durations | own, asking module | Since the device was tied to this person |
| `sim_class` | `under_24h`, `under_3d`, `under_7d`, `under_30d`, `older`, `unknown` | `identity`, kept here | Time since the last SIM change; `unknown` if not checked within `risk.simStatusMaxAge` |
| `phone_call`, `remote_control`, `screen_shared`, `covered`, `system_outdated` | `yes`, `no`, `unknown` | the phone | Hints, [trust](trust.md) §15 |
| `payee_in_age` | duration | own | Since the last payment from this payee to this person |
| `network_class` | `home_operator`, `other_operator`, `fixed_line`, `hosting`, `anonymiser`, `unknown` | asking module | Class only; the address is not passed on |
| `country`, `region`, `country_change_age` | codes, duration | asking module, own | Place, never more exact than the region; since the last act from another country |
| `outlet_distance` | metres | `agents` | Between the act and the registered place of the outlet, after deducting the accuracy |
| `score` | 0–1,000 | `fraud_monitoring` | |
| `<signal>@<window>` | §16 | own | For example `out_sum@24h` |
| `returned_pairs`, `chain_amount` | count, amount | own, only in daily rules | §17.5 |

## 16. Signals

| Signal | Measure | Per | Counts | Windows |
|---|---|---|---|---|
| `out_count`, `out_sum` | count, sum | party | Payments to others and cash-outs | 10 min, 1 h, 24 h, 7 d, 90 d |
| `out_new_payees` | different payees | party | First payments to a payee | 24 h, 7 d |
| `in_count`, `in_sum` | count, sum | party | Completed payments from others and cash-ins | 1 h, 24 h, 7 d |
| `in_payers` | different payers | party | Completed payments from others | 24 h, 7 d |
| `payee_reports` | different parties | payee | Fraud reports that name this payee, without those decided as false | 90 d |
| `near_approval_count` | count | party and payee | Payments between 90% and 100% of `authentication.secondFactorAbove` | 1 h |
| `cash_count`, `cash_sum` | count, sum | party | Cash-ins and cash-outs, each below the reporting threshold | 24 h, 7 d |
| `cash_near_count` | count | party | Cash movements just below the reporting threshold (§17.4) | 7 d |
| `cash_outlets` | different outlets | party | Cash-ins | 24 h |
| `sign_in_failures` | count | party, device | Failed sign-ins | 1 h, 24 h |
| `device_parties` | different parties | device | Sign-ins and registrations | 24 h, 90 d |
| `device_applications` | count | device | Applications | 24 h, 30 d |
| `address_applications` | count | keyed hash of the postal address | Applications | 30 d |
| `image_applications` | count | fingerprint of the document image | Applications | 90 d |
| `network_applications` | count | network class and region | Applications | 1 h |
| `failed_codes` | count | outlet, assistant | Wrong codes and PINs of customers | 1 h, 24 h |
| `outlet_deposits` | count | outlet and customer | Cash-ins | 1 h |
| `outlet_pairs` | count | outlet | A cash-in followed within 60 min by a cash-out of the same customer, difference at most 5% | 24 h |
| `outlet_related` | count | outlet | Cash services for persons linked with the agent | 24 h |
| `outlet_registrations`, `outlet_unused` | count | outlet | Customers registered there; those without an act of their own 14 d later | 30 d |
| `sale_sum`, `refund_count`, `refund_sum` | sum, count, sum | till, merchant | Completed payments and refunds | 24 h, 7 d, 30 d |
| `refund_same_wallet` | count | merchant and wallet | Refunds to this wallet | 7 d |
| `sale_related_sum` | sum | merchant | Payments from linked persons and from devices of the merchant | 30 d |
| `staff_opens` | different customers | member of staff | Customers opened | 1 h, 24 h |
| `staff_opens_without_item` | different customers | member of staff | Opened without an item of a queue, a call or a visit | 24 h |
| `staff_near_limit` | count | member of staff | Adjustments and releases between 90% and 100% of the own limit | 30 d |

## 17. Delivered rule packs

- The threshold `x` of the pack `p` is the setting `risk.packs.p.x`. It is written as: name, default (bounds). B is `risk.baseAmount`.
- A number without a name is part of the rule and changes only with a new version of the rule.
- The reason code of a delivered rule is its name in capitals. The kind of the case follows "alert".
- A rule with a `challenge` applies only to acts started by a person.

### 17.1 `takeover`: somebody else uses the account

| Rule | Matches when | Thresholds | Outcome |
|---|---|---|---|
| `takeover_new_device` | Payment to others; `device_age` below `deviceAge`; `amount` at least `deviceAmount` | `deviceAge` 24 h (1–168 h); `deviceAmount` 0.5 B (0–5 B) | `challenge`: `approve+` |
| `takeover_device_sim` | First payment to a payee; `device_age` below `deviceAgeLong`; SIM changed less than 7 d ago | `deviceAgeLong` 72 h (24 h–30 d) | `hold` |
| `takeover_after_recovery` | `security_event` is `recovery` or `phone_changed`, younger than `recoveryAge`; `out_sum@24h` at least `recoverySum` | `recoveryAge` 72 h (24 h–30 d); `recoverySum` 2 B (0–10 B) | `hold` |
| `takeover_new_payees` | `security_event` younger than `recoveryAge`; `out_new_payees@24h` at least `newPayees` | `newPayees` 3 (2–10) | `hold` |
| `takeover_sim_change` | `new_device`, `recovery`, `phone_change`, or `sign_in` on USSD; `sim_class` is `simClass` or more recent | `simClass` `under_3d` (a class that covers `sim.coolingHours`) | `hold`; at `sign_in` therefore `refuse` |
| `takeover_sim_unknown` | The same kinds; `sim_class` is `unknown` and `sim.swapCheckRequired` is true | — | `challenge` |
| `takeover_country_change` | `country_change_age` below `travelTime` | `travelTime` 2 h (30 min–24 h) | `challenge`: `approve+` |
| `takeover_failed_sign_ins` | `sign_in` from a device that is new for the person; `sign_in_failures@1h` at least `failures` | `failures` 5 (3–20) | `challenge` |
| `takeover_hidden_network` | Payment to others; `network_class` is `anonymiser` or `hosting`; `device_age` below `deviceAgeLong` | — | `challenge`: `approve+` |
| `takeover_less_protection` | `limit_change`; `security_event` younger than `recoveryAge` | — | `hold` |

### 17.2 `pressure`: a fraudster directs the customer

The names of the warnings are those of [trust](trust.md) §16.

| Rule | Matches when | Thresholds | Outcome |
|---|---|---|---|
| `pressure_call` | First payment to a payee; `phone_call` is `yes`; `amount` at least `callAmount` | `callAmount` 0.5 B (0–5 B) | `challenge`: `fake_bank_employee` |
| `pressure_safe_account` | First payment to a payee; `limit_raise_age` below `raiseAge`; `amount_ratio` at least 3 | `raiseAge` 24 h (1–72 h) | `challenge`: `fake_police` |
| `pressure_unusual_amount` | First payment to a payee; `amount_ratio` at least `usualRatio`; `amount` at least `unusualAmount` | `usualRatio` 5 (2–50); `unusualAmount` 1 B (0–10 B) | `challenge`: `investment` |
| `pressure_sudden_payee` | First payment to a person; `payee_added_age` below `payeeAge`; `amount_ratio` at least `suddenRatio` | `payeeAge` 30 min (5 min–24 h); `suddenRatio` 3 (2–20) | `challenge`: `family_emergency` |
| `pressure_series` | `out_new_payees@24h` at least `seriesPayees` | `seriesPayees` 3 (2–10) | `challenge`: `job_or_prize` |
| `pressure_abroad` | First payment to a person abroad; `amount` at least `abroadAmount` | `abroadAmount` 1 B (0–10 B) | `challenge`: `romance` |
| `pressure_new_shop` | First payment to a shop through a link; `shop_age` below `shopAge` | `shopAge` 30 d (1–180 d) | `challenge`: `marketplace_goods` |
| `pressure_remote` | Payment to others; `remote_control` or `screen_shared` is `yes` | — | `challenge`: `remote_access` |
| `pressure_remote_large` | As before; first payment to a payee; `amount` at least `remoteAmount` | `remoteAmount` 1 B (0–10 B) | `hold` |
| `pressure_wrong_transfer` | First payment to a payee; `payee_in_age` below `returnTime` | `returnTime` 72 h (24–168 h) | `challenge`: `wrong_transfer` |
| `pressure_reported_payee` | `payee_reports@90d` at least `reports` | `reports` 1 (1–5) | `hold` |
| `pressure_told` | `payee_told_age` below `toldTime` | `toldTime` 24 h (1–168 h) | `hold` |

### 17.3 `mule`: an account passes on the money of others

| Rule | Matches when | Thresholds | Outcome |
|---|---|---|---|
| `mule_fast_out` | Outgoing payment or cash-out; `in_payers@24h` at least `payers`; `out_sum@24h` at least `outShare` of `in_sum@24h` | `payers` 8 (3–50); `outShare` 80% (50–100%) | `hold` |
| `mule_new_party` | `party_age` below `newAge`; `in_sum@24h` at least `newSum` | `newAge` 30 d (7–180 d); `newSum` 5 B (1–50 B) | alert `aml`, hourly |
| `mule_collector` | No merchant, agent or company; `in_payers@7d` at least `weekPayers` | `weekPayers` 30 (10–500) | alert `aml`, daily |
| `mule_shared_device` | `device_parties@90d` at least `deviceParties`; not a device of an outlet | `deviceParties` 4 (3–20) | alert `aml`, daily |

### 17.4 `splitting`: amounts kept below a threshold

T is `aml.cashReportThresholdPerson`, for organisations `aml.cashReportThresholdBusiness`. The first three rules are mandatory.

| Rule | Matches when | Thresholds | Outcome |
|---|---|---|---|
| `splitting_day` | `cash_count@24h` at least `dayCount`; `cash_sum@24h` at least T | `dayCount` 3 (2–10) | alert `aml`, hourly |
| `splitting_week` | `cash_near_count@7d` at least `weekCount`, counting amounts from `bandShare` of T up to T | `weekCount` 3 (2–20); `bandShare` 70% (50–95%) | alert `aml`, daily |
| `splitting_outlets` | `cash_outlets@24h` at least `outlets`; `cash_sum@24h` at least `outletsShare` of T | `outlets` 3 (2–10); `outletsShare` 50% (10–100%) | alert `aml`, hourly |
| `splitting_approval` | `near_approval_count@1h` at least `repeatCount`; the amount of the country pack is above 0 | `repeatCount` 3 (2–10) | `challenge`: `approve+` |

### 17.5 `circle`: money goes round

`returned_pairs` counts how often in 7 d money sent to a person came back from this person within 24 h, at least `backShare` of it. `chain_amount` is the first amount of a chain of 3 or 4 movements that starts and ends with the same person within 24 h, each at least `backShare` of the first.

| Rule | Matches when | Thresholds | Outcome |
|---|---|---|---|
| `circle_pair` | `returned_pairs` at least `pairCount` | `pairCount` 3 (2–20); `backShare` 80% (50–100%) | alert `aml`, daily |
| `circle_chain` | `chain_amount` at least `chainAmount` | `chainAmount` 1 B (0.2–20 B) | alert `aml`, daily |

### 17.6 `outlet`: abuse by agents

| Rule | Matches when | Thresholds | Outcome |
|---|---|---|---|
| `outlet_split_deposits` | `outlet_deposits@1h` at least `deposits` | `deposits` 3 (2–10) | alert `fraud`, hourly |
| `outlet_unused_customers` | `outlet_registrations@30d` at least `registrations`; `outlet_unused@30d` at least `unusedShare` of them | `registrations` 10 (5–200); `unusedShare` 50% (20–90%) | alert `fraud`, daily |
| `outlet_cash_pairs` | `outlet_pairs@24h` at least `pairs` | `pairs` 5 (2–50) | alert `fraud`, hourly |
| `outlet_far_away` | `outlet_distance` above `distance` | `distance` 1,000 m (100–20,000 m) | `refuse`; mandatory where `agents.locationBound` is true |
| `outlet_wrong_codes` | Cash-out; `failed_codes@1h` of the outlet at least `failedCodes` | `failedCodes` 5 (3–20) | `refuse` |
| `outlet_own_circle` | `outlet_related@24h` at least `relatedCount` | `relatedCount` 3 (1–20) | alert `fraud`, hourly |

### 17.7 `shop`: abuse by merchants

| Rule | Matches when | Thresholds | Outcome |
|---|---|---|---|
| `shop_own_payments` | `sale_related_sum@30d` at least `relatedSum` | `relatedSum` 2 B (0.5–50 B) | alert `fraud`, daily |
| `shop_refund_share` | Refund; `refund_count@7d` at least 5; `refund_sum@7d` at least `refundShare` of `sale_sum@7d` | `refundShare` 20% (5–80%) | `hold` |
| `shop_refund_same_wallet` | Refund; `refund_same_wallet@7d` at least `sameWallet` | `sameWallet` 3 (2–20) | `challenge`: `approve+` |
| `shop_sudden_volume` | `sale_sum@24h` at least `volumeFactor` times the average day of `sale_sum@30d`, and at least 10 B | `volumeFactor` 5 (2–50) | alert `fraud`, hourly |
| `shop_new_volume` | `shop_age` below 30 d; `sale_sum@24h` at least `newShopSum` | `newShopSum` 20 B (2–200 B) | alert `fraud`, hourly |

### 17.8 `insider`: abuse by staff

| Rule | Matches when | Thresholds | Outcome |
|---|---|---|---|
| `insider_own_data` | The customer is the member of staff or is in `staff_link`; mandatory | — | `refuse`, and a case `insider` |
| `insider_many_customers` | `staff_opens@1h` at least `opensHour`, or `staff_opens@24h` at least `opensDay` | `opensHour` 40 (10–300); `opensDay` 200 (50–2,000) | `challenge`, and a case `insider` |
| `insider_without_item` | `staff_opens_without_item@24h` at least `withoutItem` | `withoutItem` 10 (3–100) | alert `insider`, hourly |
| `insider_near_limit` | `limit_share` from 90% to 100%; `staff_near_limit@30d` at least `nearLimit` | `nearLimit` 3 (2–20) | `hold`: a second person of another team |
| `insider_change_then_payment` | Payment of the customer; `staff_change_age` below 24 h; `amount` at least `changedAmount` | `changedAmount` 2 B (0–20 B) | `hold`, and a case `insider` |

### 17.9 `farm`: many identities made by one hand

| Rule | Matches when | Thresholds | Outcome |
|---|---|---|---|
| `farm_device` | Application; `device_applications@30d` at least `deviceCount`; not a device of an outlet | `deviceCount` 3 (2–20) | `hold` |
| `farm_address` | Application; `address_applications@30d` at least `addressCount` | `addressCount` 8 (3–100) | `hold` |
| `farm_image` | Application; `image_applications@90d` at least 2 | — | `hold` |
| `farm_network` | Application; `network_applications@1h` at least `networkCount`; class `hosting` or `anonymiser` | `networkCount` 20 (5–1,000) | `hold` |

### 17.10 `dormant`: a quiet account wakes up

| Rule | Matches when | Thresholds | Outcome |
|---|---|---|---|
| `dormant_payment` | `last_act_age` above `quietTime`; outgoing `amount` at least `dormantAmount` | `quietTime` 180 d (30–730 d); `dormantAmount` 0.5 B (0–10 B) | `challenge`: `approve+` |
| `dormant_new_device` | As before; `device_age` below 7 d | — | `hold` |
| `dormant_inflow` | `last_act_age` was above `quietTime`; `in_sum@7d` at least `inflowSum`; `out_sum@7d` at least 80% of it | `inflowSum` 5 B (1–50 B) | alert `aml`, daily |

## 18. Factors of the rating

The points of each factor are multiplied by its weight and added, then rounded once to whole points, half to even. The weights add up to 100%. Below 25 points the rating is `low`, from 25 `medium` (bounds 10–50), from 50 `high` (bounds 30–80, above `medium`).

| Factor | Weight | Classes with points | Known from |
|---|---|---|---|
| `country` | 20% | `home` 0, `other` 30, `raised` 60, `high_risk` 100, `unknown` 60 | Country of residence, `parties` |
| `occupation` | 15% | `employed` 10, `no_income` 20, `self_employed` 40, `cash_intensive` 80, `unknown` 60 | Class given by `onboarding` |
| `product` | 15% | `wallet` 10, `savings_or_loan` 20, `agent_or_merchant` 60, `company` 60, `cross_border` 70 | Highest class in use |
| `channel` | 10% | `branch` 10, `app` 20, `agent_assisted` 50, `ussd` 60 | Channel of the registration |
| `behaviour` | 30% | `usual` 10, `watch` 40, `raised` 60, `suspicion` 100 | Results of cases in the last 365 d |
| `public_function` | 10% | `none` 0, `former` 70, `present_or_related` 100, `unknown` 50 | Answer in the registration and lists |

## 19. Events used

| Event | Used for |
|---|---|
| `movement.completed`, `movement.received`, `movement.linked` | Monitoring runs, results of decisions |
| `identity.signedIn`, `identity.signInFailed`, `identity.deviceRegistered`, `identity.deviceRemoved`, `identity.pinChanged`, `identity.recoveryCompleted` | Device age, security events, failed sign-ins, shared devices |
| `party.changed`, `party.phoneChanged`, `party.levelChanged`, `party.relationAdded`, `party.relationEnded` | New screening after a change of name, security events, level, relations |
| `party.merged`, `party.erased` | Join the signals of two parties; remove profile, rating and signals of an erased one |
| `onboarding.started`, `onboarding.levelReached` | Applications per device, address and image; first rating |
| `transfer.payeeAdded`, `pricing.ownLimitChanged` | Age of a payee, raised limits |
| `trust.fraudReported`, `trust.fraudReportDecided`, `trust.warningShown` | Reports per payee, results of decisions, answers to warnings |
| `support.disputeDecided` | Results of decisions |
| `agent.registered`, `agent.outletMoved`, `merchant.registered`, `merchant.refundMade` | Outlets, shops, refunds |
| `ops.customerOpened`, `ops.adjustmentPosted` | Signals of staff |
