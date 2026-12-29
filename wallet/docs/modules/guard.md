# Guard (`GRD`)

The guard stands at the exit. No money leaves the wallet system without its permit, and it gives a permit only when it has seen, with its own eyes, that the owner of the money confirmed exactly this payment. It does not believe the engine, the platform or the staff portal; it believes signatures and its own counts. It is a separate program with its own code, database, key, machines and administrators.

| | |
|---|---|
| Module | `guard` · prefix `GRD` · risk High |
| Depends on | Statements of [proofs](../contracts/proofs.md); cover and stop orders of the [watch](watch.md) |
| Used by | `movement` (asks for permits); connector programs and the phones of agents (check permits); `identity`, `business`, `staff` (hand over new keys and rules) |
| Package and schema | `wallet/guard/`, package `guard`, own database `guard` |
| Errors | `WLT-2650` to `WLT-2699` |

## 1. Scope

**In:** register of approval keys, mandates, company rules, payout destinations and staff keys as far as money needs them; check of the evidence; used approvals; cover; caps and counters; permits; its own policy.
**Out:** product limits and fees (`pricing-limits`), judgement of fraud (`risk`), the ledger (`ledger`), the PIN (`identity`, PIN service). The guard answers one question: *Has the owner of this money confirmed exactly this, once, with money that is proven to exist, within the caps?*

The guard sees names and account numbers while it checks. It stores only hashes of them.

## 2. Data

### 2.1 `approval_key`

| Field | Type | Notes |
|---|---|---|
| `thumbprint` | text | RFC 7638; primary key |
| `kind` | `approval`, `phone` | Key after biometrics, or key that proves the phone beside a PIN |
| `party_id` | `pty_` ID | |
| `public_key` | bytes | P-256 |
| `enrolment` | statement and content | Evidence of [proofs](../contracts/proofs.md) §2.3, kept for the life of the key |
| `quiet_until` | instant | §4.4 |
| `state` | `quiet`, `active`, `ended` | |
| `added_at`, `ended_at`, `end_reason` | | |

### 2.2 `use`

One row for every confirmation that was used: `ref` (quote, container, mandate or approval ID), `kind`, `party_id`, `content_hash`, `first_instruction`, `used_amount`, `used_count`, `at`. A container and a mandate are used several times within their content, everything else once.

### 2.3 `mandate`

`id`, `party_id`, `content`, evidence, `to_hash`, `most`, `rhythm`, `times`, `ends_on`, `executed` (number of the last execution and its period), `state` (`active`, `ended`).

### 2.4 `company_rule`

`party_id` of the company, `version`, steps (amount up to which how many approvers of which group are needed), approvers with their keys, technical users with key, confirmed destinations and daily amount, evidence of the administrators who set it, `effective_at`.

### 2.5 `destination`

Registered accounts to which money goes without a confirmation for each payment: payout accounts of merchants and agents, accounts of billers, networks and the institution.

| Field | Type | Notes |
|---|---|---|
| `id`, `owner` | IDs | Party, biller, network or institution |
| `to_hash`, `exit` | | Hash of the machine form; the exit it may be used with |
| `evidence` | | Confirmation of the owner, or two staff signatures |
| `state` | `waiting`, `active`, `ended` | Waits for `guard.destinationWait` |
| `cap_day` | `Money` | Its own cap for a day |

### 2.6 `policy`

The caps and settings of the guard as one signed document: `version`, `content`, `digest`, signatures of two staff, `effective_at`. Exactly one version is in force. The content holds `two_proofs_from` as well: for each class and currency the amount from which two different proofs ([proofs](../contracts/proofs.md) §2) are demanded. The guard computes this from its own policy; it does not rely on a level that the engine names.

### 2.7 `counter`

`scope` (party, destination, exit, type, cell), `window` (minute, hour, day), `start`, `amount`, `count`. Counted by the guard itself from its own permits.

### 2.8 `cover`

Last statement of the watch for each ledger account: `account`, `owner`, `amount`, `seq`, `batch`, `permits_contained`, `at`.

### 2.9 `permit`

| Field | Type | Notes |
|---|---|---|
| `id`, `n` | `prm_` ID, number | `n` rises without gaps |
| `instruction_hash`, `request_key` | | |
| `movement_id`, `type`, `class`, `exit`, `connector`, `op` | | |
| `party_id`, `from`, `amount`, `currency`, `to_hash` | | |
| `result` | `granted` or a reason of §8 | Refusals are stored in the same table |
| `cover_batch`, `policy_version` | | What the decision was based on |
| `at`, `expires` | instants | |
| `prev`, `hash` | | Linked list; its last hash is a root ([proofs](../contracts/proofs.md) §12) |

### 2.10 `staff_key`, `release`, `stop`

Copies of the staff key list ([proofs](../contracts/proofs.md) §4) and of the approved releases of the plugins with their languages ([platform integration](../platform-integration.md) §9), each entry checked by the guard itself, and the active stop orders with their numbers.

## 3. States

```mermaid
stateDiagram-v2
  [*] --> quiet: key enrolled with PIN proof
  quiet --> active: quiet period over
  active --> quiet: PIN set by recovery
  quiet --> ended
  active --> ended
  ended --> [*]
```

| From | To | When |
|---|---|---|
| — | `quiet` | An approval key arrives with a valid enrolment |
| `quiet` | `active` | `guard.quietPeriod` has passed |
| `active` | `quiet` | The PIN service reports a PIN set by recovery, or the phone number was changed |
| `quiet`, `active` | `ended` | The device was removed, the person asked for it, an emergency stop, or a newer key of the same device |

A destination goes from `waiting` to `active` after `guard.destinationWait`, and to `ended` at once when its owner or one person of staff ends it, also while it waits. Ending takes away and never needs a second person (`GRD-014`). A mandate is `active` until it ends by date, number, revocation by the person or closing of the account.

## 4. How it works

### 4.1 The decision

The engine sends the instruction it has signed, and the evidence. The guard goes through these steps in this order and stops at the first that fails.

| Step | Question | Refusal |
|---|---|---|
| 1 | Is the instruction signed by the engine of this cell, complete, in time, and is its request key new? A repeat gets the stored answer | `INSTRUCTION_INVALID` |
| 2 | Is there a stop order for the cell, exit, connector, person, account or key? | `STOPPED` |
| 3 | May this movement type use this exit, and is the class of the evidence one of those listed for it? | `CLASS_NOT_ALLOWED` |
| 4 | Does the content, computed again from the instruction, equal the bytes that the person confirmed? | `CONTENT_DIFFERS` |
| 5 | Is the evidence genuine, and was it shown by an approved release (§4.2)? | `EVIDENCE_INVALID` |
| 6 | Is this confirmation unused, or within its number and amount? | `ALREADY_USED` |
| 7 | Does the account belong to the payer, and is its proven money enough (§4.3)? | `NOT_OWNER`, `NOT_COVERED` |
| 8 | Is everything within the caps (§4.5)? | `CAP_REACHED` |
| 9 | Write use, counters and permit in one transaction; sign; answer | — |

Steps 1 to 8 read; only step 9 writes. A refusal is written as well. The guard never asks the engine for more information: what is missing is a refusal.

### 4.2 What it checks for each class

| Class | Checked by the guard itself |
|---|---|
| `person` | Signature of an `active` or `quiet` approval key of the payer over the signed bytes ([proofs](../contracts/proofs.md) §2.2); or PIN proof for the payer together with the same signature of the phone key; or PIN proof from USSD ([proofs](../contracts/proofs.md) §2.5); content; `shown` with a release on the guard's own approved list; from the amount `two_proofs_from` of the policy (§2.6) two different proofs ([proofs](../contracts/proofs.md) §2) |
| `company` | As many different approvers as the company rule in its own register asks for this amount, each with a signature of an own key over the same content. Where the rule names a technical user: its statement `wallet-software` ([proofs](../contracts/proofs.md) §2.6), to a destination the administrators have confirmed, within its daily amount |
| `mandate` | Mandate in its own register: destination, amount, rhythm, number, end |
| `code` | Confirmation that made the payer code, and the confirmation of the agent who hands over the cash; ceiling and purpose |
| `card` | Statement of the card connector for this request; card in the register of the watch's cover for the payer; caps for cards |
| `origin` | Inbound statement of the original payment; destination equals its origin; sum of refunds not above the original |
| `rule` | Only to a registered `destination`, only for the types of [proofs](../contracts/proofs.md) §13.2, within the cap of the destination; above `guard.staffStep` with the signatures of the class `staff` in addition |
| `staff` | Two signatures of different staff with the right for this type, over the digest of this content; above `guard.staffStep` the approving one with the web origin of the safety console; only to a registered destination or back to the origin |
| `inbound` | Only the exit `wallet` of the connected mode has this class (§4.9): statement of the connector, genuine and used once; the money goes to the wallet that it names |

A payee's name cannot be computed. For an outside destination the evidence contains the signed payee statement of the connector that was asked ([proofs](../contracts/proofs.md) §8.2). The guard compares its hash with the name that the person confirmed. A name that no connector has confirmed must be marked so in the content.

### 4.3 Cover

The watch tells the guard several times a second how much money of each account is proven, counted from movements with valid proofs only, and up to which permit its own count reaches. The guard subtracts the permits that are not yet contained:

```
cover = proven available amount − sum of permits with n > permits_contained
```

- If the cover is too low, the guard waits up to `guard.coverWait` for a newer statement. This is the usual case when somebody receives money and sends it on in the same second.
- If it is still too low, an allowance of `guard.coverAllowance` for each person and day may be used, once.
- In connected mode the bank's own system holds the balances. The cover is then the signed hold statement of its connector (§4.9).
- If no cover statement has arrived for `guard.watchSilence`, the reduced caps of §4.5 apply to everybody. After `guard.watchSilenceStop` only the service level `safe` of [recovery](../recovery.md) §5 is possible.

Money that was created in the ledger without a proof therefore never leaves, even with a perfect confirmation.

### 4.4 Quiet period

After a new approval key, a PIN set by recovery, or a change of the phone number, the caps `quiet` apply for `guard.quietPeriod`. The guard learns of a key and a PIN from signed statements, not from `identity`. A changed number comes with `guard.ReportPhoneChange` and the confirmation of the person or the signatures of two staff. If a taken-over part holds this report back, the period still starts, because the new owner of a number can pay only with a new key or a recovered PIN. The person sees the end of the period in the app and may shorten it only by an identity check in a branch, confirmed by two staff.

### 4.5 Caps

Caps are not product limits. A product limit is a promise to customers and is applied by `pricing-limits`. A cap is the largest damage that is acceptable, counted a second time by a different program. In normal operation nobody meets a cap.

| Cap | Counted for | Value in the first policy | Reduced value |
|---|---|---|---|
| `single` | One permit, by class | 120% of the highest product limit for one payment | 25% |
| `party_day` | One payer, 24 h | 120% of the highest daily product limit | 25% |
| `quiet_day` | One payer in a quiet period, 24 h | 10% of the daily product limit | 10% |
| `ussd_day` | One payer with evidence from USSD, 24 h | 120% of the daily limit on USSD | 50% |
| `destination_day` | One unregistered destination, all payers, 24 h | 5 times `party_day` | 100% of `party_day` |
| `registered_day` | One registered destination, 24 h | Own value for each | 50% |
| `exit_minute` | One exit, 1 min | 5 times the highest minute of the last 28 days | 1 time |
| `exit_hour` | One exit, 1 h | 3 times the highest hour of the last 28 days | 1 time |
| `exit_day` | One exit, business day | 2 times the highest day of the last 28 days | 75% |
| `rule_day` | One movement type of the class `rule`, day | 2 times the highest day of the last 28 days | 1 time |
| `debit_single`, `debit_day` | Class `debit`: one debit; one payer, 24 h | 0: the class is off. Where it is on, the amount of `payment.debitMax` | 0 |
| `staff_day` | Class `staff`, day | 0.1% of the safeguarded money | 0 |
| `new_keys_hour` | New approval keys in the cell, 1 h | 5 times the highest hour of the last 28 days | 1 time |

The amounts are computed once, shown to two staff, signed and then fixed. They do not follow the traffic by themselves: an attacker who raises traffic slowly must not raise the caps. The watch proposes new amounts every month. Raising a cap waits `guard.loosenWait`; lowering acts at once.

### 4.6 Cash and cards

**Cash.** When an agent is to hand over cash, the plugin `agent_tools` on the agent's phone checks the permit with the guard's public key, in a WebAssembly function with the library of [proofs](../contracts/proofs.md), before it shows "Hand over the cash" with the amount.

On USSD no program on the phone can check. The outlet therefore gives cash only when the page and an SMS to its registered number show the same amount and reference (`MSG-034`). The SMS comes under a sender name that is used for nothing else, and the gate of the message provider sends under this name only with the permit for this cash (`GRD-077`). Where no provider offers sender names, outlets give no cash on USSD.

**Cards.** The processor asks for each card payment and gets its answer within `guard.cardDeadline`. The guard gives the permit in the same way. If it cannot answer in time, the answer to the processor is a refusal. The limits up to which the processor may decide by itself are 0 as delivered (`CRD-049`). An institution that raises them accepts that such payments are seen only afterwards.

**Online card payments.** When the holder approves one, this answer lets money leave as well. The guard compares card, amount, currency and shop in the confirmed content with the signed statement `card` of the request, and counts the amount in the caps of the person.

### 4.7 The gate

Each external system has one gate, a small program in the administration of the guard. It holds the credential of that system: key, certificate or password. The connector program does not have it.

1. The connector program builds the message and hands it over with instruction and permit.
2. The gate reads amount, currency, destination and reference **in the finished message**, at the places that are registered for this operation (path in JSON or XML, field of ISO 8583, column of a file). It compares them with the permit.
3. It checks both signatures, that the permit is unused, its own count for the minute, and the stop orders.
4. It adds the credential, sends the message to the one registered address, and signs what went out and what came back.

A request without money (enquiry, name check) may pass without a permit if its operation is registered as such, at a limited rate. Everything else is refused. A file with many payments needs a permit for each line.

| Registered for each operation | Example |
|---|---|
| Method and path or message type | `POST /payments`, `pacs.008` |
| With money or without | `value` |
| Places of amount, currency, destination, reference, status | `/CdtTrfTxInf/IntrBkSttlmAmt` |
| Highest number and amount per minute | From the caps of §4.5 |

The registration is part of the connector's version and needs class `S4` ([staff](staff.md) §4.4).

### 4.8 When something is missing

| Missing | Effect |
|---|---|
| Guard | Movements inside the system continue. Outgoing ones wait in the state `authorised` until the guard is back or `not_after` has passed; then the hold is released. The app shows "will be sent shortly" |
| Database of the guard | As above |
| Key service of the guard | As above |
| A gate | Requests to this external system wait; other systems are not affected |
| Watch | §4.3 |
| Clock differs by more than 2 s from the watch | The instance stops giving permits |

There is no way around the guard. `walletctl` has none either.

### 4.9 Connected mode

In connected mode the wallets of the customers lie in the bank's own system ([ADR W-0005](../adr/w-0005-native-or-connected.md)). A posting between two customers then leaves the cell, and a taken-over connector program could change balances there. Every posting therefore needs instruction and permit of the exit `wallet`.

| Subject | Rule |
|---|---|
| Form | One paying and one receiving wallet, named in the instruction as `from` and `to`. All other lines, such as fees, go to a collecting wallet of the institution, registered as the only one permitted at its place |
| Money that goes on to another system | Two instructions of one movement: first the payment outside, covered by the hold of the payer, then the posting to the collecting wallet that uses the hold ([wallets](wallets.md) §4.2). The confirmation is used once, and the amount counts once in the caps of the person |
| Money that has come in | Class `inbound`: from the collecting wallet to the wallet that the signed statement names |
| Cover | The signed statement `hold` for this account, movement and amount. A posting without a hold is permitted only from a collecting wallet |
| Taking back | A reversal is a posting of its own, of the class `staff`, or `origin` where the payment outside has proven not to be executed |
| Caps | The caps of an exit are counted for `wallet` on their own, because it carries the whole traffic |

The check costs the same as at every other exit. In native mode the exit `wallet` is closed: an instruction for it is refused.

## 5. Requirements

### 5.1 Decision

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `GRD-001` | The guard **MUST** go through the steps of §4.1 in their order, and **MUST** give a permit only when every step has succeeded. A fault, a time-out or an unknown value in a step **MUST** be a refusal. | U, P, F | High | WIP |
| `GRD-002` | The guard **MUST** check every signature and every PIN proof itself with keys from its own registers. It **MUST NOT** use a result, mark or key that arrives with the instruction. | S, R | High | WIP |
| `GRD-003` | The guard **MUST** compute the content from the facts of the instruction with the function `content`, for evidence from USSD in the form of this channel, and compare every byte with what was confirmed. If one byte differs, then it **MUST** refuse with `CONTENT_DIFFERS`. | P, S | High | WIP |
| `GRD-004` | When the same instruction arrives again, the guard **MUST** return the stored answer. When the same request key arrives with another instruction, it **MUST** refuse and raise an alarm. | P, S | High | WIP |
| `GRD-005` | A confirmation **MUST** lead to money leaving at most once, for a container at most once for each item, and for a mandate at most once for each period, whatever the engine sends and however many instances of the guard run. | P, M, F | High | WIP |
| `GRD-006` | A new permit for a movement whose first request may have been executed **MUST NOT** be given before the first permit has expired, the connector's signed statement says that it was not executed, and the statement of the gate does not contradict it. | P, F, S | High | WIP |
| `GRD-007` | For an outside destination with a named payee, the guard **MUST** compare the confirmed name with the payee statement of the connector. If there is none, then the content **MUST** say that the name was not checked. | S, E | High | WIP |
| `GRD-008` | The table of movement types, classes and exits **MUST** be compiled into the program from [proofs](../contracts/proofs.md) §13.2. It **MUST NOT** be changeable by configuration. | U, S | High | WIP |
| `GRD-009` | An instruction above `guard.staffStep` of the class `staff`, or of the class `rule` for the exit `settlement`, **MUST** be refused unless two staff have signed the payment or a list that contains it, the approving one with the web origin of the safety console. The guard **MUST** use its own step, whatever class the engine names. | S, U | High | WIP |

### 5.2 Registers

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `GRD-010` | An approval key **MUST** enter the register only with an enrolment whose PIN proof names its thumbprint and its party. A second key for a party **MUST NOT** end the first without a statement of the PIN service or a confirmation with the first. | S, U | High | WIP |
| `GRD-011` | When a key, a recovered PIN or a changed phone number is reported, the guard **MUST** start the quiet period of the person by itself. | U, S, E | High | WIP |
| `GRD-012` | A mandate, a company rule and a destination **MUST** enter the register only with evidence that the guard has checked: for a mandate the confirmation of the person, or for a company of as many approvers as its rule asks for the largest amount; for a company rule that of its administrators; for a destination that of the owner or of two staff. | S, U | High | WIP |
| `GRD-013` | A new or changed destination **MUST** wait `guard.destinationWait` before its first use, and its owner **MUST** be told at every known address at once. | I, E | High | WIP |
| `GRD-014` | Ending a key, mandate, rule or destination **MUST** act at once and **MUST** need no evidence beyond the signed request of the part that owns it: taking away is never refused. An approver who has ended **MUST NOT** lower the number of approvers that the rule of the company asks for. | S, F | High | WIP |
| `GRD-015` | When a person starts the emergency stop, no permit for this person **MUST** be given from 5 s afterwards. | E, F | High | WIP |
| `GRD-016` | The register of staff keys **MUST** be built only from entries with the signatures that [proofs](../contracts/proofs.md) §4 names for their kind, starting from the list of the key ceremony. Entries for the group `guard` **MUST** act only after `guard.loosenWait` in sight of all who may sign a policy. | S, U | High | WIP |
| `GRD-017` | More new approval keys in an hour than the cap `new_keys_hour` **MUST** put all of them in a waiting list and raise an alarm; the keys known before continue. | S, L | High | WIP |
| `GRD-018` | The guard **MUST** accept the lift of an emergency stop only with evidence that it checks itself: two staff signatures, or `approve+` of this person with a key that was active before the stop. | S, U | High | WIP |
| `GRD-019` | The guard **MUST** keep its own copy of the approved releases, enter one only with the two signatures of a change of class `S2`, and end one at once with one signature or a stop order. Evidence with a release that is not on it **MUST** be refused with `EVIDENCE_INVALID`. | S, U | High | WIP |

### 5.3 Cover and caps

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `GRD-020` | A permit **MUST** be given only if the account belongs to the payer according to the statement of the watch and the cover of §4.3 is at least the amount with charges. | P, S | High | WIP |
| `GRD-021` | The sum of permits for an account beyond its cover **MUST NOT** exceed `guard.coverAllowance` for its owner and day, also for concurrent requests on several instances. | P, F | High | WIP |
| `GRD-022` | All caps of §4.5 **MUST** be counted from the guard's own permits, in the transaction that stores the permit. | P, F, S | High | WIP |
| `GRD-023` | While no cover statement has arrived for `guard.watchSilence`, the reduced values **MUST** apply. While the watch orders the level `tightened`, they **MUST** apply too. | F, S | High | WIP |
| `GRD-024` | When a cap other than one of a single person is reached, the guard **MUST** refuse, tell the watch within 1 s, and keep refusing until the window ends or the policy changes. | S, L | High | WIP |
| `GRD-025` | A refusal because of a person's cap **MUST** give the engine the time from which it is possible again, so that the app can show it. The refused instruction stays refused (`GRD-004`); a later try is a new one. | E | Medium | WIP |
| `GRD-026` | In connected mode the guard **MUST** give a permit for a posting only with the rules of §4.9, and **MUST** use the confirmation and the caps of the person once for all instructions of one movement. In native mode it **MUST** refuse every instruction for the exit `wallet`. | P, S, C | High | WIP |
| `GRD-027` | The approval of an online card payment **MUST** get a permit only if card, amount, currency and shop of the confirmed content equal the signed statement of the request, and at most once. | S, P | High | WIP |
| `GRD-078` | The class `debit` **MUST** be refused unless the policy of the guard switches it on. It **MUST** need the signed statement `debit` of the network, reach only the settlement account of this network, stay within the caps `debit_single` and `debit_day` of the payer, and be refused for a payer who has blocked the payee or switched debits off. | P, S | High | WIP |

### 5.4 Policy

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `GRD-030` | A policy **MUST** act only with signatures of two different staff with the right `wallet.guard.policy`, who belong to the administrators of guard and PIN service, both given with the web origin of the safety console. | S, U | High | WIP |
| `GRD-031` | A policy that raises a cap, shortens a waiting time or lengthens a silence **MUST** wait `guard.loosenWait` after its second signature, be shown to all who may sign, and be stopped by the objection of any one of them. | S, E | High | WIP |
| `GRD-032` | A policy that only lowers **MUST** act within 5 s after its second signature. | S, F | High | WIP |
| `GRD-033` | The hard bounds of §9 **MUST** be part of the program. A policy outside them **MUST** be refused, whoever signed it. | S, U | High | WIP |

### 5.5 Gates

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `GRD-070` | A credential with which money can be ordered at an external system **MUST** exist only in the gate of that system, with its key in the guard's partition of the key service where the system allows it. The connector program **MUST NOT** be able to read or use it in another way. | S, R | High | WIP |
| `GRD-071` | The gate **MUST** read amount, currency, destination and reference in the finished message and compare them with the permit. If a place is missing, occurs twice, or a value differs, then it **MUST** refuse and send nothing. | U, P, S | High | WIP |
| `GRD-072` | The gate **MUST** use each permit once, count number and amount for each minute itself, and refuse above the registered values. | P, F, S | High | WIP |
| `GRD-073` | An operation, address, method or message type that is not registered **MUST** be refused. A registration **MUST** name every operation with money; the conformance suite **MUST** try to send money through each operation registered without it. | C, S | High | WIP |
| `GRD-074` | The gate **MUST** sign what it sent and received, and store the messages encrypted for the watch, before it hands the answer to the connector program. Of a message without money that is registered with `record: hash` it **MUST** store only size and hash. | I, F | High | WIP |
| `GRD-075` | The gate **MUST** act on stop orders itself, also when the connector program does not. | S, F | High | WIP |
| `GRD-076` | The gate **MUST NOT** contain code for a single external system. What differs between systems **MUST** be registration. | R, U | Medium | WIP |
| `GRD-077` | The gate of a message provider **MUST** send a text under the sender name registered for cash only with the permit for this cash, after it has found amount and reference in the finished text and compared them. A text under another name needs no permit. | S, C | High | WIP |

### 5.6 Independence

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `GRD-040` | The guard **MUST** be written and reviewed by sessions that did not work on `movement`, `ledger` or `connectors`, from this file and [proofs](../contracts/proofs.md) alone. | R | High | SPEC |
| `GRD-041` | The guard **MUST** run on machines, with a database, a key partition and administrators that no other part except the PIN service uses. | S, R | High | SPEC |
| `GRD-042` | The guard **MUST** accept connections only from `engine`, `identity`, `business`, `staff`, the watch and the PIN service, for the operations named for each in §6, and **MUST NOT** open a connection except to its database, its key partition and the collector of the watch. | S | High | WIP |
| `GRD-043` | The key for permits **MUST** live in the guard's partition of the key service, usable only by a proven instance of the guard, with at most `guard.signRate` signatures per minute. | S | High | WIP |
| `GRD-044` | The program **MUST** stay below 8,000 lines of own code without tests, so that one person can read it in two days. A larger change needs a decision record. | U, R | Medium | SPEC |

### 5.7 Speed and safety of operation

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `GRD-050` | A decision **MUST** take at most 15 ms at p95 and 40 ms at p99 at 1,500 instructions per second, without the time of waiting for cover. | L | High | SPEC |
| `GRD-051` | At least two instances **MUST** work at the same time on one database with a synchronous replica. The loss of one instance, machine or zone **MUST NOT** give a permit twice or lose one. | F, P | High | WIP |
| `GRD-052` | While the guard is not available, the engine **MUST NOT** release money in any other way. Movements inside the system **MUST** continue. | F, S | High | SPEC |
| `GRD-053` | After a restore of its database, the guard **MUST** learn all uses and permits since then from the records of the watch before it gives the first permit. | F, S | High | SPEC |
| `GRD-054` | A formal model of steps 5 to 9 with two instances, repeats, crashes and a dishonest engine **MUST** show that `GRD-005`, `GRD-006` and `GRD-021` always hold. | M, R | High | SPEC |

### 5.8 Records

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `GRD-060` | Every permit and every refusal **MUST** be recorded with its reason and reach the watch within 1 s. | I, S | High | WIP |
| `GRD-061` | Refusals with `EVIDENCE_INVALID`, `CONTENT_DIFFERS`, `ALREADY_USED`, `NOT_OWNER` or `INSTRUCTION_INVALID` **MUST** be treated as a sign of a break-in: the watch is told at once, and staff see them within 10 s. They cannot occur in a healthy system. | S, E | High | WIP |
| `GRD-062` | The guard **MUST** store names, phone and account numbers only as hashes, of a payout account also the last four characters for display, and **MUST** delete the clear values from memory after the decision. | S, U | High | WIP |

## 6. Operations

| Operation | Caller | Purpose | Approval |
|---|---|---|---|
| `guard.RequestPermit` | `system` (`engine`) | Permit or refusal for one instruction with its evidence | `none` |
| `guard.GetPermit` | `system` (`engine`), `staff` | Stored answer for an instruction | `none`, `permission` |
| `guard.RegisterKey`, `EndKey` | `system` (`identity`) | Approval keys of persons, with enrolment | `none` |
| `guard.ReportPinSet` | `system` (`pin`) | A PIN was set, with way and time | `none` |
| `guard.ReportPhoneChange` | `system` (`identity`) | The phone number of a person was changed, with the evidence | `none` |
| `guard.RegisterMandate`, `EndMandate` | `system` (`engine`) | Mandates with their confirmation | `none` |
| `guard.RegisterCompanyRule` | `system` (`business`) | Approval rule of a company with its evidence | `none` |
| `guard.EndCompanyApprover` | `system` (`business`) | Take an approver or a technical user out of the register at once | `none` |
| `guard.RegisterDestination` | `system` (`engine`), `staff` | Payout account, with the evidence of its owner or of staff | `none`, `four-eyes` |
| `guard.EndDestination` | `system` (`engine`), `staff` | Ends a payout account at once, also while it waits | `none`, `permission+reason` |
| `guard.ListDestinations` | `staff` | Payout accounts with owner, evidence, waiting time and state; the account masked | `permission` |
| `guard.ApplyStaffKeys` | `system` (`staff`) | Entries of the staff key list | `none` |
| `guard.ApplyReleases` | `system` (`staff`) | Approved and ended releases of the plugins, with their signatures | `none` |
| `guard.PutCover` | `system` (`watch`) | Cover statements | `none` |
| `guard.PutStop` | `system` (`watch`) | Stop orders | `none` |
| `guard.ProposePolicy`, `SignPolicy` | `staff` | New policy, signatures | `four-eyes` |
| `guard.ObjectPolicy` | `staff` | Objection of one person to a policy or to a new administrator of the guard (`GRD-016`) | `permission+reason` |
| `guard.GetPolicy`, `GetState`, `ListRefusals` | `staff`, `system` (`watch`) | Values in force, counters against caps, refusals | `permission`, `none` |

## 7. Events

The guard writes no events into the event system of the cell. It sends records to the watch, and `engine` announces the effect on a movement. These names are used in records and in the safety console.

| Event | When | Content |
|---|---|---|
| `guard.permitGranted` | A permit was given | Number, movement, exit, class, amount, cover batch |
| `guard.permitRefused` | A refusal | Number, movement, reason |
| `guard.capReached` | A cap that is not one of a single person was reached | Cap, window, amount |
| `guard.keyRegistered`, `guard.keyEnded` | Change of an approval key | Party ID, thumbprint, quiet period |
| `guard.destinationChanged` | Registered, active or ended | Destination ID, owner, exit, state |
| `guard.policyChanged` | A policy was signed, objected to or came into force | Version, digest, signers, time |

## 8. Errors

| Code | Reason | When | Customer sees |
|---|---|---|---|
| `WLT-2650` | `INSTRUCTION_INVALID` | Signature, form, time or cell of the instruction is wrong | — (alarm) |
| `WLT-2651` | `STOPPED` | A stop order applies | This service is paused for safety. The money is still in the account |
| `WLT-2652` | `CLASS_NOT_ALLOWED` | The evidence is not of a class for this type and exit | — (alarm) |
| `WLT-2653` | `EVIDENCE_INVALID` | Signature, key, PIN proof, mandate, rule or staff signature is not valid | The payment could not be confirmed. Please confirm it again |
| `WLT-2654` | `CONTENT_DIFFERS` | The confirmed content is not what the instruction says | — (alarm) |
| `WLT-2655` | `ALREADY_USED` | The confirmation was used before | — (alarm) |
| `WLT-2656` | `NOT_OWNER` | The account does not belong to the payer | — (alarm) |
| `WLT-2657` | `NOT_COVERED` | Not enough proven money | The money received has not been confirmed yet. Try again at the time shown |
| `WLT-2658` | `CAP_REACHED` | A cap is reached | Not possible at the moment, with the time from which it is possible |
| `WLT-2659` | `KEY_UNKNOWN` | The approval key is not in the register | This phone must be confirmed with the PIN first |
| `WLT-2660` | `KEY_WAITING` | Too many new keys; this one waits | This phone will be ready at the time shown |
| `WLT-2661` | `DESTINATION_WAITING` | A payout account is not active yet | This account can be used from the time shown |
| `WLT-2662` | `ENROLMENT_INVALID` | The enrolment has no valid PIN proof for this key | Please confirm the phone again |
| `WLT-2663` | `POLICY_REFUSED` | Outside the hard bounds, or a signature is missing | — (staff) |
| `WLT-2664` | `GUARD_UNAVAILABLE` | The guard cannot decide now | The payment will be sent shortly |

## 9. Settings

They are part of the signed policy of the guard, not of the configuration of the cell.

| Key | Default | Bounds | Set by | Change |
|---|---|---|---|---|
| `guard.quietPeriod` | 72 h | 24–168 h | Institution | Four-eyes |
| `guard.destinationWait` | 24 h | 4–168 h | Institution | Four-eyes |
| `guard.staffStep` | 1 daily product limit | 0–10 limits | Institution | Four-eyes |
| `guard.loosenWait` | 24 h | 24–168 h | Installation | Four-eyes |
| `guard.coverWait` | 3 s | 1–10 s | Institution | Four-eyes |
| `guard.coverAllowance` | 5% of the daily product limit | 0–10% | Institution | Four-eyes |
| `guard.watchSilence` | 10 min | 1–15 min | Installation | Four-eyes |
| `guard.watchSilenceStop` | 60 min | 15–120 min | Installation | Four-eyes |
| `guard.cardDeadline` | 300 ms | 100–800 ms | Institution | Four-eyes |
| `guard.signRate` | 2 times `exit_minute` in number | 1–5 times | Installation | Four-eyes |
| `guard.caps` | §4.5 | Reduced value to 5 times the value of the first policy | Institution | Four-eyes |

## 10. Permissions

| Permission | Allows | Operations |
|---|---|---|
| `wallet.guard.view` | See state, counters, refusals and policy | `guard.GetPermit`, `ListDestinations`, `GetPolicy`, `GetState`, `ListRefusals` |
| `wallet.guard.policy` | Sign a policy, object to one. Only administrators of guard and PIN service | `guard.ProposePolicy`, `SignPolicy`, `ObjectPolicy` |
| `wallet.guard.destination` | Prepare, approve or end a payout destination of the institution | `guard.RegisterDestination`, `EndDestination` |

## 11. App pages

| Plugin / page | Purpose | Guard | Special states |
|---|---|---|---|
| `security` / `safety` | Shows the quiet period and why, with its end | signed in | A branch visit can shorten it |
| `send`, `pay` / result | Shows "will be sent shortly" and the refusals of §8 in the words of the table | signed in | Refusals marked as alarm show the general text and the support contact |

## 12. Portal pages

| Page | Portal | Content |
|---|---|---|
| Exits | Safety console | Exits per minute, hour and day against their caps; refusals by reason; state of cover |
| Policy | Safety console | Values in force, proposal with differences, signatures, time until it acts, objection |
| Payout destinations | Operations portal | Destinations of the institution with evidence and state |
| Movement | Operations portal | Permit or refusal of a movement as one step of its history |

## 13. Acceptance examples

| ID | Given | When | Then |
|---|---|---|---|
| `GRD-001/a` | A valid instruction and evidence; the database answers after 5 s | The deadline passes | The answer is `GUARD_UNAVAILABLE`; no permit exists |
| `GRD-002/a` | An engine that is taken over sends an instruction with the mark "approved by identity" and an invented signature | The guard decides | `EVIDENCE_INVALID`; the watch raises an alarm that names the engine |
| `GRD-003/a` | A customer confirmed ETB 500 to `+251 911 223 344` | The instruction names `+251 911 223 345` | `CONTENT_DIFFERS`; nothing leaves |
| `GRD-005/a` | One confirmation; two instances of the guard | The engine sends two instructions with different request keys for it in the same millisecond | One permit; the other answer is `ALREADY_USED` |
| `GRD-006/a` | A permit was given and the network did not answer | The engine asks for a second permit for the same movement | Refused until the first has expired and the connector has signed that it was not executed |
| `GRD-007/a` | The connector answered the name "Sara Bekele"; the engine showed the customer "Abebe Bikila" | The customer confirms | `CONTENT_DIFFERS`, because the hash of the name is not that of the payee statement |
| `GRD-009/a` | Engine and operations portal are taken over; two members of finance were deceived into signing a payout of ETB 3,000,000 in the portal | The engine sends the instruction with both signatures and names class `S2` | `EVIDENCE_INVALID`: the amount is above the guard's own step and no signature comes from the console |
| `GRD-009/b` | The module `settlement` is taken over; a batch for a merchant is worth ETB 40,000 | It submits ETB 2,900,000 with the class `rule` and no signature | `EVIDENCE_INVALID`; below the step the money could reach only the registered account of this merchant, up to its cap |
| `GRD-011/a` | A person sets a new PIN through recovery at 10:00 | At 10:30 a transfer above the quiet cap is confirmed | `CAP_REACHED` with the time 72 h later; a small transfer succeeds |
| `GRD-013/a` | A merchant's payout account is changed by a taken-over module without the merchant's confirmation | The entry reaches the guard | Refused with `EVIDENCE_INVALID`. With a genuine confirmation it waits 24 h and the merchant is told at once |
| `GRD-019/a` | The plugin platform is taken over and publishes a release that shows another amount beside the true content | A customer confirms with it; the evidence reaches the guard | `EVIDENCE_INVALID`: the release is not on the list; nothing leaves |
| `GRD-020/a` | An intruder writes a journal of ETB 1,000,000 into the ledger for a wallet of his own | He confirms a transfer to another bank correctly on his own phone | The watch does not count the journal; the answer is `NOT_COVERED` |
| `GRD-020/b` | An intruder uses his own confirmation with the account of another customer | The instruction arrives | `NOT_OWNER` |
| `GRD-021/a` | A person receives ETB 300 and sends ETB 300 one second later | The first request finds the old cover | The guard waits, the new cover arrives after 0.8 s and the permit is given |
| `GRD-024/a` | The cap of the exit `network` for one minute is reached | Further instructions arrive | They are refused until the next minute; the watch was told within 1 s |
| `GRD-026/a` | Connected mode; the engine is taken over | It asks for a posting from the wallet of a customer to one of the attacker, with an old confirmation | `ALREADY_USED`; the bank's system has received nothing |
| `GRD-026/b` | Connected mode; a transfer of ETB 500 to another bank | Posting and payment are asked for, one after the other | Two permits of one movement; the cap of the person has counted ETB 500, not ETB 1,000 |
| `GRD-027/a` | A holder approved an online payment of ETB 900 to `Shop A` | A taken-over module sends the approval for a request of `Shop B` | `CONTENT_DIFFERS`; the processor gets a refusal |
| `GRD-031/a` | Two staff sign a policy that doubles `party_day` | One of the other signers objects after 5 h | The policy never acts; the objection is recorded with name and reason |
| `GRD-052/a` | Every instance of the guard is stopped for 4 min | Customers send money inside and outside the bank | Transfers inside complete. The others show "will be sent shortly" and complete after the return, each once |
| `GRD-071/a` | A connector program that is taken over has a permit for ETB 500 to account A | It hands the gate a message with ETB 500 to account B | The gate reads B, refuses, and the network receives nothing |
| `GRD-073/a` | The same program sends a message to the path for changing the settlement account | The path is not registered | Refused; alarm within 1 s |
| `GRD-077/a` | The parts `service` and `engine` are taken over; an accomplice waits at an outlet that works on USSD | An SMS "Hand over ETB 20,000" is to go out under the sender name for cash | The gate finds no permit and sends nothing; the outlet has only the page and gives no cash |
| `GRD-053/a` | The database is restored to a state one hour old | An instruction arrives whose confirmation was used 20 min ago | The guard has read the later uses from the watch and answers `ALREADY_USED` |
| `GRD-078/a` | The class `debit` is off | A taken-over engine asks for a permit with an invented statement `debit` | Refused; alarm at the watch |

## 14. Decisions taken here

| Decision | Reason | How to change it |
|---|---|---|
| Callers in §6 are named as parts: `pin` for the PIN service, `watch` for the watch | The interface generator reads these names | Edit the column "Caller" |
| `guard.ReportPhoneChange` is open to `identity` only, not to `parties` | The module map lets `parties` call nothing; the narrower list refuses more | Add `guard` to the calls of `parties` in the module map, then name it again |
| Caps are fixed amounts, not a share of present traffic | An attacker could raise traffic slowly and the caps with it | — |
| The guard waits up to 3 s for cover | Receiving and sending on in one moment is normal; proof needs about one second | `guard.coverWait` |
| Credentials lie in a gate and not in the connector program | The program that reads foreign data is the likeliest to be taken; in 2025 stolen credentials of a connection provider moved large sums without any fault in the banks' own systems | Decision record |
| The guard has no pages of its own | A program at the exit must not serve browsers. The console of the watch shows its state and hands over signed policies | Decision record |
| Refusing is chosen over delaying when a cap of an exit is reached | A queue would send the attacker's payments later | Decision record |
| The same administrators care for guard and PIN service | Both are small, and neither can move money alone | Decision record |
| Evidence is checked in the order of the library of `proofs`: content first, then release and signature | One order for every receiving part | §4.1 |
| In the events `guard.keyRegistered` and `keyEnded` the thumbprint is the 32 bytes of the SHA-256 of RFC 7638 as 64 lower-case hexadecimal characters | An event holds a hash in this one form only | §7 |
| What staff sign as `digest` of a register entry is the hash of the members of the interface as canonical object | The documents name no form | A form in `contracts/proofs.md` |
| Rolling 24 h are counted in whole hours, up to one hour more, never less | Few counters | — |
| What no register knows is refused: labels, holders of cards, people of an outlet, the name of a company, the will about debits | What is not known is not assumed | An operation that brings it |
| A cover without a currency of the account covers nothing; the statement has no such field yet, so no permit of native mode can be given | A wrong currency could not be seen | A field in `wallet-cover` |
| A company payment must name the company in `from`; a personal payment names none, except the movements of an agent | A confirmation for one payer must not serve another | — |
| Cash with a code needs the confirmation of a registered person of the outlet | Any person with a key could else stand for the agent | — |
| In connected mode the hold is needed at every exit for money of a customer | The hold is the cover there | — |
| In native mode a second permit after a dead attempt counts again in the caps of the person; in connected mode once (`GRD-026`) | A lie about the first attempt must not be free | — |
| Two proofs are demanded from the amount `two_proofs_from`, which the signed policy holds for each class and currency; lowering it only demands more, so it acts at once and without `guard.loosenWait`, while raising it waits like any loosening (`GRD-031`, `GRD-032`). A class and currency for which the policy names no amount demands two proofs at every amount | The guard must not rely on a level that a taken-over engine names, and what is not known is refused | A signed policy |
| `two_proofs_from` is kept for the classes `person`, `company` and `code`, where a person confirms, and is compared with the amount with charges. A code and its hand-over carry one proof of the payer, so from that amount a code cannot pay. Approvers of a company are counted and also need two different proofs from the amount | The other classes have no confirmation of a payer that a second proof could join | `modules/guard.md` §4.2 |
| Where the rule of a company asks for two or more approvers, or two or more confirmations are given, each names the company in `for` | A second signer confirms for somebody else (`contracts/proofs.md`), and a confirmation without the name must not count beside another | `modules/guard.md` §4.2 |
| Mandates and destinations are kept in the chain of the registers alone; company rules, labels and the debit will are not stored, and what needs one is refused | Nothing is taken from a register that no checked operation has filled | `modules/guard.md` §2 |
| A company rule has no content that its administrators could confirm (the library declares no subject of the act `change`), so none enters and no mandate of a company | Stricter reading: no evidence, no entry | `GRD-012` |
| A destination enters with two staff (`wallet.guard.destination`); the confirmation of an owner has no content either and is refused | As above | `GRD-012` |
| A mandate needs a key (none on USSD) and is not entered while its person is quiet | It moves money later without a new confirmation | `GRD-011`, `GRD-012` |
| Every approval key that has not ended starts the quiet period of its person from the time it was added, also the first one and also if nobody reports it | The stricter reading of `GRD-011` | `modules/guard.md` §4.4 |
| A permit ends at `not_after` of its instruction, and its ID is made of the time and the hash of the instruction | No randomness in the decision; one instruction has one permit | `modules/guard.md` §2.9 |
| `hash` of a record is SHA-256 over `prev` and every column of the record but the signed statement and its hash, computed by the database | The program cannot forge or skip a record, and nothing that a record says stands outside the chain | `contracts/proofs.md` §12 |
| A request key or instruction ID that was used with another instruction is refused and not stored; a refusal for lack of the guard itself is never stored | The first answer of a key stays the only one; a fault of the guard is not a decision | `GRD-004` |
| A caller that the table of callers does not name gets `EVIDENCE_INVALID`; `guard.PutStop` without staff signatures refuses a lift | No name for a refused caller is listed in §8 | `modules/guard.md` §6 |
| The database holds each counter below the cap that the decision writes beside it, and the sum of permits of an account within its cover or hold | Rules that protect money stand in the database too | `GRD-021`, `GRD-022` |
| A report of a changed phone number starts the quiet period without its evidence being checked; the period begins when the guard learns of the event | A report only holds money back, so nothing is gained by refusing it | `modules/guard.md` §4.4 |
| Every key that was ever entered starts a quiet period, also one that has ended since. The end of a key is kept also if the key has not arrived | Ending a key must not shorten the period, and a late enrolment must not undo an end | `GRD-011`, `GRD-014` |
| `new_keys_hour` counts phones (every enrolment has a phone key). Without the cap every new key waits, and no operation releases a waiting key | What is not known is refused | An operation that releases, and the alarm of `GRD-017` |
| The list of a key ceremony is taken only into a register without staff keys. A signed content of an entry enters once, and an assignment signed before its right was last taken away is refused | A replayed or held back entry must not return what has ended | `contracts/proofs.md` §4 |
| A policy is signed with `ref` `guard_policy_<version>`, `op` `guard.SignPolicy` or `guard.ObjectPolicy`, and the effect `loosens` exactly if it loosens. Both signatures and an objection come from the safety console. The first policy waits its own `loosenWait` | The documents name no form; the number in the signed content keeps an older policy from replacing a newer one | A form in `contracts/proofs.md` |
| A lift needs two staff with `wallet.watch.lift`, the approving one in the safety console, with `ref` the ID of the order, `digest` of number, scope and level, and `op` `watch.SignLift`. The lift with the proofs of the person is refused | No content is defined that the proofs of a person would confirm | An act for it in `contracts/proofs.md` |
| The level of the cell is the narrowest one ordered since the last lift of the cell | An order without staff signatures must never widen | `GRD-018` |
| A release is signed with the kind `config`, `op` `guard.ApplyReleases` and `ref` its digest: prepared with `wallet.config.edit` or `approve`, approved with `wallet.config.approve`, ended with `approve`, `activate` or `emergency` | The documents name the class `S2` and no right for the guard | `platform-integration.md` §9 |
| Money of the institution (`loan_disbursement`, `network_settlement`, `network_cost`, `income_withdrawal`) leaves only if the institution is the payer. What staff sign for one payment names the account and the payer too | An instruction must not move the same signed payment to another purse | `modules/guard.md` §4.2 |
| A list signed by staff pays only `settlement_payout`, with `op` `settlement.ApproveBatch` | A list names no movement type, and no other operation stands for exactly one | A type in the items, `contracts/proofs.md` |
| Each approval of a file of payments names the company in `for`; an item for an outside payee needs the connector's exact match of its name | The content of a file names neither the company nor a name check | A row in the content of a file |
| A total of an online card approval is taken only in the currency of the request and not below its amount | No signed statement proves a rate, and the caps count the total | A rate in the statement of the request |
| A stop of a person, key, part, connector or release refuses wherever its word or consent is used, when the permit is decided and again when it is signed; a stopped part adds nothing to a register | A stop must reach what was decided before and what repeats without evidence | `GRD-015` |
| Only the connector of an attempt can say that it was not executed; one hold covers all parts of its movement together | Another connector knows nothing of the attempt; a repeated hold is the same money | `GRD-006`, `GRD-020` |
| The ceremony stands in for a right of administration only until two others have held it, and never for a holder whose right was ended | An end must not give a right back, even if it leaves nobody: then a new register is needed | `contracts/proofs.md` §4 |
| The role writes registers of keys, staff, policy, stops and releases only through database functions; a granted permit stands only beside a consent or a used statement, and counted | A row that decides is never written directly | `GRD-010`, `GRD-016` |
| Every change of such a register is kept with its signed proof in one chain whose end the guard seals with its own key (public key in the installation settings). The program builds the registers from the chain, checks every signature again as at its moment (a key when it is used), and any row or entry that differs is the alarm `GUARD_UNAVAILABLE` with register and row; no permit while it lasts | The database cannot check a signature, and its owner may be hostile | `GRD-001`, `GRD-010`, `GRD-016` |
| What adds power needs the seal; the end of a key and a report are written also while the key service is away | Taking away is never refused | `GRD-014` |
| No step on the database, pool or key service takes more than 4 s; the role of the module has a lock limit of 2 s and a statement limit of 3 s | A call that does not end in time is a refusal (`GRD-001`) | `guard` settings |
| Refusals of a permit stand in `permit`; a refusal that is a sign of a break-in also stands in `alarm` (for a stored one by a trigger, in the same transaction) with the part that asked and no other data. `CLASS_NOT_ALLOWED` and a register that does not prove itself are alarms too. A repeat of a stored refusal raises none; where an alarm cannot be written the answer is `GUARD_UNAVAILABLE` | A refusal that leaves no record, such as an unreadable instruction, must not be silent | `GRD-060`, `GRD-061` |
| The watch reads alarms and notices with the operation for the records. `guard.destinationChanged` is a notice with destination ID, owner, exit and state `registered` or `ended`; the guard holds no address, so another part of the cell tells the owner. No event `active` is written | The guard writes no events into the cell and keeps no addresses | `GRD-013`, `GRD-062` |
| The proof of a mandate or destination stands in the chain only sealed by the key service (`sealed1:`, a constraint of the database). Records and counters hold a keyed hash of `to_hash`; the signed permit keeps `to_hash` as [proofs](../contracts/proofs.md) §7 fixes it. The guard overwrites the clear buffers that it makes; values inside the types of `proofs` and of the caller's request are only dropped | `proofs` has no way to overwrite its values | `GRD-062`, `contracts/proofs.md` §7 |
| The registration of a gate is strict JSON; two staff with security keys from the installation settings of the gate sign its exact bytes (kind `config`, operation `gate.Register`, reference the system, effect `loosens`); a lower version is refused | The documents name no form; the gate has no copy of the staff key list | `GRD-073`, `GRD-076` |
| A message may hold something only at a registered place, also without money. No `\u` escapes; in XML no document type, entity, comment, raw section or prefix; no `:` inside a part of a destination. Forms: JSON, XML, fixed fields, columns; ISO 8583 cannot be registered | What two readers could read differently is refused | `GRD-071` |
| The gate compares the request key as reference, amounts with exactly the decimals of the currency (or in smallest units), and a text for cash with the registered template as a whole; sender names are registered exactly. The permit names no release: the registration version in force must be the instance's | The permit holds no other reference | `GRD-071`, `GRD-077` |
| Every stop order with a restriction holds (except `tighten` to level `normal` of the cell); an order for a key, release or module holds the permits made before it; a lift lifts nothing at the gate | The gate cannot tell what such a scope covers and cannot check the proofs of a lift | `GRD-075` |
| A permit taken and not finished is never sent again (outcome unknown); a redirect or a reply without the status field is `no_answer`; a reply that holds the credential is not passed on or kept | Unknown stays unknown | `GRD-072`, `GRD-074` |
| The result pages of `send` and `pay` show state and reference; the table of §8 is one general sentence | The refusal words are not in the answer | Add the codes and words of §8 |
| The programs read the JSON of `guard.proto` and `pin.proto` with own code; no code is generated | The allowed libraries hold no JSON reader without the backend's generator stack, and the definitions are ahead of the libraries | Generate the messages in this workspace when the libraries follow the definitions |
| Not served: `guard.RegisterMandate`, `RegisterDestination`, `RegisterCompanyRule`, `EndCompanyApprover`, `ListDestinations`, `GetPolicy`, `GetState`, `ListRefusals` | The library has no operation or needs members that the message does not have | Bring library and definition into agreement, then add the row of the table |
| On the wire `GetPermit` takes the signed instruction, `ReportPinSet` takes `party_id`, `set_at`, `pin_way`, `ProposePolicy.content` is the exact text that staff sign, answers hold less than the definition | The library checks or needs exactly this; nothing that it cannot check is filled in | Change the definition or the library |
| `ReportPhoneChange` does not judge the evidence; `ApplyReleases` reads and ignores `plugin` and `text_pack_digest` | The report only makes a person quiet; neither member is in what staff sign here | Check them in the library |
| `proof` of a PIN set and each `signatures` item of a list entry are Base64 of JSON with the members of the evidence of the library | `pin.proto` names no form | Name the form in `pin.proto` |
