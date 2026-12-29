# Sign-in, Devices and Approval (`IDN`)

The module knows who is acting and on which phone, and checks whether this person has confirmed exactly this action. It consists of two programs. `identity` keeps sessions, phones and confirmations and never sees a PIN. The PIN service is the only program that opens and checks a PIN, and it knows little else. Neither can act for a customer.

| | |
|---|---|
| Module | `identity` · prefix `IDN` · risk High |
| Depends on | `parties`, `guard`, `connectors` (SIM status, face check, the bank's own sign-in), `risk`, `messages`, `reach` (access to USSD) |
| Used by | `movement`, `onboarding`, `business`, `trust`, `migration`, `operations`; through pass and approval every service |
| Package and schema | `wallet/backend/modules/identity`, schema `identity` in `vault`; PIN service `wallet/guard/pin`, schema `pin` in `vault` |
| Errors | `WLT-1350` to `WLT-1449` |

## 1. Scope

**In:** sign-in of customers, agents, merchants, cashiers, company users and partners in the app, on USSD and in the business portal; sessions, tokens and switch of role; phones and their keys; the PIN; check of confirmations; confirmations without money; payer codes; recovery; the pages of the plugin `access`.
**Out:** sign-in, keys and rights of bank staff ([staff](staff.md)); forms of tokens, passes, PIN proofs and evidence ([proofs](../contracts/proofs.md)); persons, phone numbers and relations (`parties`); registration (`onboarding`); judgement of suspicion (`risk`); limits (`pricing-limits`) and caps (`guard`); payments (`movement`); delivery of messages (`messages`); emergency stop and warnings (`trust`); keeping token and keys on the phone, input of the PIN, the confirmation sheet and USSD sessions (functions of the platform, [platform integration](../platform-integration.md) §6 and §7); retention (`consent`).

## 2. Data

§2.1 to §2.8 are the schema `identity`, §2.9 is the schema `pin`. Each program has its own database role, without any right on the other schema. A `secret` is stored only in the form named here and never returned.

### 2.1 `access`

| Field | Type | Notes |
|---|---|---|
| `party_id` | `pty_` | Key; one row per person for all channels |
| `state`, `blocked_by`, `reason`, `read_until` | §3.1; `customer`, `staff`, `trust`, `party`; code; instant | |
| `cooling_off_until` | instant or empty | `IDN-034` |
| `security_event`, `security_event_at` | code, instant | Latest of `new_device`, `recovery`, `pin_changed`, `phone_changed` |
| `sim_checked_at`, `sim_changed_at` | instants or empty | Last answer of the connector `sim_status`; handed to `risk` |
| `face_check_allowed` | yes or no | From `consent.given` and `consent.withdrawn` for `biometric_check` |

### 2.2 `device`

| Field | Type | Notes |
|---|---|---|
| `id`, `party_id` | `dev_`, `pty_` | A phone used by two persons has two rows |
| `platform_device_id`, `assurance`, `assurance_at` | text, `AL0`–`AL3`, instant | From the latest assertion of the platform: a hint, never a proof |
| `name`, `model`, `system` | text, up to 40 characters | `personal`; the person chooses the name |
| `state`, `removed_reason` | §3.2, code | |
| `trust_basis` | list of codes | Proofs of §4.6 with which it was accepted, or `onboarding` |
| `last_used_at`, `last_place` | instant, text | `personal`; city and country only |
| `registered_at`, `trusted_at`, `removed_at` | instants | |

### 2.3 `device_key`

| Field | Type | Notes |
|---|---|---|
| `thumbprint`, `public_key` | text, bytes | RFC 7638, key of the table; P-256 |
| `kind` | `approval`, `phone` | §4.4 |
| `device_id`, `party_id` | `dev_`, `pty_` | |
| `hardware_proof` | bytes | Phone key only: statement of the secure hardware |
| `enrolment` | content and PIN proof | [Proofs](../contracts/proofs.md) §2.3; the guard has the same |
| `guard_state` | `waiting`, `entered`, `refused` | Answer of `guard.RegisterKey` |
| `added_at`, `ended_at`, `end_reason` | instants, code | Ends with its phone, or by a newer key of its kind on this phone |

### 2.4 `session`

| Field | Type | Notes |
|---|---|---|
| `id` | `ses_` | An attempt to sign in is a session in the state `starting` |
| `party_id`, `device_id` | `pty_`, `dev_` or empty | No person while unknown; no phone on USSD and in the browser |
| `key` | text | Goes into `cnf`: thumbprint of the phone key or browser key, or ID of the operator's session |
| `channel`, `path` | `app`, `ussd`, `business`, `partner`; code | Paths: `known_device`, `new_device`, `registration`, `recovery`, `web`, `external`, `ussd` |
| `state`, `end_reason` | §3.4 | |
| `phone` | E.164 | `personal`, encrypted; only while `starting` |
| `proofs` | list | Kind (§4.6), time, result; never the value |
| `way`, `signed_in_at`, `sign_in_evidence` | code, instant, statement | §4.2 |
| `role`, `acting_for` | role, ID or empty | Fixed for the life of the session |
| `place` | text | `personal`; city and country |
| `created_at`, `last_token_at`, `locked_at`, `expires_at`, `ended_at` | instants | |

### 2.5 `approval` and `evidence`

| Field | Type | Notes |
|---|---|---|
| `id` | `apr_` | `ref` of every content without money |
| `kind` | `payment`, `change`, `request` | `request`: a question to a person on another phone |
| `subject` | operation, quote ID or code | Codes of requests: `new_device`, `second_device`, `second_person`, `web_sign_in`, `guardian`, `recovery`, `caller_check` |
| `party_id`, `role`, `acting_for`, `level` | | Whose approval it is; `approve` or `approve+` |
| `content`, `content_hash` | [proofs](../contracts/proofs.md) §2.1, SHA-256 | `personal`; for a payment only the hash |
| `state`, `refusal` | §3.5, error code | A change of state is an added row (`ARC-028`) |
| `used_by` | operation, idempotency key, movement ID | |
| `created_at`, `expires_at`, `granted_at`, `used_at` | instants | |

`evidence` has one row for each used approval:

| Field | Type | Notes |
|---|---|---|
| `approval_id`, `evidence_hash` | `apr_`, SHA-256 | Hash of the evidence in canonical form. The engine puts it into the cause of the movement |
| `person_copy` | bytes | `personal`; the evidence, encrypted with the key of the person |
| `watch_copy` | bytes | The same evidence, sealed to the proof key of the watch. No part of the cell can open it |
| `open_for` | movement ID or empty | Movement for which `identity.GetEvidence` still answers; emptied when an event of `movement` says that it left or ended, at the latest at its `not_after` |

### 2.6 `payer_code`

| Field | Type | Notes |
|---|---|---|
| `approval_id`, `party_id` | `apr_`, `pty_` | Key: the approval with which the customer made the code |
| `purpose` | `cash_out`, `merchant_payment`, `balance_print`, `card_handout` | |
| `ceiling` | `Money` | Largest total with all charges; 0 for the last two purposes |
| `receiver_id` | `agt_`, `mer_` or empty | The only outlet or merchant that may use it |
| `digits_hash`, `scan_hash` | bytes | `secret`; keyed hashes of the typed and the scanned form |
| `state`, `wrong_tries`, `redeemed_by`, `redeemed_for` | §3.6, integer, IDs | |
| `created_at`, `expires_at`, `ended_at` | instants | |

### 2.7 `recovery`

| Field | Type | Notes |
|---|---|---|
| `approval_id` | `apr_` | Key: a recovery collects its evidence in an approval |
| `party_id`, `session_id`, `device_id` | `pty_`, `ses_`, `dev_` or empty | No phone on USSD |
| `case` | `forgotten_pin`, `lost_phone`, `lost_phone_and_number`, `blocked_access` | |
| `state`, `end_reason` | §3.7, code | |
| `new_phone` | E.164 | `personal`, encrypted; only `lost_phone_and_number`; deleted at the end |
| `started_by`, `confirmed_by`, `decided_by` | IDs of parties or staff | |
| `wait_until`, `expires_at`, `completed_at` | instants | |

### 2.8 Other tables

| Table | Content |
|---|---|
| `passkey` | Credential ID, public key, name, person, state |
| `external_link` | `personal`; issuer and subject at the bank's own sign-in |
| `sms_code` | `secret`; keyed hashes of code and number, purpose, tries, end |
| `confirmer` | Agents who may confirm persons, each with two staff signatures |
| `attempt` | Attempts by keyed hash of number, phone and network address; kept 30 d |
| `signal` | `personal`; kind of §15, person, phone, session, approval, place, time, result |

Approvals, evidence, payer codes and recoveries have the retention category `movements`, all other rows `logs`.

### 2.9 Schema `pin`

| Table | Content |
|---|---|
| `verifier` | `party_id`; `secret`: salt and hash (`IDN-004`); `state` (§3.3), `tries`, `wait_until`; `pin_set`, `pin_way` (`first`, `changed`, `recovered`) |
| `history` | `secret`; the last `identity.pinHistory` PINs in the same form |
| `one_time_number` | Hash, person, purpose, end, used or not |
| `known_phone` | Person and thumbprints of every phone that the service confirmed with a PIN proof; end |
| `expected` | Persons who have money before their first PIN: taken over from an old system, or children with their guardian |
| `recovery` | Approval ID, person, start by its own clock, hashes of the proofs used, result |
| `staff_key`, `confirmer`, `connector_key`, `stop` | Own copies; the service checks the signatures of every entry itself |

## 3. States

### 3.1 Access

```mermaid
stateDiagram-v2
  [*] --> open
  open --> blocked
  blocked --> open
  open --> read_only
  blocked --> read_only
  open --> closed
  blocked --> closed
  read_only --> closed
  closed --> open
  closed --> [*]
```

| From | To | When |
|---|---|---|
| — | `open` | The first phone or the first PIN is registered |
| `open` | `blocked` | `identity.BlockAccess`; the answer "This was not me"; `party.statusChanged` to `deceased` |
| `blocked` | `open` | A recovery completed, or `identity.UnblockAccess` |
| `open`, `blocked` | `read_only` | `onboarding` ends the relationship and names a date until which the history stays readable |
| `open`, `blocked`, `read_only` | `closed` | The party is `closed`, and no such date was named or it has passed |
| `closed` | `open` | The person came back through `onboarding` with a set of §4.6; phone and PIN are new |

`closed` is final unless the person comes back. When `party.erased` arrives, every row of the person is deleted in both schemas.

### 3.2 Phone

```mermaid
stateDiagram-v2
  [*] --> registered
  registered --> trusted
  trusted --> limited
  limited --> trusted
  trusted --> blocked
  limited --> blocked
  blocked --> trusted
  registered --> removed
  trusted --> removed
  limited --> removed
  blocked --> removed
  removed --> [*]
```

| From | To | When |
|---|---|---|
| — | `registered` | `identity.RegisterDevice` with both public keys (§4.4) |
| `registered` | `trusted` | The enrolment is valid, a full set of §4.6 is there and `risk` allows, or the phone finished a registration of `onboarding` |
| `trusted` | `limited` | The platform states a level below `identity.minAssurance` |
| `limited` | `trusted` | A later assertion reaches the level again |
| `trusted`, `limited` | `blocked` | The answer "This was not me" names the phone, or staff or a stop order block it |
| `blocked` | `trusted` | `identity.UnblockAccess` after a false alarm that the person confirmed |
| `registered`, `trusted`, `limited`, `blocked` | `removed` | Removed by the person or staff, replaced by another, access `closed`, enrolment refused by the guard, or not trusted within `identity.signInLifetime` while no recovery runs on it |

`removed` is final and ends both keys, also at the guard. The same phone may come again with new keys and a new ID.

### 3.3 PIN

These states are kept by the PIN service alone.

```mermaid
stateDiagram-v2
  [*] --> active
  active --> waiting
  waiting --> active
  active --> locked
  locked --> active
  active --> ended
  waiting --> ended
  locked --> ended
  ended --> active
  ended --> [*]
```

| From | To | When |
|---|---|---|
| — | `active` | `pin.SetPin` for a person who never had a PIN |
| `active` | `waiting` | A wrong PIN for which `identity.pinWaits` names a time |
| `waiting` | `active` | The time is over; the counter stays |
| `active` | `locked` | The wrong PIN that reaches `identity.pinMaxAttempts` |
| `waiting`, `locked`, `ended` | `active` | `pin.SetPin` with the proofs of a recovery; the counter becomes 0 |
| `active`, `waiting`, `locked` | `ended` | Access became `closed` |

`ended` is final unless the person comes back. A right PIN sets the counter to 0. A change of PIN, or a recovery while it is `active`, keeps the state and renews `pin_set` and `pin_way`.

### 3.4 Session

```mermaid
stateDiagram-v2
  [*] --> starting
  [*] --> active
  starting --> active
  starting --> ended
  active --> locked
  locked --> active
  active --> ended
  locked --> ended
  ended --> [*]
```

| From | To | When |
|---|---|---|
| — | `starting` | `identity.StartSignIn` |
| — | `active` | `identity.StartUssdSession` with a registered number; `identity.SwitchRole` |
| `starting` | `active` | All proofs needed are there and `risk` allows |
| `starting` | `ended` | Refused, stopped, or older than `identity.signInLifetime`; the session of a recovery ends with the recovery |
| `active` | `locked` | `identity.sessionIdle` is over (`IDN-055`) |
| `locked` | `active` | `identity.UnlockSession` with finger, face or PIN |
| `active`, `locked` | `ended` | Any reason below |

`ended` is final. Reasons: `signed_out`, `not_me`, `failed`, `expired`, `replaced`, `role_switched`, `device_removed`, `pin_changed`, `recovery`, `blocked`, `staff`, `risk`, `stop_order`, `relation_ended`, `party_status`.

### 3.5 Approval

```mermaid
stateDiagram-v2
  [*] --> open
  [*] --> review
  review --> open
  review --> refused
  open --> partial
  open --> granted
  partial --> granted
  open --> used
  granted --> used
  open --> refused
  partial --> refused
  open --> cancelled
  partial --> cancelled
  granted --> cancelled
  open --> expired
  partial --> expired
  granted --> expired
  used --> [*]
  refused --> [*]
  cancelled --> [*]
  expired --> [*]
```

| From | To | When |
|---|---|---|
| — | `open` | `identity.PrepareApproval`, a question to another phone or person, the first check for a payment, or the start of a recovery |
| — | `review` | `risk` answers `hold` to a change; an item waits in `recovery_review` |
| `review` | `open`, `refused` | Two members of staff allowed it, and the person is asked to confirm now; or refused it |
| `open` | `partial` | One of the two proofs for `approve+` is there |
| `open`, `partial` | `granted` | Proofs from another phone, or those of a recovery, are complete |
| `open`, `granted` | `used` | The evidence with the request is complete (`IDN-073`) |
| `open`, `partial` | `refused` | Denied by the person asked, PIN locked meanwhile, or `risk` answers `refuse` |
| `open`, `partial`, `granted` | `cancelled` | Withdrawn, access blocked, or a recovery completed |
| `open`, `partial`, `granted` | `expired` | Its lifetime is over |

Final: `used`, `refused`, `cancelled`, `expired`. Evidence that fails a check changes nothing.

### 3.6 Payer code

```mermaid
stateDiagram-v2
  [*] --> active
  active --> redeemed
  active --> expired
  active --> ended
  redeemed --> [*]
  expired --> [*]
  ended --> [*]
```

| From | To | When |
|---|---|---|
| — | `active` | `identity.CreatePayerCode` |
| `active` | `redeemed` | `identity.RedeemPayerCode` accepted it |
| `active` | `expired` | `identity.payerCodeLifetime` is over |
| `active` | `ended` | `identity.payerCodeTries` refusals, `identity.CancelPayerCode`, a newer code, PIN locked, access blocked, or a recovery |

Final: `redeemed`, `expired`, `ended`.

### 3.7 Recovery

```mermaid
stateDiagram-v2
  [*] --> proving
  proving --> waiting
  proving --> review
  proving --> ready
  proving --> refused
  waiting --> review
  waiting --> ready
  waiting --> refused
  review --> ready
  review --> refused
  ready --> completed
  proving --> stopped
  waiting --> stopped
  review --> stopped
  ready --> stopped
  proving --> expired
  waiting --> expired
  review --> expired
  ready --> expired
  completed --> [*]
  refused --> [*]
  stopped --> [*]
  expired --> [*]
```

| From | To | When |
|---|---|---|
| — | `proving` | `identity.StartRecovery` |
| `proving` | `waiting`, `review`, `ready` | The proofs of the person are there: `waiting` for a set with `wait`, otherwise `review` for a set with `review` or if `risk` answers `hold`, otherwise `ready` |
| `waiting` | `review`, `ready` | `wait_until` has passed and nobody objected; the same rule |
| `review` | `ready` | Two members of staff allowed it |
| `proving`, `waiting`, `review` | `refused` | `risk` answers `refuse`; from `review`: refused by staff |
| `ready` | `completed` | `identity.CompleteRecovery`, after the PIN service has set the new PIN where one is needed |
| `proving`, `waiting`, `review`, `ready` | `stopped` | The person, another phone of the person, or staff stopped it |
| `proving`, `waiting`, `review`, `ready` | `expired` | `identity.recoveryLifetime` is over |

Final: `completed`, `refused`, `stopped`, `expired`. Its approval follows: `granted` with `ready`, `used` with `completed`, `cancelled` with `stopped`. While the service level of the cell forbids a recovery, it stands still.

## 4. How it works

### 4.1 Two programs

| | `identity` | PIN service `pin` |
|---|---|---|
| Owns | Sessions, phones, public keys with their enrolment, approvals with their evidence, payer codes, recoveries; the key for tokens | Verifiers, counter of attempts, one-time numbers, its own clock for recoveries; the keys for envelopes, verifiers and PIN proofs, in a partition of its own |
| Administrators | Those of the cell | Those of the guard; nobody belongs to both |
| Called by | Every part, within its call table | `identity` only; it calls only the guard and the tap |
| Never sees | A PIN or a verifier | A session, a name, an account. Date of birth, phone number and the contents about a phone or a new PIN come with the call and are not stored |
| An intruder gets | False sessions until they are noticed (`IDN-058`); a false "confirmed" for a movement inside the cell, which the watch finds `false` and stops within 3 s; refusal and delay | The PINs typed at this moment; false PIN proofs |
| An intruder cannot | Make a confirmation, enter a key at the guard, set, learn or guess a PIN, put the counter back, shorten a quiet period, lift a stop, move money out of the cell | Sign for a phone, open a session, read data of persons, start a movement. On USSD he needs the engine as well, and the caps for USSD hold |

With both programs an intruder could make false phones; the caps `quiet_day` and `new_keys_hour` of the guard then hold. An intruder in the gateway of the platform can delay or refuse calls and state any level for a phone, but he cannot open a call, add a key or confirm.

### 4.2 Tokens

App, browser and USSD use one kind of token: the statement `wallet-session` of [proofs](../contracts/proofs.md) §2.4, valid for 5 min and only with a pass. Rights and level of the customer are read where they are kept. In the app the runtime keeps the token out of reach of every plugin, and the servers of the platform never receive one that they can read. On USSD the USSD server of the platform holds the token of the running session; it opens only what §4.10 names and ends with the session.

| `way` | Reached by | Opens |
|---|---|---|
| `none` | USSD session whose number the operator confirmed | Menu, public pages, blocking a card, emergency stop |
| `pin` | PIN proof with the purpose `sign_in`; on USSD `view` | Every operation with the approval `session` |
| `device` | Finger or face: the approval key signs a content with the act `sign_in` | The same |
| `key`, `code` | Passkey in the browser; QR code confirmed in the app, or the bank's own sign-in | The same |

`identity.RenewToken` gives the next token while the session is `active`. Its pass is signed by the phone key or browser key and may name a token that has ended. There is no refresh token, and nothing else that is of use to somebody who copies it. `identity.WatchEnded` tells every part which sessions, persons and keys ended in the last 10 min; older ones have no valid token.

### 4.3 The PIN service

The secret input of the platform's runtime or, on the operator's line, the USSD gateway (part `ussd`) seals the PIN with HPKE (RFC 9180, base mode): DHKEM(P-256, HKDF-SHA256), HKDF-SHA256, AES-256-GCM, `info` = `wallet pin envelope 1`, a new key exchange for each envelope. Anybody can seal to a public key, so an envelope proves nothing about its maker. That is proven in the app by the signature of the phone key, on the operator's line by the statement `wallet-ussd-input` ([proofs](../contracts/proofs.md) §2.5).

| Field | Content |
|---|---|
| `v`, `kid`, `cell`, `env` | Readable, and bound data of the encryption; `v` is `1`, `kid` names the public key |
| `enc`, `ct` | Encapsulated key, 65 bytes; sealed content, 528 bytes with its tag |
| `pin`, `purpose`, `sh` | Sealed: 4 to 8 digits; purpose and hash of [proofs](../contracts/proofs.md) §3 |
| `party`, `device` | Sealed: party ID, empty while the phone does not know it; thumbprint of the phone key, which the runtime enters itself, or ID of the USSD session, which the gateway enters itself |
| `nonce`, `time` | Sealed: one-time number of 32 bytes; clock of the phone or gateway, recorded and never a reason for refusal |

The sealed content is deterministic CBOR (RFC 8949 §4.2) after its length in 2 bytes, filled to 512 bytes, so that the size shows nothing about the PIN.

| Call | What the service does and checks itself |
|---|---|
| `pin.GetNumber` | One-time number for a person, a purpose and a hash; public key for envelopes, signed by the cell root key that is built into the app |
| `pin.CheckPin` | Opens one envelope. Right: PIN proof. Wrong: attempts left or waiting time. A content with the act `phone_add` comes with the proofs of `IDN-029`, and the phone is noted as known |
| `pin.SetPin` | First PIN; change of the PIN; or new PIN with the proofs of a recovery (`IDN-014`). The new PIN comes in two envelopes that belong together, a present one in a third (`IDN-115`) |
| `pin.OpenRecovery`, `pin.StopRecovery` | Starts or ends the waiting time on its own clock |
| `pin.ExpectPerson`, `pin.ApplyEntries` | Entry in `expected`; entries of its copies, each with its signatures |
| `pin.GetState`, `pin.EndPin`, `pin.EndPhone` | State without a secret; end of a PIN or a known phone |

Order for an envelope: cell and key known; key agreement in the key service; purpose, person, phone or USSD session and `sh` compared with the call; for the act `phone_add` the phone key in the content compared with that of the envelope; one-time number marked as used; waiting time and lock; attempt stored; PIN compared in constant time; memory cleared; proof signed. A repeat of the same call gets the stored answer. A taken-over `identity` can use an envelope neither for a second request nor for something else.

### 4.4 The keys of a phone

| Key | Made by | Signs |
|---|---|---|
| Approval key | Runtime of the platform, in secure hardware | A content, after finger or face |
| Phone key | Runtime of the platform (request key), in the same hardware, without a prompt | Every pass; a content that is confirmed with the PIN |

The enrolment ([proofs](../contracts/proofs.md) §2.3) is a content with the act `phone_add` with both thumbprints and a PIN proof over it. `identity` stores it and hands it to the guard, which checks it again and starts the quiet period. At a registration the PIN is typed twice: the first entry sets it, the second confirms the phone, and its content names the hash of the first envelope. A phone without finger or face has only the phone key and confirms with the PIN. When fingers or faces change, a new approval key is enrolled in the same way.

### 4.5 Sign-in

On a trusted phone, `identity.StartSignIn` opens a session in the state `starting`. The person signs the content with the act `sign_in`, whose reference is the session, with finger or face, or confirms it with the PIN. `identity.CompleteSignIn` checks and stores this evidence, asks `risk` and answers with the first token and the roles to choose from. On a new phone the PIN comes last:

```mermaid
sequenceDiagram
  participant N as New phone
  participant I as identity
  participant O as Old phone
  participant P as PIN service
  participant G as guard
  N->>I: StartSignIn (phone number)
  I-->>N: the same answer for every number
  N->>I: RegisterDevice (both public keys; the assertion of the platform names them as proven)
  I-->>N: content phone_add with both thumbprints
  alt old phone at hand
    I->>O: the same content, with model, place and time
    O->>I: AnswerApproval (evidence)
  else other proofs of §4.6
    N->>I: AddProof (code by SMS, face check) or confirmation in person
  end
  N->>I: CompleteSignIn (envelope for this content)
  I->>P: CheckPin (envelope, content, proofs)
  P-->>I: PIN proof
  I->>I: risk allows; phone trusted, cooling-off starts
  I->>G: RegisterKey (enrolment): the guard checks it, quiet period starts
  I-->>N: session token
  I-->>O: notice with "This was not me"
```

### 4.6 Proofs and accepted sets

Voice, face and documents can be imitated, a phone number can be taken over. Each set therefore rests on a registered phone, the PIN, or the presence of the person.

| Proof | What it is | Checked by the PIN service with |
|---|---|---|
| `pin` | PIN proof over the content of this case | Own counter |
| `own_phone` | Content signed by the approval key of this registered phone; by its phone key if it has no other | Known phones |
| `old_phone` | The same question allowed on another trusted phone that is not in its own cooling-off | Known phones |
| `branch` | The person stands before staff with a document; two members of staff sign the content (class `S2`) | Copy of the staff keys |
| `agent` | The person stands before a registered confirmer (`IDN-106`), who signs with the approval key of the own phone | List of confirmers |
| `linked` | Statement `person` ([proofs](../contracts/proofs.md) §8.4) of the bank's old sign-in or register: the person gave its secret. Only for a first access | Key of the connector program |
| `face` | Statement `person` of the connector for face checks: alive, and equal to the reference of the registration. **Only in addition** | Key of the connector program |
| `number` | Code by SMS, or number confirmed by the operator; not after a change of SIM (`IDN-023`). **Only in addition** | Not checked: the word of `identity` |
| `wait` | `identity.recoveryWait` is over, every address was told, nobody objected. **Only in addition** | Own clock |
| `review` | Two members of staff allowed it in the queue `recovery_review`. **Only in addition** | Copy of the staff keys |

A telephone call, a video call, a voice, a picture of a document and an e-mail are no proof at all. No operation takes them.

| Situation | Accepted sets, each complete by itself |
|---|---|
| New phone, PIN known; also `lost_phone` with the PIN | `old_phone` + `pin` · `branch` + `pin` · `agent` + `pin` · `number` + `face` + `pin` · `face` + `wait` + `pin` |
| First access of a person who is `expected` | `branch` · `agent` + `number` · `linked` + `number` + `face` |
| `forgotten_pin` on a trusted phone | `own_phone` + `face` · `own_phone` + `wait` · `own_phone` + `agent` · `branch` |
| `forgotten_pin` without a smartphone | `branch` · `agent` + `number` + `wait`; the new PIN is set in the person's own USSD session |
| `lost_phone`, PIN not known | `branch` + `number` · `branch` + `wait` · `agent` + `number` + `face` + `wait` |
| `lost_phone_and_number` | `branch` + `pin` · `branch` + `wait` · `agent` + `pin` + `wait` |
| `blocked_access`, blocked by the person | `branch` · `agent` + `pin` · `face` + `pin` |
| `blocked_access`, blocked by staff or `trust` | The same sets, each with `review` |

`agent` is offered only where `identity.confirmers` allows it, `face` only with the consent `biometric_check` and a reference. Where `authentication.liveCheck` of the country pack names recovery, only sets with `face`, `branch` or `agent` are offered. If none is left, the answer is `WLT-1421` with the way to a branch. After every set come the quiet period of the guard, the cooling-off (`IDN-034`) and the messages of `IDN-033`.

### 4.7 Approval

The module that owns an operation declares beside its interface (`ARC-036`) how the content is made: `act`, `subject`, fields and types for `new_value` and `old_value`, least level, question for `risk`. `identity.PrepareApproval` applies the declaration; the part that acts applies it again to the request it received. For a payment `movement` makes the content with the quote, and again before it authorises.

```mermaid
sequenceDiagram
  participant W as App: page and runtime
  participant M as Part that acts
  participant I as identity
  participant P as PIN service
  participant G as guard
  W->>I: PrepareApproval (a payment brings the content with its quote)
  I-->>W: content, approval ID, level
  W->>W: the runtime shows every row; finger, face or PIN
  W->>M: request with evidence, or with envelope and signature of the phone key
  M->>I: VerifyApproval (operation, own content, evidence or envelope, idempotency key)
  opt envelope
    I->>P: CheckPin (envelope, signed bytes)
    P-->>I: PIN proof, or attempts left
  end
  I->>I: checks; approval used, evidence stored twice, in one transaction
  I-->>M: approval ID, person, methods, level, hash of the evidence
  M->>M: acts, with the hash in the cause
  M->>G: before money leaves: the same evidence, checked again
```

`identity.VerifyApproval` checks in this order and stops at the first fault:

1. Stop orders and service level; person, session and phone may act; cooling-off.
2. The content in the evidence equals that of the acting part in every byte; it belongs to the person of the pass; `until` has not passed; `ref` is unused.
3. The release in `shown` stands on the approved list of this part, is not stopped and has the named language (`PRF-020`).
4. The signature over the signed bytes ([proofs](../contracts/proofs.md) §2.2) is that of an approval key of a `trusted` phone of this person that the guard has entered; or the PIN proof has the hash of these bytes and, from the app, the phone key has signed them.
5. The methods reach the level.

An approval is bound to the operation and idempotency key of its use: the same request gets the stored answer, any other is refused.

`approve+` needs two different proofs over the same content: approval key, PIN, another trusted phone of the person, or another person with the right to decide (second user of a company, guardian, trusted person that the customer chose). The first two travel in one request. Otherwise the answer is `WLT-1376`, `identity.RequestSecondProof` sends the question, and the app repeats its request when the answer is there. For a payment the second person decides with `movement.DecideApproval`.

**From a browser.** A browser holds no approval key. `identity.PrepareApproval` therefore sends the question to the trusted phones of the same person, with browser, city and time. The page shows the content and waits with `identity.GetApproval`, which names the state and nothing else. When the state is `granted`, the page repeats its request with the approval ID, and the module fetches and checks the evidence with `identity.VerifyApproval` as always. The evidence never passes through the browser. What counts is what the phone shows: a page that lies about the content gets a signature for the true one or none. After a yes the phone waits until the browser has used it, and says whether that happened (`IDN-094`); somebody who has confirmed must not believe in a payment that never left the computer.

### 4.8 Sign-in to the business portal

```mermaid
sequenceDiagram
  participant B as Browser
  participant I as identity
  participant W as App: plugin access
  B->>I: StartSignIn (public key that the browser made and cannot give away)
  I-->>B: QR code with a random value
  W->>I: ScanWebCode (value), from a signed-in app
  I-->>W: browser, city, country, time, three two-digit numbers
  I-->>B: "scanned": the page shows one two-digit number
  W->>W: the person chooses this number and confirms
  W->>I: AnswerApproval (number, evidence)
  B->>I: CompleteSignIn, signed with the browser key
  I-->>B: session token bound to the browser key
```

The number appears only after the scan, so a copied picture of the code is of no use. With a passkey the browser signs a one-time number instead.

### 4.9 Answers of `risk`

| Question | `allow` | `challenge` | `hold` | `refuse` |
|---|---|---|---|---|
| `sign_in` | Session `active` | One more proof that this sign-in did not use; a second `challenge` then counts as `allow` | Not offered | `WLT-1351`, session `ended` |
| `new_device` | Phone `trusted` | One proof of §4.6 beyond the set; then as above | Item in `recovery_review`, `WLT-1396` | `WLT-1351`, phone `removed` |
| `recovery`, at the start and before `ready` | Goes on | As for `new_device` | State `review` | `WLT-1351`, state `refused` |
| `new_payee`, `card_online` | Declared level | `approve+` | Not offered | `WLT-1351` |
| `phone_change`, `limit_change` | Declared level | `approve+` | Approval in `review`, `WLT-1396` | `WLT-1351` |

Each question carries level and age of the phone, channel, city and country, methods, latest security event, and the times of the last SIM check and SIM change.

### 4.10 USSD

| Step | What happens |
|---|---|
| Start | The USSD gateway signs who has dialled, and the platform calls `identity.StartUssdSession`. The answer holds a code for the result, the token with `way` `none` and its lifetime, the language of the person, the attempts left and the end of a waiting time; never a name or a text. An unknown number gets no token and sees the public pages |
| Private pages | The PIN is asked once with the purpose `view`; `identity.VerifyUssdPin` gives a token with `way` `pin` for the rest of the operator's session |
| Payment, payer code, change, loan offer | The USSD gateway writes the last page from the content and the text pack ([proofs](../contracts/proofs.md) §2.5) and seals the PIN for this content and this text, for this one action. The operation of the action gets the envelope |
| Change of the PIN | The new PIN twice, then the present one, each on a page of its own and in an envelope of its own. The PIN service compares the two entries (`IDN-115`) |
| New PIN | When a recovery is `ready`, or an entry in `expected` was confirmed in person, the first page of the session of the own number asks for the new PIN twice, in the same way |
| End | The platform ends the session with `identity.SignOut` when the operator's session ends. When this module ends a session, the platform closes it (`PLT-086`) |

### 4.11 Stops and faults

| Event | Effect |
|---|---|
| `identity.BlockAccess`, "This was not me", end of a session, phone or relation | The row changes, keys end at guard and PIN service, and every part refuses within 5 s through `identity.WatchEnded` |
| Stop order for a person, a key or a wider scope | Every part obeys by itself within 1 s (`WLT-0018`); `identity` also ends the sessions. Only the watch lifts it: until then nothing here opens the access again |
| Stop order for a person with the reason `own_stop` | Money and changes are refused as above. Reading, reports, sign-in and the lift stay open as [trust](trust.md) §4.1 and §4.3 say; the session that set the stop goes on ([W-0026](../adr/w-0026-answers-from-the-documents.md)) |
| Service level `safe`, `read_only` or `closed` | No new phone, new PIN or higher limit (`WLT-0017`) |
| `identity` is missing | Open sessions go on until their token ends, at most 5 min. Sign-in and confirmations wait |
| PIN service is missing | Sign-in and confirmation with finger or face go on. PIN, USSD actions and new phones: `WLT-1359`, and no attempt is counted |
| Guard is missing | New keys stay `waiting` and are handed over again: the phone can sign in, but not confirm. Keys known before go on |

## 5. Requirements

### 5.1 The PIN

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `IDN-001` | A PIN **MUST** be typed in the app only into the secret input of the platform's runtime, which seals it at once into the envelope of §4.3. Without a public key that the cell root key in the app has signed, no PIN page **MUST** appear. | S, E | High | SPEC |
| `IDN-002` | A readable PIN **MUST** exist only in the native secret input of the runtime while it is typed, in the PIN service while it compares, and for USSD in the USSD gateway while it seals. Plugins, `identity`, other parts, the servers of the platform, logs, traces and error reports **MUST NOT** hold one. | S, R | High | WIP |
| `IDN-003` | If the one-time number is unknown, used or older than `identity.challengeLifetime`, or if purpose, person, phone or `sh` differs from the call, then the PIN service **MUST** refuse with `WLT-1356`, compare no PIN and count no attempt. The same call with the same idempotency key **MUST** get the stored answer, so that a stop of `identity` costs the person no second entry. | S, P | High | WIP |
| `IDN-004` | A PIN **MUST** be stored only as Argon2id with an own salt (at least 19 MiB of memory, 2 passes, 16 bytes of salt), followed by HMAC-SHA-256 with a key inside the key service, so that a copy of the database allows no guessing. | U, S | High | WIP |
| `IDN-005` | A new PIN **MUST** be refused with `WLT-1354` if it is one repeated digit, a rising or falling sequence, the date of birth in any common order and calendar of the institution, 4 or more digits in a row of the own phone number, or in `identity.pinWeakList`; with `WLT-1355` if it is one of the last `identity.pinHistory`. | U, P, S | High | WIP |
| `IDN-006` | Wrong PINs **MUST** be counted once per person over all channels, phones and purposes, and each attempt **MUST** be stored before the comparison, so that neither requests at the same moment nor a crash give a further attempt. | P, F, S | High | WIP |
| `IDN-007` | While a waiting time of `identity.pinWaits` runs, every PIN, also the right one, **MUST** be refused with `WLT-1352` and not counted. | U, S | High | WIP |
| `IDN-008` | When the wrong PINs reach `identity.pinMaxAttempts`, every PIN, also the right one, **MUST** be refused with `WLT-1353` until a recovery is completed. Finger and face on a trusted phone go on; the active payer code ends. | U, M, S | High | WIP |
| `IDN-009` | `identity.ChangePin` **MUST** need the new PIN in two envelopes and the present one in a third. After the change every other session of the person **MUST** end. | E, S | High | WIP |
| `IDN-010` | If the key service does not answer before the PIN is compared, then the PIN service **MUST** refuse with `WLT-1359` and take the attempt back. If it stops in between, then the attempt **MUST** stay counted. | F | High | WIP |
| `IDN-011` | The secret input **MUST** be configured with an own pad (`identity.pinPadOrder`), show only the number of digits typed, refuse pasted and stored text, prevent pictures and recordings, and take no input while another app lies over it. For a screen reader `RCH-036` applies. | S, E, A | High | SPEC |
| `IDN-012` | The PIN service **MUST** have own source folder, machines, database role, keys and administrators (`ARC-086`, `ARC-093`), and answer only the calls of §4.3 from `identity`. | S, R | High | WIP |
| `IDN-013` | A right PIN **MUST** give exactly one `wallet-pin-proof` for person, purpose, hash and phone of the envelope, a wrong PIN none. No operation, setting or tool **MUST** make one without an envelope. | S, P | High | WIP |
| `IDN-014` | The PIN service **MUST** set a PIN without the present one only for a person who never had one and is not `expected`, or with a full set of §4.6 over this content, checked by itself. The word of `identity` **MUST NOT** count. | S, P, M | High | WIP |
| `IDN-015` | The PIN service **MUST** report each new `pin_set` and `pin_way` to the guard itself until it is confirmed. Every PIN proof **MUST** carry both, so that a lost report opens no gap. | I, F, S | High | WIP |
| `IDN-016` | A setting `identity.pin…`, a confirmer, a staff key and a connector key **MUST** act in the PIN service only with their signatures, checked there, and within bounds that are part of the program. | S, U | High | WIP |

### 5.2 Keys and proofs

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `IDN-020` | The module **MUST NOT** offer, accept or store a password, a security question, or a PIN sent by message. | S, R | High | WIP |
| `IDN-021` | Both keys of a phone **MUST** be made in its secure hardware and never leave it. When its fingers or faces change, the approval key **MUST** become unusable (`WLT-1360`). | S, E | High | WIP |
| `IDN-022` | A code by SMS **MUST** serve one purpose, end after `identity.smsCodeLifetime`, be void after `identity.smsCodeTries` wrong entries (`WLT-1361`) and count only as `number`. | S, E | High | WIP |
| `IDN-023` | Before a code by SMS is sent or counted, and before a recovery goes on, `sim_status` **MUST** be asked. If SIM or operator changed within `identity.simChangeWindow`, or if there is no answer and `identity.simCheckMissing` is `stronger`, then `number` **MUST** be refused with `WLT-1362`. | S, E, F | High | WIP |
| `IDN-024` | A face check **MUST** run only with the consent `biometric_check` and against the reference of the registration. Only the signed result **MUST** be kept, never an image. | S, E | High | SPEC |
| `IDN-025` | A passkey **MUST** be added only with an approval, belong to the web origin of the institution, check its owner at each use and only open a session of the portal (`WLT-1364`). | C, S | High | WIP |
| `IDN-026` | A phone **MUST** become trusted only with a content of the act `phone_add` that names exactly its two keys, an assertion of the platform that names the thumbprints of exactly these keys as proven by hardware ([W-0026](../adr/w-0026-answers-from-the-documents.md)), and a PIN proof over this content; otherwise the answer is `WLT-1365`. | S, P | High | WIP |
| `IDN-027` | Every key **MUST** be handed to the guard with its enrolment and **MUST NOT** count for a confirmation before the guard has entered it (`WLT-2660`). If the guard refuses, then the phone **MUST** be removed and the watch told. | I, S, F | High | WIP |
| `IDN-028` | The assertion of the platform **MUST** only be able to take something away (`IDN-043`). A level, a device ID, a proven key or a mark "confirmed" in it **MUST NOT** replace a key, a PIN proof or a confirmation: it is a condition and never enough. | S, C | High | WIP |
| `IDN-029` | For a person who has a PIN or is `expected`, the PIN service **MUST** sign over a content of the act `phone_add` only together with the other proofs of a set of §4.6, checked by itself. | S, M | High | WIP |

### 5.3 Sign-in and phones

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `IDN-030` | `identity.CompleteSignIn` on a trusted phone **MUST** answer within 500 ms at p95 and 1 s at p99 under RL-1 of [quality](../quality.md), the decision of `risk` included. | E, L | High | WIP |
| `IDN-031` | If the phone is not trusted, then the module **MUST** issue no token and answer `WLT-1376` with the kinds of proof still missing. The PIN **MUST** be asked last, so that a stranger can neither try PINs nor lock the PIN of a person whose number is known. | S, E, M | High | WIP |
| `IDN-032` | If a sign-in on a new phone is interrupted, then its proofs **MUST** stay good on this phone until `identity.signInLifetime` is over, and no longer. | F, E | High | WIP |
| `IDN-033` | When a phone becomes trusted or a recovery starts, the person **MUST** be told at every known address and on every other trusted phone. For `identity.objectionLifetime` the answer "This was not me" **MUST** work without a PIN, from every registered phone, also a replaced one, on USSD, and through branch, agent and help line, and block access at once. | E, S, F | High | WIP |
| `IDN-034` | When a further phone becomes trusted, a recovery completes or a change of SIM is seen, the cooling-off of `identity.coolingOff` **MUST** start for the person on all channels. The first phone of a new customer **MUST NOT** start it. | I, E | High | WIP |
| `IDN-035` | Where `identity.mode` is `external`, the app **MUST** use the authorisation code flow of OpenID Connect with PKCE in the browser of the system, and the module **MUST** check state, issuer, audience, nonce, signature and times. PIN, keys, approvals, sessions and recovery stay here in both modes. | C, S, E | High | WIP |
| `IDN-036` | If the bank's own sign-in fails or is not reachable, then the answer **MUST** be `WLT-1386`, and for a person without a link `WLT-1387`, without a fall back to another way. | F, S | High | WIP |
| `IDN-040` | If a session, one-time number or approval of one phone arrives with the pass of another, then the module **MUST** refuse with `WLT-1370` and end the session. | S | High | WIP |
| `IDN-041` | Beyond `identity.maxDevices`, a phone **MUST** be refused with `WLT-1371` until the person names the one it replaces, which **MUST** be removed in the transaction that trusts the new one, also when two finish at the same moment. | I, P, E | High | WIP |
| `IDN-042` | `identity.ListDevices` **MUST** show every phone with name, model, city and country, first and last use. `identity.RemoveDevice` **MUST** end its sessions and keys, here and at the guard, also while it is offline. | E, I, S | High | WIP |
| `IDN-043` | If the level in the assertion is below the need of an action, then the phone **MUST** become `limited`, actions with money **MUST** be refused with `WLT-0015`, and the reason with the ways out **MUST** stay visible. | S, E | High | WIP |
| `IDN-044` | A phone **MUST NOT** serve more than `identity.maxPersonsPerDevice` persons (`WLT-1373`), each with own keys. While more than one uses it, finger and face **MUST** be off: the phone does not say whose finger it checked. | S, E | High | WIP |

### 5.4 Sessions and roles

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `IDN-050` | The token **MUST** be exactly the statement `wallet-session` with a life of 5 min, and **MUST** be refused without a pass signed by the key in `cnf`. | U, C, S | High | WIP |
| `IDN-051` | Every part **MUST** know a new key for tokens `identity.keyOverlap` before its first use, and accept the old one until its last token has ended. After a break-in the old one **MUST** end at once: everybody signs in again. | C, F | High | WIP |
| `IDN-054` | Every part that serves persons **MUST** refuse what `identity.WatchEnded` names within 5 s after the end. If the stream breaks, then it **MUST** go on and fetch what it missed. | S, I, F | High | WIP |
| `IDN-055` | After `identity.sessionIdle` in the background or without a request, the app **MUST** cover its content, and requests **MUST** be refused with `WLT-1381` until finger, face or PIN is given. A session **MUST NOT** last longer than `identity.sessionLifetime`. | E, S | High | WIP |
| `IDN-056` | While access is `blocked` or `closed`, sign-in, renewal, approvals and payer codes **MUST** be refused on every channel with `WLT-1430`; entering the state **MUST** end all sessions and open approvals. While it is `read_only`, trusted phones **MUST** still sign in and read, and nothing else. | I, S, E | High | WIP |
| `IDN-057` | `identity.RenewToken` **MUST** need a new signature of the key in `cnf`, an `active` session and open access. No value that renews a session without this key **MUST** exist. | S, P | High | WIP |
| `IDN-058` | A session **MUST** become `active` only in the transaction that stores the evidence of its sign-in. The evidence **MUST** reach the watch within 1 s, which stops a session without it within 5 s. | S, I, F | High | WIP |
| `IDN-059` | The key service **MUST** sign at most `identity.tokenRate` tokens per minute. At the rate, renewals **MUST** go before new sign-ins, and the watch **MUST** be told. | S, L | High | WIP |
| `IDN-060` | `identity.SwitchRole` **MUST** ask `party.CheckRight` for the chosen outlet, shop, company or child, then open a new session on the evidence of the same sign-in and end the one before. | S, I, E | High | WIP |
| `IDN-061` | Every person **MUST** act with the own sign-in, also for an outlet, shop or company. A shared one **MUST NOT** exist. | S, R | High | WIP |
| `IDN-062` | When `party.relationEnded` or a `party.statusChanged` that ends a right arrives, the sessions that use it **MUST** end within 5 s; the app then opens one in the role `customer`. | I, F | High | WIP |

### 5.5 Approval

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `IDN-070` | `identity.VerifyApproval` **MUST** go through the steps of §4.7 and check each signature and PIN proof itself, whether the request brings finished evidence or an envelope. A method that §16 does not name for the action **MUST** be refused with `WLT-1393`. | U, S, R | High | WIP |
| `IDN-071` | `approve+` **MUST** need two different proofs of §4.7. The same kind twice, or a second person without the right to decide, **MUST NOT** count. `WLT-1376` **MUST** name how another can be added. | U, P, S | High | WIP |
| `IDN-072` | If any check of §4.7 fails, then the module **MUST** refuse with `WLT-0012` without saying which one (`ARC-064`), change nothing, and tell the watch which one. | S, P | High | WIP |
| `IDN-073` | An approval **MUST** be used only once and end `identity.approvalLifetime` after it was opened, also when two requests arrive in the same millisecond: the second receives `WLT-1391`, a late one `WLT-1392`, a repeat with the same idempotency key the first answer. | P, I, F | High | WIP |
| `IDN-074` | `identity.PrepareApproval` **MUST** make the content only from the declaration of the operation with the function `content`, never from a text or value of the app that the operation does not check. An operation without a declaration **MUST** fail the build. | U, C, S | High | WIP |
| `IDN-075` | While the cooling-off runs, a change of phone number and a higher own limit **MUST** be refused with `WLT-1395`, and the new phone **MUST NOT** count as `old_phone` or as the other phone of §4.7. | S, E | High | WIP |
| `IDN-076` | `identity.ChangePhone` **MUST** need `approve+` and a code from an SMS to the new number, whose SIM passed `IDN-023`, and then call `party.ChangePhone`. More changes than `sim.phoneChangeMaxLifetime` of the country pack **MUST** be refused with `WLT-1397`. | S, E | High | WIP |
| `IDN-077` | The transaction that uses an approval **MUST** store its evidence twice, encrypted for the person and sealed to the proof key of the watch, and the answer **MUST** name its hash for the cause of the movement. If one copy cannot be made, then the approval **MUST NOT** be used. | I, F, S | High | WIP |
| `IDN-078` | `identity.GetEvidence` **MUST** answer only `engine` with the purpose `permit`, for the movement that used this approval and has not left yet. Each reading **MUST** be recorded; everything else is refused with `WLT-0005`. | S, I | High | WIP |
| `IDN-079` | An approval asked for in a browser **MUST** be answered only on a trusted phone of the same person, which **MUST** show the whole content with browser, city and time. The browser **MUST** learn only the state (`identity.GetApproval`), never evidence, method or phone. Several open questions of one browser session **MUST NOT** be answered with one confirmation. | S, E | High | WIP |

### 5.6 Payer codes

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `IDN-080` | A payer code **MUST** be bound to one person, one purpose, a ceiling with all charges, an optional outlet or merchant, and `identity.payerCodeLifetime`, as shown in the confirmed content. A new code **MUST** end the one before. | U, I | High | WIP |
| `IDN-081` | `identity.RedeemPayerCode` **MUST** turn an active code into one approval for one action of its purpose up to the ceiling, also when two outlets use it at the same moment, and return party ID, approval ID and evidence of the class `code`, never a name, a number or a balance. | I, P, S | High | WIP |
| `IDN-082` | If purpose, outlet or merchant differ, if the total is above the ceiling, or if the action needs `approve+`, then the module **MUST** refuse with `WLT-1401` and count one try. | U, S, E | High | WIP |
| `IDN-083` | A typed code **MUST** count only with the phone number of the payer; a scanned one **MUST** carry 128 random bits. An unknown, wrong, used or old code **MUST** receive the same answer `WLT-1400`, and every try **MUST** count for the code, for the outlet or merchant and for its phone. | S, P | High | WIP |
| `IDN-084` | A PIN **MUST** be accepted only from a phone registered for that person or from a USSD session of the own number. No page **MUST** exist in which a customer types a PIN on the device of an agent, a merchant or a member of staff, or in a browser. | S, E, R | High | WIP |

### 5.7 Business portal and USSD

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `IDN-090` | The QR code of a web sign-in **MUST** carry 128 random bits, belong to one browser key, be good for one scan and end after `identity.webSignInLifetime` (`WLT-1410`). | S, E | High | WIP |
| `IDN-091` | After the scan, the app **MUST** show browser, city, country and time, and let the person choose among three two-digit numbers the one on the page. A wrong choice **MUST** end the sign-in with `WLT-1410`. | E, S | High | WIP |
| `IDN-092` | The session of a browser **MUST** be bound to a key that the browser cannot give away, and end after `business.sessionIdle` without action and at the latest after `identity.webSessionLifetime`. | S, E | High | WIP |
| `IDN-093` | For a release of money in the portal, only evidence from the app of the approver or the PIN on USSD (`BUS-122`) **MUST** count, for this content alone (`BUS-111`). A passkey or the session of the browser **MUST NOT** count. | S, C | High | WIP |
| `IDN-094` | After a yes to a question of a browser, the phone **MUST** show whether the browser has finished the request: "Done" with the state `used`, or "The computer did not finish it. Nothing was sent" with the state `expired` or `cancelled`. It **MUST NOT** say "sent" or "paid" before `used`. | E, F | High | WIP |
| `IDN-110` | `identity.StartUssdSession` **MUST** take the number only from a statement `wallet-ussd-input` of the kind `start` of the USSD gateway (`PRF-022`) and ask `reach.CheckUssdAccess`. Its token **MUST** end with the operator's session, at the latest after `reach.ussdSessionLimit`, and a second session of the number **MUST** end the first. | S, C, F | High | WIP |
| `IDN-111` | A PIN with the purpose `view` **MUST** open private pages for the rest of this USSD session and **MUST NOT** count as an approval. One with `approve` **MUST** count for exactly one payment or change and **MUST NOT** open private pages. | S, E, M | High | WIP |
| `IDN-112` | The PIN **MUST** be asked on a page of its own. A PIN that came with the dial string or with another input **MUST** be refused with `WLT-1431`, neither checked nor stored. | S, E | High | WIP |
| `IDN-113` | On USSD the PIN proof for `approve` **MUST** name the hash of the signed bytes with the content and the text that the USSD gateway has written and sent, and the acting part **MUST** compute the same content itself. If the content belongs to another action, then the answer is `WLT-0012`. | S, P | High | WIP |
| `IDN-114` | The PIN service **MUST** open an envelope that names a USSD session only with the statement `wallet-ussd-input` of the USSD gateway over this envelope and session. Without it the answer is `WLT-1356`, no PIN is compared and no attempt is counted. | S, P | High | WIP |
| `IDN-115` | On every channel the PIN service **MUST** change a PIN only if both entries of the new PIN are equal, and the contents of the second entry and of the present PIN name the hash of the envelope with the first entry ([proofs](../contracts/proofs.md) §3). If the entries differ, then it **MUST** refuse with `WLT-1366`; if another hash is named, with `WLT-1356`. In both cases the present PIN stays and no attempt is counted. | S, P | High | WIP |

### 5.8 Recovery

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `IDN-100` | A recovery **MUST** reach `ready` only with a full set of §4.6 for its case, whoever started it. The start by staff **MUST NOT** count as a proof. | M, S, E | High | WIP |
| `IDN-101` | When a recovery begins to wait, and again at half of the time, the person **MUST** be told as in `IDN-033`. An objection **MUST** make it `stopped` and access `blocked`. | E, F, S | High | WIP |
| `IDN-102` | Where a set asks for `review` or `risk` answers `hold`, a recovery **MUST** go on only with the signatures of two members of staff over its content. Who started or confirmed it **MUST NOT** decide it (`WLT-1423`). | S, I | High | WIP |
| `IDN-103` | After the PIN service has set the new PIN, the module **MUST** in one transaction trust the phone, remove every other phone, end other sessions, open approvals and the payer code, and start the cooling-off. After a crash it **MUST** finish this before it serves the person again. | I, F | High | WIP |
| `IDN-104` | Staff and agents **MUST NOT** be able to see, set, test or learn a PIN, a code or a token of a customer, or to act as the customer, with any operation, setting or tool. | S, R | High | WIP |
| `IDN-105` | If a recovery of the person is already open, then another **MUST** be refused with `WLT-1420`; one that is not finished within `identity.recoveryLifetime` **MUST** expire and change nothing. | I, F | High | WIP |
| `IDN-106` | `identity.ConfirmPerson` **MUST** need an identity document, the presence of the person and the code on the person's own phone, or the own number where there is no app. It is good once, within `identity.confirmationLifetime`. Agents **MUST** be accepted only as `identity.confirmers` and `identity.agentConfirmationsPerDay` allow. | S, E | High | WIP |
| `IDN-107` | A telephone call, a video call, a voice, a picture of a document or an e-mail **MUST NOT** count as a proof or lead to `review`. An operation that records one **MUST NOT** exist. | S, R | High | WIP |
| `IDN-130` | For a child with a guardian, every phone, the first PIN and a recovery **MUST** also need evidence from the guardian's app within `identity.requestLifetime`, which the PIN service checks as well (`WLT-1432`). | E, S | High | WIP |
| `IDN-131` | A way of proof that the pack forbids (`authentication.factorsForbidden`) **MUST NOT** be offered or accepted in sign-in, approval, enrolment or recovery. If no other permitted way remains for a purpose, then the pack **MUST** be refused at its check, not the customer at the moment of need. A code sent to a new phone number shows only that the number can be reached; it proves no person and stays permitted beside the required approval. | U, E, S | High | WIP |

### 5.9 Protection and faults

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `IDN-120` | Attempts **MUST** be limited by phone number, phone, network address and cell as `identity.attemptLimits` says (`WLT-0009`), and `risk` **MUST** be told when one phone tries many numbers or many phones try one. Sign-in on trusted phones **MUST** go on meanwhile. | S, L, P | High | WIP |
| `IDN-121` | Before the first good proof, the answer for a known, an unknown, a blocked and a locked person **MUST** be the same in code, text, size and duration (`ARC-062`). | S | High | WIP |
| `IDN-122` | The module **MUST** ask `risk.Decide` at each moment of §4.9 and act as the table says. If no answer comes in time, then it **MUST** follow `risk.missingAnswer` and **MUST NOT** take silence for `allow`. | I, E, F | High | WIP |
| `IDN-123` | Every signal of §15 **MUST** be written in the transaction of the change and be readable for the person with `identity.ListSecurityEvents`. | I, S, F | High | WIP |
| `IDN-124` | Each event of §4.11 **MUST** have the effect of its row within its time. Blocking, removing and stopping **MUST NOT** be refused because of a level, a limit or a missing part. | F, S, E | High | WIP |
| `IDN-125` | If `identity`, the PIN service or the guard is missing, then no part **MUST** accept a confirmation that `identity` has not checked, or check a PIN in another way. | F, S | High | WIP |

## 6. Operations

`customer` is the person who signed in, in every role. An operation with `none` for a customer works only on the session, recovery or registration of this phone or browser.

| Operation | Caller | Purpose | Approval |
|---|---|---|---|
| `identity.StartSignIn`, `AddProof`, `CompleteSignIn` | `public` | Begin a sign-in, hand in a proof of §4.6, finish. When all proofs are right and `WLT-1371` stands in the way, the answer names the phones to choose from | `none` |
| `identity.SendCode` | `public`, `customer` | Code by SMS; the person signed in asks for one to the new number (`IDN-076`) | `none`, `session` |
| `identity.GetChallenge` | `public` | One-time number and public key for an envelope, in the app and on USSD, or for a passkey | `none` |
| `identity.RenewToken`, `UnlockSession`, `SignOut` | `customer` | Next token; end of an app lock; end of the session | `session` |
| `identity.WatchEnded` | `system` | Stream of ended sessions, persons and keys | `none` |
| `identity.SwitchRole` | `customer` | New session for an outlet, shop, company or child, or for no one else | `session` |
| `identity.RegisterDevice` | `public` | Phone with its two keys | `none` |
| `identity.ReplaceKey` | `customer` | New approval key of this phone | `approve` |
| `identity.ListDevices`, `ListSessions`, `ListSecurityEvents` | `customer`, `staff`, `system` (`trust`; `business` only for the sessions of one company) | Phones and passkeys, sessions, login history | `session`, `permission` |
| `identity.RemoveDevice`, `EndSession` | `customer`, `staff`, `system` (`trust`, `business`) | Remove a phone; end one session, all others, or those for one company | `session`, `permission+reason` |
| `identity.SetPin` | `public` | First PIN in a registration or first access | `none` |
| `identity.ChangePin` | `customer` | New PIN with the present one | `session` |
| `identity.AddPasskey` | `customer` | Passkey for the portal | `approve` |
| `identity.RemovePasskey` | `customer` | End a passkey | `session` |
| `identity.PrepareApproval` | `customer` | Content, approval ID, level and methods for a change without money; from a browser for every action, with the question to the own phones (§4.7) | `session` |
| `identity.ListOpenApprovals`, `RequestSecondProof` | `customer` | Questions that wait, and those answered in the last 10 min with their state (`IDN-094`); ask another phone or person | `session` |
| `identity.GetApproval` | `customer` | State of a question that this session has asked | `session` |
| `identity.AnswerApproval` | `customer` | Allow, deny or "This was not me" | `approve` to allow, `session` otherwise |
| `identity.VerifyApproval` | `system` | Check evidence or envelope for one operation, and use the approval | `none` |
| `identity.GetEvidence` | `system` (`engine`) | The evidence again, for the permit after a crash | `none` |
| `identity.CreatePayerCode` | `customer` | Make a payer code | `approve` |
| `identity.CancelPayerCode` | `customer` | End a payer code | `session` |
| `identity.RedeemPayerCode` | `system` (`engine`; `agents` for the purposes without money) | Turn a code into the approval of one action | `none` |
| `identity.ScanWebCode` | `customer` | Connect the app with the browser that shows the code | `session` |
| `identity.StartUssdSession`, `VerifyUssdPin` | `system` (`identity`) | §4.10 | `none` |
| `identity.ChangePhone` | `customer` | Prove a new number and hand it to `parties` | `approve+` |
| `identity.StartRecovery`, `StopRecovery`, `GetRecovery` | `public`, `staff` | Begin, stop, state with missing proofs | `none`, `permission+reason` |
| `identity.GetCodeOwner` | `staff` | The masked name of the person to whom a shown code belongs, with a reason code; a record of each answer (W-0022, P1 9) | `permission+reason` |
| `identity.ConfirmPerson` | `staff`, `agent` | Sign that the person is present | `four-eyes+reason`, `approve` |
| `identity.DecideRecovery` | `staff` | Allow or refuse an item of `recovery_review` | `four-eyes+reason` |
| `identity.CompleteRecovery` | `public` | Set the new PIN and finish | `none` |
| `identity.BlockAccess` | `customer`, `agent`, `staff`, `system` (`trust`, `onboarding`) | Stop all access, where needed with a date for reading. It takes a session, or a pass signed by an active phone key of the person without a session (`TRS-013`, `TRS-014`). Without a session a customer does this on USSD from the own number, with the stop code of `trust`, or through the contact centre | `none`, `permission+reason` |
| `identity.UnblockAccess` | `staff` | Lift a block | `four-eyes+reason` |
| `identity.ExpectPerson` | `system` (`migration`, `onboarding`) | Person who has money before the first PIN | `none` |
| `identity.SetConfirmer` | `staff` | Enter or end an agent who may confirm persons | `four-eyes+reason` |
| `identity.ListConfirmers`, `GetMonitor` | `staff` | Agents who may confirm persons; state of the sign-in without persons: keys with their next change, PIN service, refusals by cause and hour, limits reached | `permission` |
| `identity.GetSecurityState` | `system` | Cooling-off, latest security event, change of SIM, state of the PIN, possible methods | `none` |

## 7. Events

| Event | When | Content |
|---|---|---|
| `identity.signedIn`, `identity.signInFailed` | Session active, on USSD with `view`; refused after a proof was tried | Session, party and device ID, channel, `way`, whether the phone is new; error code |
| `identity.sessionEnded` | A session ended | Session ID, party ID, channel, reason |
| `identity.deviceRegistered`, `identity.deviceRemoved` | A phone became trusted; was removed or blocked | Device ID, party ID, whether it is the first, reason |
| `identity.keyChanged` | An approval key or passkey was added or ended | Thumbprint, party ID, kind |
| `identity.pinChanged`, `identity.pinLocked` | PIN set; PIN locked | Party ID, `pin_way`, channel |
| `identity.recoveryStarted`, `identity.recoveryWaiting`, `identity.recoveryStopped`, `identity.recoveryCompleted` | §3.7; `waiting` again at half of the time | Approval ID, party ID, case, end of the wait, reason |
| `identity.approvalRequested`, `identity.approvalRefused` | A question waits for a person; denied or refused | Approval ID, party ID, subject, end, error code |
| `identity.accessBlocked`, `identity.accessUnblocked` | §3.1 | Party ID, by whom, reason |
| `identity.coolingOffStarted` | It began or was extended | Party ID, cause, end |
| `identity.attemptsSpread` | One phone has tried three numbers, or three phones one number, within an hour; no number is named (`IDN-120`; W-0022, P1 11) | Which of both, session ID, thumbprint of the phone key |

## 8. Errors

| Code | Reason | When | Customer sees |
|---|---|---|---|
| `WLT-1350` | `SIGN_IN_FAILED` | Any cause before the first good proof | The sign-in did not work. Check the details and try again |
| `WLT-1351` | `REFUSED_BY_CHECK` | `risk` refused | This could not be done. Contact the bank and give the reference |
| `WLT-1352` | `PIN_WAIT` | `IDN-007` | Too many wrong PINs. Try again at the time shown |
| `WLT-1353` | `PIN_LOCKED` | `IDN-008` | The PIN is locked. Set a new one with "PIN forgotten" |
| `WLT-1354` | `PIN_TOO_WEAK` | `IDN-005` | This PIN is easy to guess. Choose another one |
| `WLT-1355` | `PIN_USED_BEFORE` | `IDN-005` | This PIN was used before. Choose another one |
| `WLT-1356` | `ENVELOPE_INVALID` | `IDN-003` | The PIN could not be checked. Enter it again. No attempt was lost |
| `WLT-1357` | `PIN_NOT_SET` | No PIN yet | Set a PIN first |
| `WLT-1358` | `PIN_WRONG` | Wrong PIN on a trusted phone or on USSD | Wrong PIN, with the attempts left |
| `WLT-1359` | `PIN_NOT_AVAILABLE` | PIN service or its keys missing | The PIN cannot be checked now. Fingerprint and face still work. No attempt was lost |
| `WLT-1360` | `BIOMETRICS_CHANGED` | `IDN-021` | The fingerprints or faces on this phone have changed. Enter the PIN |
| `WLT-1361` | `SMS_CODE_WRONG` | `IDN-022` | The code is wrong or no longer valid. Ask for a new one |
| `WLT-1362` | `SMS_CODE_NOT_ACCEPTED` | `IDN-023` | A code by SMS is not enough now. Choose another way |
| `WLT-1363` | `FACE_CHECK_FAILED` | No match, or no proof of life | The face check did not work. Try again in good light or choose another way |
| `WLT-1364` | `PASSKEY_INVALID` | `IDN-025` | The passkey was not accepted |
| `WLT-1365` | `PROOF_INVALID` | Enrolment or proof of §4.6 does not hold | This step did not work. Start again or choose another way |
| `WLT-1366` | `PIN_ENTRIES_DIFFER` | `IDN-115` | The two entries are not the same. Choose the PIN again |
| `WLT-1370` | `DEVICE_NOT_TRUSTED` | Not registered for this person, or `IDN-040` | This phone is not registered. Sign in to register it |
| `WLT-1371` | `DEVICE_LIMIT` | `IDN-041` | Choose the phone to be replaced |
| `WLT-1372` | `DEVICE_BLOCKED` | The phone is `blocked` | This phone cannot be used for this service. Contact the bank |
| `WLT-1373` | `TOO_MANY_PERSONS` | `IDN-044` | Too many people use this phone. Use another one |
| `WLT-1374` | `REQUEST_DENIED` | The person asked said no | The request was denied |
| `WLT-1375` | `REQUEST_UNANSWERED` | No answer in time | No answer came in time. Try again |
| `WLT-1376` | `MORE_PROOF_NEEDED` | A proof is missing; its kinds are named | One more step is needed, with the ways to choose from |
| `WLT-1380` | `SIGNED_OUT` | The session ended | Signed out, with the reason. Sign in again |
| `WLT-1381` | `SESSION_LOCKED` | `IDN-055` | Unlock with fingerprint, face or PIN |
| `WLT-1386` | `EXTERNAL_SIGN_IN_FAILED` | `IDN-036` | The sign-in at the bank did not work. Try again |
| `WLT-1387` | `EXTERNAL_NOT_LINKED` | `IDN-036` | This sign-in is not connected yet. Register first |
| `WLT-1391` | `APPROVAL_USED` | `IDN-073` | This was already approved. Check the history |
| `WLT-1392` | `APPROVAL_EXPIRED` | `IDN-073` | The approval has expired. Approve again |
| `WLT-1393` | `METHOD_NOT_ACCEPTED` | Not in §16 | This way is not possible here, with those that are |
| `WLT-1395` | `COOLING_OFF` | `IDN-075` | This is possible again at the time shown |
| `WLT-1396` | `UNDER_REVIEW` | `risk` holds the step | This is being checked. The result follows by message |
| `WLT-1397` | `PHONE_CHANGE_LIMIT` | `IDN-076` | The number can only be changed in a branch |
| `WLT-1400` | `PAYER_CODE_INVALID` | `IDN-083` | The code is not valid. The customer can make a new one |
| `WLT-1401` | `PAYER_CODE_MISMATCH` | `IDN-082` | The code does not cover this. The customer can confirm on the own phone |
| `WLT-1410` | `WEB_SIGN_IN_FAILED` | `IDN-090`, `IDN-091` | The sign-in on the computer was stopped. Load the page again |
| `WLT-1420` | `RECOVERY_OPEN` | `IDN-105` | A recovery is running, with its state and the way to stop it |
| `WLT-1421` | `RECOVERY_NOT_POSSIBLE` | No set is possible | Visit a branch with an identity document |
| `WLT-1422` | `RECOVERY_WAITING` | Wait or review not finished | Access is possible at the time shown, if nobody objects |
| `WLT-1423` | `SAME_PERSON` | `IDN-102` | — (staff) |
| `WLT-1424` | `PERSON_CODE_INVALID` | Code of `IDN-106` wrong, late or used | The code on the phone is not valid. Show a new one |
| `WLT-1430` | `ACCESS_BLOCKED` | `IDN-056`, after a good proof | Access is blocked, with the way to restore it |
| `WLT-1431` | `PIN_IN_DIAL_STRING` | `IDN-112` | Never type the PIN together with the code. Change the PIN |
| `WLT-1432` | `GUARDIAN_NEEDED` | `IDN-130` | A guardian must confirm this |

## 9. Settings

| Key | Default | Bounds | Set by | Change |
|---|---|---|---|---|
| `identity.mode` | `own` | `own`, `external` | Institution | Dated |
| `identity.external` | none | issuer, client and scopes of the bank's own sign-in | Institution | Four-eyes |
| `identity.sessionIdle` | 5 min | 1–15 min; a customer only shorter | Country, Institution, Customer | Live |
| `identity.sessionLifetime` | 30 d | 1–90 d | Country, Institution | Four-eyes |
| `identity.webSessionLifetime` | 12 h | 1–24 h | Institution | Four-eyes |
| `identity.webSignInLifetime` | 60 s | 30–120 s | Institution | Live |
| `identity.signInLifetime` | 30 min | 10 min–24 h | Institution | Live |
| `identity.challengeLifetime` | 2 min | 30 s–5 min | Installation | Live |
| `identity.keyOverlap` | 7 d | 1–30 d | Installation | Live |
| `identity.tokenRate` | 1,000 per minute | 100–100,000, at most 3 times the highest minute of the last 28 days | Institution | Four-eyes |
| `identity.passkeys` | `portal` | `off`, `portal` | Institution | Four-eyes |
| `identity.minAssurance` | `AL2` | `AL1`–`AL3` | Country, Institution | Four-eyes |
| `identity.maxDevices` | 3 | 1–5, at most `devices.maxActive` of the country pack | Country, Institution | Four-eyes |
| `identity.maxPersonsPerDevice` | 2 | 1–5 | Institution | Four-eyes |
| `identity.pinLength` | 6 digits | 4–8; PINs of another length stay valid until changed | Country, Institution | Dated |
| `identity.pinMaxAttempts` | 5 | 3–5 | Country, Institution | Four-eyes |
| `identity.pinWaits` | 1 min after the third, 15 min after the fourth wrong PIN | 1 min–24 h, none shorter than the one before | Institution | Four-eyes |
| `identity.pinHistory` | 5 | 3–12 | Institution | Four-eyes |
| `identity.pinWeakList` | List of the release | can only be extended | Institution | Four-eyes |
| `identity.pinPadOrder` | `fixed` | `fixed`, `random` | Institution, Customer | Live |
| `identity.smsCodeLifetime` | 5 min | 2–10 min | Institution | Live |
| `identity.smsCodeTries` | 3 | 3–5 | Institution | Four-eyes |
| `identity.simChangeWindow` | 7 d | `sim.coolingHours` of the country pack – 30 d | Country, Institution | Four-eyes |
| `identity.simCheckMissing` | `stronger` | `accept` only where `sim.swapCheckRequired` of the country pack is false | Country, Institution | Four-eyes |
| `identity.coolingOff` | 24 h | `devices.newDeviceHours` of the country pack – 14 d | Country, Institution | Four-eyes |
| `identity.approvalLifetime` | 2 min | 30 s–5 min | Institution | Four-eyes |
| `identity.requestLifetime` | 24 h | 1–72 h; questions to another person, and after a review | Institution | Live |
| `identity.payerCodeLifetime` | 10 min | 2–30 min | Institution | Four-eyes |
| `identity.payerCodeLength` | 6 digits | 6–10 | Institution | Four-eyes |
| `identity.payerCodeTries` | 3 | 1–3 | Institution | Four-eyes |
| `identity.confirmers` | `staff` | `staff`, `staff_and_agent` | Country, Institution | Four-eyes |
| `identity.agentConfirmationsPerDay` | 5 | 0–20 per agent | Institution | Four-eyes |
| `identity.confirmationLifetime` | 30 min | 10–120 min | Institution | Live |
| `identity.recoveryWait` | 24 h | 12 h–14 d | Country, Institution | Four-eyes |
| `identity.objectionLifetime` | 7 d | 1–30 d | Institution | Live |
| `identity.recoveryLifetime` | 14 d | 3–30 d, at least twice `identity.recoveryWait` | Institution | Four-eyes |
| `identity.attemptLimits` | Per hour: 10 for a number, 20 for a phone, 300 for a network address; for the cell 5 times its usual number | 5–50, 5–100, 50–10,000, 2–20 times | Institution | Live |

The life of a token (5 min) and of a pass (60 s) are fixed by [proofs](../contracts/proofs.md).

## 10. Permissions

| Permission | Allows | Operations |
|---|---|---|
| `wallet.identity.view` | See access, phones, sessions, recoveries and signals of a customer | `identity.ListDevices`, `ListSessions`, `ListSecurityEvents`, `GetRecovery` |
| `wallet.identity.end_session` | End sessions, remove phones | `identity.EndSession`, `RemoveDevice` |
| `wallet.identity.block` | Block access | `identity.BlockAccess` |
| `wallet.identity.unblock` | Lift a block, as one of two | `identity.UnblockAccess` |
| `wallet.identity.recover` | Start or stop a recovery | `identity.StartRecovery`, `StopRecovery` |
| `wallet.identity.code_owner` | See the masked name behind a code that a person shows | `identity.GetCodeOwner` |
| `wallet.identity.confirm_person` | Confirm a person who is present in a branch | `identity.ConfirmPerson` |
| `wallet.identity.review` | Decide items of `recovery_review` | `identity.DecideRecovery` |
| `wallet.identity.confirmers` | Enter or end agents who confirm persons | `identity.SetConfirmer`, `ListConfirmers` |
| `wallet.identity.monitor` | See keys, PIN service, refusals and limits, without persons | `identity.GetMonitor` |

## 11. App pages

| Plugin / page | Purpose | Guard | Special states |
|---|---|---|---|
| `security` / `devices` | One card for each phone and session; rename, remove, sign out elsewhere, login history | signed in | Largest number reached; cooling-off and quiet period with their ends |
| `security` / `sign_in_methods` | State of PIN, finger or face, passkeys; opens the pages of `access` that change them | signed in | PIN locked; finger off because two persons use the phone |
| `access` / `start` | Language; sign in, register, recover, help, "Stop everything" (`TRS-014`) | none | Offline; text of the service level; app too old |
| `access` / `phone_number`, `sms_code` | `PhoneInput`; `OtpInput` with time left and "Nobody may ask for this code" | none | Not accepted after a change of SIM |
| `access` / `sign_in`, `app_lock` | Finger or face at once, "Use PIN", "PIN forgotten", "Stop everything" | none | Two persons on the phone: choice of person, PIN only; bank's own sign-in not reachable |
| `access` / `pin_choice` | Rules for a new PIN; opens the secret input twice, and once more for the present PIN | none, or signed in | Entries differ; attempts left; waiting time; locked; too easy; not available |
| `access` / `further_proof`, `waiting_for_phone`, `face_check` | Ways that are possible, each with its duration; model of the phone asked; guidance and camera | none | Denied; no answer; no consent; only a branch is left |
| `access` / `in_person` | `QrCodeView` and digits for staff or agent, document to bring | none | Code late |
| `access` / `device_ready` | Name of the phone, offer of finger or face, lower caps with their end | signed in | Choose the phone to replace |
| `access` / `second_proof`, `request` | Ways for the second proof; the question of another phone or browser, below | signed in | Below |
| `access` / `web_code` | `QrScanner`, then browser, place, time and three numbers | signed in | Code late; wrong number |
| `access` / `payer_code` | Purpose, ceiling (`MoneyText`), outlet, digits in groups, `QrCodeView`, countdown | signed in | Hidden while the app is locked, never stored; used; over |
| `access` / `phone_change` | Old number masked, new number, code, day on which it takes effect | signed in | Cooling-off; largest number of changes |
| `access` / `role_choice` | Own account, outlets, shops, companies, children | signed in | Relation ended |
| `access` / `recovery_start`, `recovery_state` | Four cases in plain words; below | none | One is already open; stands still at this service level |
| `access` / `session_ended`, `blocked`, `not_safe` | Reason in words, what still works, the way back | none | Read only, with its end |

The plugin `access` is part of the installed app, so that its pages open without a connection. All its pages are marked `secure`. It uses the functions of the platform ([platform integration](../platform-integration.md) §6): the session is started, renewed and ended with the operations of this module, and a PIN is typed only into the secret input.

**Confirmation.** No page of a plugin shows it. The sheet of the runtime shows title and every row of the content, then asks for finger or face, or for the PIN with dots and an own pad. The confirm key says what happens ("Send 500.00 ETB"). A warning of `trust` comes on a page before it. The page that opened the sheet shows its result: attempts left, waiting time, locked, content expired with a new one to look at, second proof needed with its ways, offline: nothing can be confirmed or stored for later.

**`request`.** One sentence says what is asked ("Somebody wants to register another phone"), then model or browser, city and country, time, countdown. "This is me" leads to the confirmation, then to "The computer finishes it" until the state is final (`IDN-094`); "No" denies; "This was not me" blocks access at once without a PIN. Questions count towards `identity.attemptLimits`, so that nobody can tire a person with them.

**`recovery_state`.** A `StatusTimeline` with every step and the end of the wait, the missing proofs, "Stop" always in view. It opens without sign-in on the phone of the recovery and on every registered phone.

On USSD, in the order of [reach](reach.md) §15: PIN for private pages and for each action, change of PIN, payer code, new PIN after a confirmation in person; without a PIN emergency stop, blocking a card and the own access.

## 12. Portal pages

- Access of a customer: phones, sessions, signals, recoveries; block, end, remove, start or stop a recovery. No PIN and no code is shown anywhere.
- Confirmation in person: scan the code of the customer's phone, compare the document, two signatures.
- Queue `recovery_review`: case, proofs with their results, reasons of `risk`; allow or refuse with two signatures.
- State of sign-in: keys with their next change, PIN service, refusals by cause and hour, limits reached.

Specification: [operations portal](../ui/operations-portal.md); sign-in of companies: [business portal](../ui/business-portal.md).

## 13. Acceptance examples

| ID | Given | When | Then |
|---|---|---|---|
| `IDN-002/a` | The PIN `738291` confirms a payment of ETB 500.00 | Memory, traffic, logs and tables of `identity`, `api` and the platform are searched | `738291` is found nowhere |
| `IDN-003/a` | An envelope was used at 10:00:00 | A taken-over `identity` sends it again for another request, and another one made for ETB 100.00 with the hash of ETB 9,000.00 | Twice `WLT-1356`; no PIN is compared, the counter is unchanged |
| `IDN-006/a` | Counter 0, delivered settings | 20 wrong PINs arrive at the same moment on two instances | 3 are compared, the counter is 3, 17 receive `WLT-1352` |
| `IDN-058/a` | **An attacker owns `identity`** | He makes 200 sessions of customers and signs tokens for them | No pass has the signature of a phone, so every part refuses. The watch finds sessions without evidence and stops the instance within 5 s |
| `IDN-079/a` | **An attacker owns the part `business`** and changes the page of a company user | The page shows ETB 12,000 to a supplier; the attacker asks for ETB 900,000 to an account of his own | The phone shows ETB 900,000 and the true receiver. Without the confirmation of the person nothing is signed |
| `IDN-027/a` | The same attacker | He hands his own keys to the guard as new phone of a customer | The guard refuses: no PIN proof names them. The customer's keys stay; no money leaves |
| `IDN-014/a` | The same attacker | He asks the PIN service for a new PIN with "recovery approved", an old signature of the customer's phone and an invented face statement | `WLT-1365`; the PIN is unchanged; the watch has a signal within 1 s |
| `IDN-013/a` | **An attacker owns the PIN service** | He signs PIN proofs for 1,000 app customers | `identity` refuses each: the signature of the phone key is missing. The watch reports PIN proofs without a call within 5 s |
| `IDN-028/a` | **An attacker owns the gateway of the platform** | He states `AL3` and "confirmed" for his phone in the name of a customer, and repeats a recorded call | The first call has no signature of the customer's phone, the second a used nonce: both are refused |
| `IDN-023/a` | **SIM swap:** the SIM changed 2 d ago; the attacker has the number and the PIN | He signs in on his phone | `WLT-1362`, no SMS; offered are old phone, branch, agent, or face check with 24 h of waiting. The owner is told at every address |
| `IDN-107/a` | **A deep-fake call:** voice and picture of a customer ask the help line for a new PIN | The member of staff believes it and starts a recovery | It stays `proving`: no operation takes the call as a proof. Offered are a branch or the registered phone; the customer is told |
| `IDN-094/a` | A person says yes on the phone to a payment; the computer has lost its connection | 2 min pass | The phone changes from "The computer finishes it" to "The computer did not finish it. Nothing was sent"; no movement exists |
| `IDN-073/a` | One content for a new payee, with valid evidence | Two requests with different keys arrive in the same millisecond on two instances | One is carried out, the other receives `WLT-1391`; one row of `evidence` exists |
| `IDN-072/a` | A quote of ETB 500.00 for one payee | Evidence arrives whose content names another payee | `WLT-0012`, no movement; the watch learns that the content differed |
| `IDN-078/a` | The engine stopped after `identity.VerifyApproval`; the movement is `authorised` | It asks for the evidence now, and again after the movement is `completed` | First the evidence, recorded; then `WLT-0005` |
| `IDN-008/a` | Three wrong PINs in the app, two on USSD, each after its waiting time | The right PIN is sent in the app | `WLT-1353`; the finger on the trusted phone still signs in |
| `IDN-031/a` | A stranger knows a phone number and has no other proof | He sends 10 PINs for it from a new phone | None is compared, the counter is 0, 10 times `WLT-1376` |
| `IDN-033/a` | A deceiver registered a phone at 08:00, which replaced that of the owner | The owner answers "This was not me" on the old phone at 11:00:00 | Access `blocked`; a payment of the deceiver at 11:00:05 is refused |
| `IDN-075/a` | A second phone was trusted at 15:00 | The person asks for a higher own limit at 18:00 | `WLT-1395` with 15:00 of the next day |
| `IDN-081/a` | A code for `cash_out`, ceiling ETB 1,000.00 | Two outlets redeem it at the same moment for ETB 900.00 each | One approval exists; the other outlet receives `WLT-1400` |
| `IDN-091/a` | A deceiver sends a customer a picture of a QR code | The customer scans it, has no page with a number and chooses one | `WLT-1410`; the browser receives no session |
| `IDN-103/a` | A recovery is `ready`; the person has 2 other phones and 3 sessions | The process stops after the PIN service has set the PIN | After the restart 2 phones are `removed`, 3 sessions `ended`; cooling-off and quiet period run |
| `IDN-113/a` | A taken-over platform gives the gateway the content of a payment to `+251911223344` and starts a movement to another number | The customer reads the page, enters the PIN on USSD | The PIN proof has the hash of the content that was shown: `WLT-0012`, no movement |
| `IDN-114/a` | A taken-over `identity` knows the PIN of a person and a running USSD session | It seals this PIN itself for the content of a payment of ETB 100.00 | `WLT-1356`: the statement of the USSD gateway is missing; no PIN proof, no movement |
| `IDN-115/a` | A person changes the PIN in the app | A taken-over `identity` hands the genuine envelope with the present PIN to the PIN service, with an envelope of its own for the new one | `WLT-1356`; the present PIN stays valid |
| `IDN-115/b` | A person chooses `738291` and types `738219` the second time | The PIN service opens both envelopes | `WLT-1366`; no PIN is set, no attempt is counted |
| `IDN-124/a` | A stop order `party:` with another reason than `own_stop`, for a customer with a running session | It arrives at 09:00:00 | From 09:00:01 every request receives `WLT-0018`; `identity.UnblockAccess` does not open the access |
| `IDN-125/a` | The PIN service stops for 10 min | One customer confirms with a finger, one with the PIN | The first payment goes; the second gets `WLT-1359` and loses no attempt |
| `IDN-125/b` | `identity` stops at 12:00:00 | A signed-in customer reads the balance and sends ETB 100.00 | The balance is shown until the token ends, at most until 12:05:00; no movement exists |

## 14. Decisions taken here

| Decision | Reason | How to change it |
|---|---|---|
| `identity.StartUssdSession` and `VerifyUssdPin` are open to `system` (`identity`) only, not yet to the `api` program for the USSD server | The interface generator knows no caller that runs no module; the narrower list refuses more | Teach the generator the parts of module-map §4, then name `api` again |
|
| The PIN service checks the proofs of a recovery and of a new phone itself | Otherwise a taken-over `identity` could make phones for people whose PIN was stolen | ADR |
| Finger, face or PIN on a registered phone are two factors; `movement` decides whether an amount needs `approve+` | Nobody is asked twice without need | `movement.approvalRules` |
| The cooling-off belongs to the person, not to the new phone | A deceiver would otherwise go on by USSD or in the portal | `IDN-034` |
| A locked PIN does not stop finger or face on a trusted phone | The guesses of a stranger must not take the wallet from its owner | `IDN-008` |
| A replaced phone may still answer "This was not me" | The victim often holds only this phone; the answer can block, never open | `identity.objectionLifetime` |
| Passkeys open the portal and never release money | They are copied between devices, and [proofs](../contracts/proofs.md) knows no such evidence | ADR |
| Removing, ending and blocking need no confirmation | What takes away must never be delayed; the way back is protected | — |
| A role is a session of its own | A token of the old role ends within 5 s | — |
| A recovery is an approval, and a payer code belongs to the approval that made it | One place for evidence, no further kind of ID | — |
| Steps held by `risk` wait in `recovery_review`, also when they are no recovery | One queue and one training for everything that concerns access | New queue in `operations` |
| The target time of a sign-in is set here | [Quality](../quality.md) names none | Move `IDN-030` there |
| A key of the ceremony list holds `wallet.staff.administer` and no other right in the PIN service; the list names at least four persons | The list names no right (proofs §4), and without one no further key could ever be entered; `STF-061` renews it for missing access administrators | [W-0026](../adr/w-0026-answers-from-the-documents.md) |
| The PIN service refuses a lift that a person proves with own evidence; the stop stays until two staff persons lift it | Not built yet: the person signs the act `change` (proofs §2.1) | [W-0026](../adr/w-0026-answers-from-the-documents.md) |
| A lift of the whole cell leaves the service level that it names | Otherwise a lift to `safe` would open the cell completely | guard module |
| For an unknown person, a waiting time and a lock the service carries out the Argon2id work of a comparison | The time of the answer must not say which it is | ADR |
| The database lets no phone become trusted without a phone key that has its hardware proof and enrolment, also after a registration | A module that skips the check must not get a trusted phone | Migration of the module |
| A block or a closing ends every session of the person, a refused key removes its phone, and both happen in the transaction of the change; `read_only` keeps the sessions | `IDN-056`, `IDN-027`: nothing may stay open between two steps | Migration of the module |
| The event `identity.keyChanged` names the thumbprint as 64 hexadecimal characters | The interface types it as a hash | Type word in `identity_events.proto` |
| `RenewToken` and `SignOut` have no sample of a second request; the test of the fake expects exactly these two findings of the suite | Their requests are empty, so no other content exists | Let the suite of `kit/contract` pass over empty requests |
| `identity.RenewToken` is refused with `WLT-1430` also while access is `read_only`; the person signs in again to read | `IDN-057` asks for open access; `IDN-056` keeps sign-in and reading | Say in `IDN-057` which states renew |
| A session is locked when its last token is older than `identity.sessionIdle`; the app renews before its token ends | The module sees a running app only through its requests for tokens | `IDN-055` |
| An unlock confirmation names the session, ends at most 5 min ahead and counts once, as does the confirmation of a sign-in | Otherwise a confirmation that was kept could unlock later | `IDN-055` |
| The pass of another person, key or phone on a session ends it with the reason `risk` | `IDN-040`; no closer reason is in the list | §3.4 |
| `identity.SignOut`, `EndSession` and the other operations whose counts stay after a refusal are declared as acting operations and commit their own transactions | `IDN-040` needs the end to stay although the request is refused | Declare them as writing operations and give up what a refusal keeps |
| `identity.CreatePayerCode` binds a code only to an outlet or merchant that the part which owns it knows; no answer is refused | `IDN-080`; an identifier of the right form proves nothing | Bind any identifier of the right form |
| A passkey is read only as the one fixed form of an attestation object with the attestation `none` and an ES256 key (W-0022, P1 no. 1) | A general reader is more that can be attacked | A library for the format |
| A counter that does not rise ends the passkey only when the answer names the number of this sign-in | An old answer read on the way would otherwise end it | End it at once |
| `identity.SignOut` of a session that ended otherwise than by its own sign-out answers `WLT-1380` with the reason; `EndSession` of a session that is not the own one answers `WLT-0004` | Nothing is reported as done that was not done | Answer success |
| `identity.SetConfirmer` enters only a person who has access; it enters agents also while `identity.confirmers` is `staff`, and they are not accepted until then | `IDN-106` speaks of acceptance | Refuse the entry too |
| `identity.BlockAccess` with a pass of a phone key alone counts only for a trusted or limited phone whose key the guard has entered | `TRS-013`; a phone that is not trusted yet may be the one of a thief | Take every phone that is not removed |
| The form of the proofs `branch` and `review` for the PIN service stands in [proofs](../contracts/proofs.md) §3 | `IDN-101`, `IDN-102` | The reading side is tested once the PIN service is built |
| A key for tokens signs only once a list has held it for `identity.keyOverlap`, without an exception; staff reads the setting too. A first installation and a break-in without a ripe reserve sign nobody in for that long. A reserve is a second ripe key; while there are fewer than two, the program says which is missing and raises `key_refused`, as no signal of its own is in the table | `IDN-051` | No sign-in for `identity.keyOverlap` in these two cases |
| The end of a key after a break-in also stops every token for a session from before it | `IDN-051` | Leave the renewal open |
| `ListSessions` and `EndSession` refuse `business` and everything with `acting_for` | Sessions for companies, outlets and shops are not built (`identity.SwitchRole`) | Build `SwitchRole` |
| A new phone waits with its sign-in; its row is written `registered` and made `trusted` in one transaction, after all proofs, not at `identity.RegisterDevice` | Nobody is looked up before the proofs, so that every number gets the same answer and a stranger writes nothing about a person | Look the person up at `RegisterDevice` |
| Only the set code by SMS, face check and PIN is accepted so far; `old_phone`, `branch`, `agent` and `wait` are refused | What cannot be checked does not count | Build `AnswerApproval`, `ConfirmPerson` and recovery |
| Until the snapshot of `configuration` brings them, the approved releases are a file of the program (`releases.file`) with the signature of the release line beside it; its first line names cell and environment. Without the file none is approved; a file that does not hold keeps the program from serving. A stopped release is taken out of the file and takes effect at the next start | An unsigned or foreign list would let a plugin that nobody approved confirm a phone | Take the releases from the snapshot |
| The one-time code leaves as `message.Send` with `template_key` `identity.code` and a value `purpose` (`sign_in` or `phone_change`); the key of the call is keyed with a secret of the program, so that a repeat has one key. Without `messages.address`, or with any answer but a complete yes, nothing counts as sent | A key derived from the code alone would give the code to whoever reads the stored key | Nothing |
| `sim_status` is asked as `connector.CallDirect` `GetSimStatus` of the connector named by `sim.connector`, with the key of contents in `connector-content`; every check has its own request key. `not_known`, an answer without a date or a band, and an unknown band are no answer; a band up to 30 days counts as changed now; `inactive` counts as changed | A stale or unclear answer must not let a code pass | A number whose SIM changed longer ago than the window but within 30 days waits longer |
| A block while access is `read_only` ends the sessions and leaves the state | §3.1 draws no way from `read_only` to `blocked` | Draw it in §3.1 |
| A block ends sessions and open sign-ins, not the phone keys; while it lasts no operation accepts them, and every part learns the person from `identity.WatchEnded` | `identity.UnblockAccess` has to be able to open again | End the keys and ask for a new enrolment |
| The database holds at most 5 trusted phones for a person and shortens no cooling-off | The limits of §9 must hold also against a faulty program | Migration of the module |
| Without an answer of the guard a new phone gets its session; its keys count for no confirmation until the guard has entered them | A session confirms nothing (`IDN-027`) | Refuse the sign-in instead |
| City and country of a phone stay empty | No part gives them yet; unknown stays unknown | Take them from the gateway |
| The end of the keys of a removed phone is a job `identity.EndPhone` without a limit of attempts; `RemoveDevice` itself calls no other part | `IDN-042`: a phone that is offline or a part that does not answer must not lose the end | — |
| `VerifyApproval` checks signature, release and content itself with the types of `wallet/proofs`, as `Evidence::verify` does | That function takes the typed facts, which only the acting part has | `wallet/proofs` offers the check against the bytes of a content |
| No person counts as second person; `approve+` needs another kind of proof or another phone of the same person | No right of another person to decide is stored yet | Build the rights of second users, guardians and trusted persons |
| `GetEvidence` answers only under the purpose `permit`. The register of purposes has none of this name, so every call is refused with `WLT-0005`; what it would read is kept and closed as before | `IDN-078` | Register the purpose for `movement`, then the permit after a crash can read |
| The check of a sealed PIN for `movement` verifies the signature of the enrolled phone key over the signed bytes before the PIN service is asked | `PRF-015`; a request without it costs no attempt | — |
| The copy for the person is encrypted with a key derived from the secret of the module and the person; the copy for the watch is HPKE (DHKEM P-256, HKDF-SHA256, AES-256-GCM) with `info` `wallet evidence 1` and the approval ID | §2.5 names no form, and no key of a person can be erased yet | Keys of persons in `consent` |
| A payment is not prepared from a browser, and no phone is asked about one: only the hash of its content is kept | §2.5 and the question to a phone, which has to show the content, disagree | Say in §2.5 where the content of such a question stands |
| Without the signature of the other phone, kept by `VerifyApproval` under the operation `identity.AnswerApproval`, an allow is refused | The request of `AnswerApproval` carries no evidence | Add it to the request |
| The platform names the physical phone of a key; a phone that it does not name is not counted, and one that has a name keeps it. The database never lets a phone serve more than 5 persons | `IDN-044` with `IDN-028`: the name can only take away | Require a name at registration |
| The program that joins the modules translates `pin.CheckPin` of an envelope from a phone and `pin.EndPhone` to the PIN service; every other operation of `PinApi` is refused as a feature that is off, and a check that cannot be translated is refused | Nothing else is part of the first payment, and an untranslated answer must never read as a yes | Translate the further operations with their parts |
| `VerifyApproval` answers a blocked person with `WLT-1430` only once every proof holds, and with `WLT-0012` otherwise; nothing stored is answered meanwhile | `IDN-056` with "after a good proof" (§8) and `IDN-072` | — |
| `SendCode` for a new number is refused (`WLT-0012`): the operation is `public` and carries no session, so `ChangePhone` finds no code | Nothing may bind a code to a person without a session | Declare `SendCode` for `customer` with `session` as well |
| The digits and the scanned value of a payer code follow from a stored random number and the secret key of the module; only keyed hashes of them are kept | A repeat shows the same code, and the database holds nothing that opens it | — |
| `movement` redeems codes for cash and payments, `agents` the others, each for an operation of its own list; each try counts for the outlet or merchant and its phone with the limit of a phone, and for the number with that of a number | §6 names the callers; no own limit for outlets is set | Name the limits in `identity.attemptLimits` |
| While the PIN is locked or ended, no payer code is made or redeemed; without an answer of the PIN service none is either | `IDN-008`; no event tells this module of a lock | An event of the PIN service |
| `RedeemPayerCode` commits its own transaction | A counted try must stay when the answer is a refusal | Declare it as an acting operation |
| `CancelPayerCode` of a used code answers `WLT-1400` | The person must not believe that the code was stopped in time | — |
| A recovery names its person only by a face check, by the start of staff, or, on a registered phone, when its code is confirmed; a code of a new phone before that is refused | `ConfirmPerson` carries no person, so the confirmer cannot know whose record the code belongs to | Let the request name the person, or say how the record is found |
| A start without a sign-in looks nobody up; `WLT-1420` comes when the person is named, or at a start by staff | `IDN-121` | — |
| Sets with `pin`, `own_phone`, `old_phone` or `linked` are not offered; a forgotten PIN needs the registered phone | No content of a recovery for these proofs; the USSD way is not built | Add the acts to the proofs contract |
| The keys of a new phone are confirmed by `confirmation` of `CompleteRecovery` over `phone_add` of the recovery, compared by `pin.CheckPin` after `pin.SetPin` | A `phone_add` outside a registration has no `hash` ([proofs](../contracts/proofs.md) §2.3, §3) | Contract of the PIN service |
| A stop after the waiting began, or while the completion runs, blocks the access; before that it only stops; a completed recovery is ended by `BlockAccess` | `IDN-101`; the new PIN may be set already | — |
| Staff start only `forgotten_pin` and `blocked_access`; the own number confirms only a person without a registered phone and a recovery without a new one | `IDN-100`, `IDN-106` | — |
| A recovery collects its evidence in its own tables, not in `approval` | An approval ends after 5 min, a recovery after days | — |
| The guardian is asked over `phone_add` of the keys of the child's phone, `for` the child, and signs with the approval key; the yes counts for these keys, within `identity.requestLifetime`, once, and only while the guardian's access and phone may act | `IDN-130`; the child signs first without knowing the person, so both cannot sign the same bytes | Name the content of the guardian in proofs §2.1 |
| A pack that forbids `device` is refused: `approve+`, the question of a browser and the guardian's yes have no other way. The lists of the country, its base and its places are checked together | `IDN-131` | Accept the PIN as the answer to such a question |
| `identity.SetPin` is built for the sign-in by number on a new phone: the code and the face check are needed also where the PIN service asks for neither; the first entry is over `pin_new`, the second over `pin_again` of that session, both signed by the phone key. It trusts no phone: `CompleteSignIn` of the same sign-in does that, with the PIN | A content `phone_add` names the first envelope only at a registration ([proofs](../contracts/proofs.md) §2.3), whose reference this module does not have; a PIN alone opens nothing | Build the registration of `onboarding` and the first PIN on USSD |
| The PIN service gets proofs only for a person who is `expected` or has a guardian, and judges the set itself. No confirmation in person counts for a sign-in yet, so such a first PIN is refused by the service | `IDN-014`, `IDN-130`: the word of `identity` does not count | Let `ConfirmPerson` confirm a sign-in |
| A word of `risk` other than `allow`, `challenge`, `hold` and `refuse`, and an answer after `risk.decisionDeadline`, are no answer and take `risk.missingAnswer` | `IDN-122`: silence is never `allow` | — |
| A challenge that cannot be met is not met: a new phone is not trusted (`MORE_PROOF_NEEDED`), a recovery goes to review, a sign-in on USSD or in the portal gets `WLT-1351` | No further proof is accepted there, so the next stricter outcome holds (risk.md §4.1) | Accept a further proof on these ways |
| A challenged sign-in of the app is kept, and the database opens it only with the other proof, also when `risk` allows later | §4.9: one more proof that this sign-in did not use | — |
| A held new phone and a held change are items of `recovery_review` that `identity.DecideRecovery` decides (W-0022, P1 10). A release lifts the hold once, within `identity.requestLifetime`, for the same person and the same phone key or the same operation and request; it opens nothing: the held approval ends and the person confirms anew. A refusal holds as long. Neither member of staff may be the person or a relative, also for a recovery | No operation may act for the person; a confirmation that was held for hours proves nothing of the present | Open the held approval with a longer end |
| Questions are listed and answered in the app only. A browser that cannot be named is not asked about (`WLT-0010`). The questions of a session that ends are `cancelled` | `IDN-079`, `IDN-094` | — |
| `risk` is not told city, country or the times of the SIM | The module stores none; unknown stays unknown | Keep the answer of `sim_status` with the session |
| Stop orders and level are asked through `Outside` before and after what gives access, also before the own lists are read; no answer within 1 s gives nothing (`WLT-0010`). Blocking, ending, removing, stopping, cancelling, signing out and a no never ask | `IDN-124` | — |
| A stop order ends the sessions at the next request of the person, and when the program calls `stop_arrived` | The module reads no stop orders of its own | The program joins the orders of the watch to it |
| At `safe` and below a recovery is neither started nor moves on; what else a level forbids is refused by the part that does it | §4.11 names new phone, new PIN and higher limit for this module | — |
| A code of a stopped payer, or of one whose stop orders cannot be read, answers like any code that does not work and is not spent | A merchant learns nothing about the person before a good proof | — |
| `pin_locked` is noted when the PIN service first answers `WLT-1353`, once until a new PIN; `envelope_refused`, `evidence_refused` and the SIM signals once for each cause | The lock happens in the PIN service; a repeat is no second event | An event of the PIN service |
| A refused number is looked up and noted for its person; for a number of nobody a row without a person is written | `IDN-121`: both take the same time | — |
| The module counts the tokens of each minute in its database before the key service is asked. New sign-ins stop at four fifths of `identity.tokenRate`, renewals at the rate; the first refusal of a minute writes `token_rate_reached` | `IDN-059`: renewals go first also in a flood | Reserve what renewed in the minute before |
| The level of the assertion is read on each request with a session of a phone and only takes away: a trusted phone below `identity.minAssurance` is `limited`, a later assertion that reaches it gives back only that. A limited phone confirms nothing (`WLT-0015`) and makes no payer code for money | `IDN-028`, `IDN-043` | Let it confirm changes without money |
| A failed check of a confirmation is `evidence_refused`, the no of a person `approval_refused` | §15 | — |
| Where no phone waits, `content` of a recovery names the recovery | The field is required; no signature check accepts it | Make the field optional |
| A passkey whose counter does not go up is refused, also one that always answers 0 | A counter that stands still cannot be told from a copy | Allow 0 after 0 for authenticators without a counter |
| A session of a browser has `way` `key` after a passkey and `code` after the scanned code | The token names how the person signed in | Say it in §4.8 |
| A child gets no passkey, no session in the portal and none on USSD | No rule gives a child these channels without the guardian | Say in §4.8 and §4.10 what a child may do |
| `CompleteSignIn` after a scanned code is refused with `WLT-1410` until the request layer says that the request is signed with the browser key of the start | A public operation carries no proof to the module, and an unknown answer is no yes (§4.8) | The request layer hands the proof of the key to the operation |
| A code is not scanned while `Outside` cannot name browser and place | A person is never asked about a browser that cannot be shown (`IDN-091`) | None |
| The removal of a passkey ends every session that a passkey opened | A step to more protection | Keep the passkey with its session and end only those |
| A sign-out on USSD ends the session of the same person without a key to compare | A session on USSD has the ID of the operator's session and no key | Name in `proofs` what such a request carries |
| The usual number of a cell is a setting of the module (1 000 an hour); counted are sign-ins by number and of phones that are not known, never of trusted phones | `identity.attemptLimits` names no usual number (`IDN-120`) | Count it from the past weeks |
| A forbidden word `document` also forbids confirmations in a branch and by an agent, `device` a signature of a phone; a pack that leaves one case of a recovery without a set is refused (`check_factors`) | `IDN-131` names the words, not their reach | Name what each word forbids |
| A phone of `identity.RegisterDevice` is counted by its phone key | No ID of the phone exists before it (`IDN-120`) | An ID from the platform |
| The request layer takes the network address only from a program at the edge, as 64 hexadecimal characters of a keyed hash (header `wallet-network`); the module hashes it again under its own key. Without it all such callers share one count of an address. The count of an address, of a browser key and the pairs of phone and number are forgotten after their hour | W-0022 P1 12; not knowing gives no more room (`IDN-120`) | The edge programs must send the header |
| `risk` is told at the third different number of one phone key and at the third different phone key of one number within an hour, once; both meet only at `identity.RegisterDevice`. A trusted phone is counted by neither the address nor the cell | `IDN-120` says "many" and names no number | A setting; count at sign-ins without a phone key |
| The state of the PIN in an access is absent while the PIN service gives no answer (incompatible only for readers that require it) | A block and a removal are never refused for a missing part (`IDN-124`) | A value `unknown` |
| `identity.GetSecurityState` names only `approval_key` and `pin`, only for an open access, and refuses while the PIN service is silent | §6 does not say when another phone, another person or a payer code is possible | Name them |
| An answer that holds a token, code, challenge or content to sign is never stored, also not sealed: a repeat after the end gets `WLT-0008`. These are `StartSignIn`, `AddProof`, `CompleteSignIn`, `GetChallenge`, `SwitchRole`, `RegisterDevice`, `PrepareApproval`, `ScanWebCode`, `StartUssdSession`, `VerifyUssdPin`, `StartRecovery`, `StopRecovery`, `CompleteRecovery` | A stored token or content is a second place to take it from; `StartSignIn` is `public`, and its ID binds the calls that follow | Say in contracts/types.md §6 what a repeat of each gets |
| `RenewToken`, `CreatePayerCode`, `RedeemPayerCode`, `VerifyApproval`, `GetEvidence` decide a repeat themselves after the first request has ended | §4 says what a repeat gets; each checks access and approval again, which a stored answer would pass by | — |
| Another session or channel of the same person that uses a key is refused with `WLT-0007` | A key is one intention of one session; nothing is carried out twice and no answer is handed on | Name the session in contracts/types.md §6 |
| A caller that is `public` is known by the cell alone; the request has to hold the same content, so that who asks must know the sign-in or object | The declaration knows nothing else of them | — |
| A request that did not end holds its key for 30 s; then the same content runs again, as a first request would. `UnblockAccess` and `SetConfirmer` never run again by themselves: staff ask anew | A stop of the program must not block a person for 7 days | ADR |
| On a phone, `AnswerApproval` allows only with a signature that `VerifyApproval` has kept for this question; the approval of the call alone allows nothing | Without a kept signature nothing is granted | Say who keeps the signature of the call |
| How the session of another person ended is not told: `WLT-1370` | A pass for somebody else's session learns nothing | — |
| A part that was away goes on only from a list more than 10 min old; lists are kept 20 min and hold at most 48 KiB and 1,000 ends; a part fetches them on its certificate alone, without a purpose rule or a record of success | `IDN-054`, proofs §2.4: a list is what every part needs before it can judge any call | Ask for a purpose rule per part |
| The bank's own sign-in is built for a browser only (`path` `external`): the start names the key of the browser, the address carries state, nonce and the S256 challenge, `AddProof` takes code, state and the value of PKCE, `CompleteSignIn` is signed by that key. The app's flow is not built. | A session on a phone also needs its phone, which `AddProof` of this way does not name | Build the app's flow with its phone |
| Tokens of the bank are checked against keys that the program is given, each with one algorithm (`ES256` or `RS256`); no key is fetched at run time. `iat` may be 10 min old at most, clocks may differ by 1 min, a bank that has not answered after 5 s has not answered. | A key that the token or the answer names by itself is never trusted | The program's keys |
| `external_link` keeps a keyed hash of the subject, never the subject; a code of the bank is kept as a keyed hash and counts once, whatever came of it, and one sign-in takes one code. | Stricter than §2.8 asks | A migration |
| No operation of the document enters a link, so in a running system every person is without one (`WLT-1387`) until one is named. | Who links a person decides who can sign in as that person | An operation in §6 that links a person |
| A PIN typed on USSD is taken by `VerifyApproval` as a sealed PIN with the statement of the gateway and no signature: for the content that the acting part has sent, on the session that the person has dialled, asked of the PIN service with `approve`. Acts that proofs §2.1 keeps off USSD are refused, and so is `AnswerApproval`. | The gateway writes the page, the acting part the content; only the same bytes pass | — |
| Under `approve+` a PIN typed on USSD counts only together with a second proof that is already there or comes in the same request; alone it is refused with `WLT-0012`, not kept. | A proof that waits is kept with its phone, and USSD has none | A column that lets a waiting proof stand without a phone |
| The program of `identity` asks the watch orders for `party:` and `key:` (the key as the module names it) and the level; a key whose scope cannot be written gives no answer. The reason decides ([W-0026](../adr/w-0026-answers-from-the-documents.md) point 2): a person held only by orders with the reason `own_stop` can sign in, renew and set up a new phone, and the sessions are left to the step `sessions` of [trust](trust.md) §4.1. Refused with `WLT-0018` under it: a new number (also with a recovery), a raised limit, a changed PIN, a payer code, the PIN check for a movement, every confirmation of an operation that the door does not leave open, a guardian's yes, a new right to confirm for others, and unblocking. Any other or unknown reason, a stopped key or a missing order refuses everything and ends the sessions. The person cannot yet lift the own stop, only staff can | `trust` §4.1, `TRS-019`, `IDN-124/a`; what the documents do not name (PIN change, unblocking) is refused | A lift by the person needs a design first: only guard and watch hold keys of persons |


## 15. Signals to risk and the watch

Each is a row of `signal`, appears in the login history of the person, and goes with the record of its transaction to the watch; `risk` learns of it through the events of §7. [Messages](messages.md) §15 says which event leads to a message.

| Kind | Written when |
|---|---|
| `signed_in`, `sign_in_failed`, `role_changed`, `session_ended` | §3.4, `IDN-060` |
| `new_device`, `device_removed`, `device_blocked`, `device_limited`, `key_changed` | §3.2, §4.4 |
| `pin_changed`, `pin_locked` | §3.3 |
| `sim_changed`, `sim_check_missing`, `cooling_off_started` | `IDN-023`, `IDN-034` |
| `person_confirmed`, `recovery_started`, `recovery_stopped`, `recovery_completed` | §3.7, `IDN-106` |
| `approval_refused`, `payer_code_made`, `payer_code_refused` | §3.5, §3.6 |
| `access_blocked`, `access_unblocked` | §3.1 |
| `envelope_refused`, `foreign_device`, `evidence_refused`, `enrolment_refused`, `recovery_proof_refused`, `token_rate_reached` | `IDN-003`, `IDN-040`, `IDN-072`, `IDN-027`, `IDN-014`, `IDN-059`. Hardly possible in a healthy system: a sign of a break-in |

## 16. Methods accepted for each action

What is not named is refused.

| Action | Accepted | Not accepted, although it might be expected |
|---|---|---|
| Sign-in on a trusted phone, unlock | Finger or face, or PIN | Code by SMS, passkey |
| View | App: unlocked session. USSD: PIN with `view`, once for each session | The number alone |
| Payment or change, `approve` | App: signature of the approval key, or PIN proof with the signature of the phone key. USSD: PIN with `approve` | Code by SMS, passkey, PIN typed for the sign-in or with `view` |
| Payment or change, `approve+` | Two different proofs of §4.7 | The same kind twice, a code to the same line |
| Cash-out at an outlet, code shown to a merchant, balance slip, hand-out of a card | Payer code up to its ceiling, or the customer's own confirmation | Any entry of the customer on the device of the agent or merchant |
| Step to more protection: lower own limit, block, stop, removal of a phone | Session; on USSD the number alone for block and stop | — |
| Change of PIN | Present PIN and new PIN | Finger, code by SMS |
| Change of phone number, higher own limit | `approve+` with a code to the new number; `approve`. Not during the cooling-off | A code to the old number |
| New phone, recovery | A set of §4.6 | Word of staff, a call, answers to questions, code by SMS and PIN alone |
| Sign-in to the business portal | QR code confirmed in the app, or a passkey | PIN or code typed in the browser |
| Release of payments by a company | Evidence from the approver's app; on USSD the PIN for single payments (`BUS-122`) | The open session, a passkey, an earlier approval |
| Consent of a guardian | Evidence from the guardian's own app | Confirmation on the phone of the child |
| Audience of a session token | Every part that serves a module; a part refuses a token that does not name it | A narrower list from the register of calls |
| A session that ends before the 5 min of its token | No token: `wallet-session` has one length of life | A shorter life in the contract of proofs |
| `identity` ends a key at the guard with the reason "device removed" | The port that ends a key has one caller, the removal of a phone, and names no reason | A reason in the port |
| A number names a person only if `party.FindByValue` gives exactly one match and that party is `active` | Two matches or another state are no clear answer | A rule in this section |
| Only `WLT-2662` of `guard.RegisterKey` counts as a refusal of the keys; every other answer leaves them waiting | A wrong caller or a guard that cannot decide says nothing about the enrolment | A rule in this section |
