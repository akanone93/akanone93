# Damage, Recovery and Clean Continuation (`RCV`)

What happens from the first sign of an intruder until the bank works normally again. The plan assumes that the attacker is still inside, reads the plan, and tries to destroy traces and backups. It does not depend on finding the attacker: it replaces everything that could have been touched and keeps what can be proven.

## 1. Targets

| Step | Target | Measured |
|---|---|---|
| False movement of money is found | 3 s | From the transaction to the verdict |
| Any other abnormal act is found | 60 s | From the act to the finding |
| The part or exit is stopped | 5 s | From the finding to the last confirmation |
| First damage report | 15 min | From the order to the complete report |
| A key or credential is replaced everywhere | 15 min | From the decision to the refusal of the old one |
| A single program is replaced by a clean one | 5 s | From the end of the old to the first request of the new |
| A clean cell, empty | 60 min | From the order to the end of its own checks |
| A clean cell with all genuine data, at the level `safe` | 2 h | From the order to the first payment |
| Data lost | None that has a proof | Comparison with the archive |

They are measured in every drill (§9) and shown in the safety console. A target that was missed is a finding.

## 2. From sign to stop

```mermaid
flowchart LR
  A[Sign: verdict, record, decoy, person] --> B{Rule of the watch}
  B -->|automatic| C[Stop: account, part, exit, cell]
  B -->|call| D[Safety staff]
  D --> C
  C --> E[Copy of memory and state to the archive]
  E --> F[Clean instance or clean cell]
  E --> G[Damage report]
  G --> H{What can be believed?}
  H -->|one part| F
  H -->|unclear| I[Rebuild of the cell]
```

1. Software stops first ([watch](modules/watch.md) §15). Nobody has to be asked, and nobody can be talked out of it.
2. Before a program or machine is replaced, its memory and state are copied to the archive. It is never repaired or examined while it works.
3. A clean instance takes over at once. If the same thing happens to it, the fault is in the build or in the data: the part stays stopped and the release line is asked for the last build without the fault.
4. If the finding concerns a key of value, the guard, the release line, or parts of more than one zone, the cell is rebuilt (§4).

## 3. Damage report

Written by the watch from records, causes, roots and statements. No knowledge of the attack is needed. The input is one of: part, instance, build, key, staff person, machine, or a range of time.

| Section | Question | Source |
|---|---|---|
| Time | Since when could this have been going on? First deviation, first use of the build, last witnessed minute without one | Records, roots |
| Reach | What could the part call, read, change and sign? | Call table, rights, profile |
| Calls | What did it call, how often, what was refused? | Records of both sides |
| Changes | Which rows did it change, with which causes? Which have none? | Change stream |
| Money | Which movements are `proven`, `unproven`, `false`? What left the system, where to? | Second bookkeeping, gates, statements |
| Persons | Whose data was read, whose could have been read, which classes of data? | Records of `people`, key service |
| Keys | Which keys were used, how often, for what? Which signatures have no known reason? | Log of the key service |
| Messages | What was sent to customers, partners and authorities? | Gates |
| Others | Which other parts did it speak to after the first deviation? The same questions for them | Records |
| Point of trust | Up to which minute do all chains, roots and verdicts fit? | Roots |

Every line is marked `proven` (evidence in the archive), `possible` (the part could have done it) or `excluded` (it could not, with the reason). The report ends with proposals: what to replace, which movements to undo, whom to inform and until when the law asks for it ([security](security.md) §8). Staff decide; the report does not act.

The report also exists as a file for authorities, with the proofs that an outsider can check with the public keys.

## 4. Rebuilding a cell

```mermaid
flowchart TB
  S1[1 Close: level read_only or closed] --> S2[2 Preserve: copy, end all identities]
  S2 --> S3[3 New place: machines, network, database servers from approved images]
  S3 --> S4[4 New roots: keys, certificates, credentials]
  S4 --> S5[5 Restore to the point of trust]
  S5 --> S6[6 Replay by proof]
  S6 --> S7[7 Compare with banks, networks, phones]
  S7 --> S8[8 Open at safe, raise step by step]
```

| Step | Content | Approval |
|---|---|---|
| 1 Close | The cell goes to `read_only`, or `closed` if reading is in doubt. Balances are shown from the watch's own computation with their time | One safety person, or software |
| 2 Preserve | Memory, disks and databases are copied to the archive and sealed. All identities, sessions, permits and credentials of the cell end. The old cell keeps no connection | — |
| 3 New place | Machines, networks and servers are created from the release line in a clean account. Nothing is copied from the old cell except through step 5. The builds are the last ones without the fault | `S3` |
| 4 New roots | New keys in a new partition, new certificates. Credentials of external systems are exchanged with them; the prepared second credential of each gate is used first | `S3`, custodians for ceremony keys |
| 5 Restore | Databases to the point of trust from the archive. Every restored day is compared with its roots | `S3` |
| 6 Replay | §4.1 | — |
| 7 Compare | Statements of banks and networks, card processor, float of agents, receipts on phones | — |
| 8 Open | Level `safe`, then `tightened`, each after its checks; `normal` after `staff.loosenWait` in sight of all | `S3`, for `normal` `S4` |

A second empty cell is always prepared: images, network and database servers of step 3 are created every night, tested and thrown away, so that the first hour of an emergency does not consist of finding out what no longer works.

### 4.1 Replay by proof

After the point of trust, the database is not believed. What happened since then is taken from the archive, in the order of the roots:

| Kind of change | Applied again when | Otherwise |
|---|---|---|
| Movement of a person or company | The confirmation is genuine and unused | Left out |
| Movement from outside | The original message was stored by a gate or `callback`, and the statement of the bank or network contains it | Waits for the statement |
| Movement by rule | The rule is signed and gives the same amount for the same inputs | Computed anew |
| Movement by staff | Two signatures are genuine | Left out, shown to staff |
| Money that really left without a genuine proof | Always, as a loss of the institution (`5400`), never of the customer | — |
| Phone, PIN, address, consent, limit of a person | The person's own confirmation or PIN proof is genuine | The old value stays, and the person is asked at the next sign-in |
| Configuration, rights, products | The signatures are genuine | Left out |
| Decisions of the system (risk, screening, texts) | Taken anew | — |

The engine gives every repeated movement its old ID, time, reference and state, so receipts stay valid. For the customer a genuine payment was never gone. The result is compared with the watch's own bookkeeping: both must be equal to the last unit before the cell opens.

### 4.2 What customers do

Nothing in most cases. Their keys lie in their phones and were never in the cell. They sign in once more, because all sessions have ended. A person is asked for a new PIN only if the PIN service was taken and the PIN was entered during that time. A person whose data was read is told what was read, when, and what it means, in the app and by letter where the law asks for it.

## 5. Service levels

The level of a cell is one signed value that every part reads from the stop orders. Going down needs one person or a rule; going up needs two.

| | `normal` | `tightened` | `safe` | `read_only` | `closed` |
|---|---|---|---|---|---|
| Balance and history | yes | yes | yes | from the watch, with its time | no |
| Payments inside the system | yes | yes | yes, to people paid before, up to the quiet cap | no | no |
| Payments out | yes | reduced caps | to destinations used before, up to the quiet cap | no | no |
| Cash at agents | yes | reduced caps | up to the quiet cap | no | no |
| Card payments | yes | reduced caps | up to the quiet cap | refused | refused |
| Incoming money | yes | yes | booked, usable inside | received, booked later | received, booked later |
| New phone, new PIN, higher limit | yes | with doubled quiet period | no | no | no |
| New customers | yes | yes | no | no | no |
| Staff: service for customers | yes | yes | yes | reading | no |
| Staff: money and configuration | yes | every action one class higher | only stopping | no | no |
| Emergency stop, blocking a card, status page | yes | yes | yes | yes | yes |

The app and USSD show a text for each level, written in advance in every language: what works, what does not, that the money is safe, and when the next news comes. Agents and merchants get their own text. The texts belong to the plugin `access`, which is part of the installed app, so they appear also when nothing can be reached. On USSD they come from the plugins of the menu.

### 5.1 What still works when something is missing

| Missing | Effect |
|---|---|
| Plugin platform | The app opens with the last plugins. If the gateway is missing, the phone reaches `api` through a second address of the cell with the same sealed calls. USSD is closed until its server is back. New releases wait |
| Release line | Nothing for running parts. A program that ends is started again from the store of the machine, with its approved build |
| Watch | Reduced caps after 10 min, `safe` after 60 min. Actions of the classes `S3` and `S4` wait for their second look (`STF-038`) |
| Guard, PIN service | [guard](modules/guard.md) §4.8. Without the PIN service, confirmation with biometrics continues |
| A gate or external system | Only what needs this system waits |
| `people` | Payments inside continue; names show as saved on the phone; messages wait |
| `risk` | The rule of each movement type for a missing decision: refuse or hold |
| `identity` | Signed-in customers continue until their token ends (5 min) |
| Key service of a zone | The parts of this zone that sign or open values stop; others continue |
| Database `core` | Movements stop; balances are shown from the watch with their time |
| Database `vault` | As `people` and `identity` |
| Object storage | Documents and uploads wait |
| A whole place | The replica takes over within 60 s without loss |
| Internet of the institution | USSD, agents and cards continue where their lines exist |

## 6. Procedures

Every procedure is a tested program step of `walletctl`, not a text to be typed. Each has a name, a class of approval, a target time and a test that runs it in every release.

| Name | Does | Class |
|---|---|---|
| `part.replace` | Ends an instance or part and starts clean ones | `S1` |
| `part.rollback` | Goes back to an earlier approved build; at most 5 min | `S2` |
| `key.replace` | New key, old one refused everywhere, list of its uses | `S3` |
| `credential.replace` | Uses the prepared second credential of a gate, orders a new one | `S3` |
| `cell.prepare` | Builds an empty cell and tests it; runs every night | — |
| `cell.restore` | Restores to a minute and compares with the roots | `S3` |
| `cell.replay` | Replay by proof with its report | `S3` |
| `cell.compare` | Comparison with outside statements | `S2` |
| `cell.level` | Changes the service level | `S3`, up to `normal` `S4`. If every finding behind the level was dismissed, then `S3` is enough for `normal` as well |
| `books.undo` | Undoes the movements of a list that the damage report calls `false` | `S3` |
| `people.inform` | Prepares the messages to the persons concerned | `S3` |
| `day.repeat` | Repeats a stopped day closing | `S2` |

### 6.1 What `walletctl` does today

Every step reads one file, asks nothing, prints one result and can be called again after a stop. The tool checks no class of approval, and no other program checks it for these calls: the two approvals of emergency access ([staff](modules/staff.md)) are asked and recorded by people before a named person runs them. The archived log carries no signature; a changed log is found only where the ledger, the chains or the replay show it.

| Call | Settings besides `cell.id`, `database.address`, `database.name`, `keys.folder` | What it proves |
|---|---|---|
| `cell numbers` | — | Signed time, SHA-256 of the backup manifest (`numbers.manifest`) and of its `postgresql.auto.conf`, and heads of the record chains of every schema, written right after a base backup; none or 100 000 chains are refused |
| `cell restore` | `restore.base` (plain base backup with its manifest), `restore.log`, `restore.place`, `restore.minute`, `restore.programs` (`pg_ctl`, `pg_verifybackup`, `postgres`), `restore.statement` | The minute is not before that time, the copy that runs is checked against the manifest that the statement names, the log reaches the minute, no chain is behind the statement, the ledger agrees with its signed roots. The restored server reads its rules from the place and admits only `wallet_owner` and `engine`, and no replication, so no part signs in and nothing leaves. A place whose rules were changed after the proof is refused and left as it is |
| `cell replay` | `replay.minute`; the database is a preserved copy of the old cell | Report of the movements after the minute with ID, amount and whether a signed root covers them. Nothing is applied |
| `part replace`, `part rollback` | Only `part.name`, `part.program`, `part.config`, `part.builds`, `part.digest`, `part.health`, `part.wait` (1–300 s), `release.key` | The build stands in the signed list `approved` of the release line (a first line `list <number>`, then lines `<part> <number> <sha256>`, signature in `approved.sig` over `wallet-approved-builds-v1`, a line break and the list); only a rollback takes a lower number; a list with a lower number of its own than one already accepted (kept beside the program in `.list`) is refused; the program says on `/readyz` that it is ready, or the build of before stands again |

`cell.level` has no program: the level is a stop order of the watch, and the watch offers no operation for it.

## 7. Everything is replaced all the time

Recovery works on the bad day because it is what happens on every other day.

| What | Replaced at the latest after | How |
|---|---|---|
| Certificate of a program | 1 h | By itself |
| Instance of a program | 24 h, at an unforeseeable moment | One after the other |
| Machine | 7 days | New image, never an update in place |
| Channel key of `api` | 24 h | [platform integration](platform-integration.md) §4 |
| Database password | — | There is none |
| Credential of a gate | 90 days, or as the external system allows | Second credential becomes the first |
| Signing keys | [security](security.md) §3 | With overlap |
| Rights of staff | 12 months, or 90 days unused | [staff](modules/staff.md) §4.3 |
| Empty cell | Every night | `cell.prepare` |

An intruder who has not been found is thrown out by this at least once a day and must break in again. Each attempt leaves records.

## 8. Copies

| Copy | Place and administration | Content | Changeable |
|---|---|---|---|
| Replica | Second zone of the cell | Everything, at the same moment | Yes: it follows every change, also a false one |
| Archive | Safety zone, own administration | Database copies with the log of every change, proofs, records, roots, builds, configuration | No: write once, fixed time, also for the operator |
| Distant copy | Third place, other supplier or the institution | Daily extract of the archive, encrypted to keys that three custodians hold in parts | No, and not reachable from any system |

The distant copy holds in addition the **continuity file**: for every wallet the balance, the owner's reference and the movements of 90 days in a documented form. With it another system can pay customers their money even if nothing of this one is left.

A copy counts only after a restore from it has been tested. The keys of the copies are kept so that no administrator of a cell can use them.

**Ransom.** Data that is encrypted or deleted in the cell exists in the archive up to the last second. The cell is rebuilt; nobody negotiates about data. Stolen copies are encrypted per person and worthless without the key service.

## 9. Drills

| Drill | How often | What |
|---|---|---|
| Kill | Every day in `test`, every week in `live` | A random instance, machine or connection ends without warning |
| Stop | Every week | One exit in `test`, one decoy connector in `live`: time until the last confirmation |
| Restore and replay | Every month | Yesterday's data of each cell into an empty cell, with an injected set of false movements; result compared with the watch |
| Key | Every month | A key drawn by lot is replaced against the clock |
| Planted intruder | Every release, and continuously by attack programs | Each row of the [breach analysis](breach-analysis.md) |
| Clean room | Every quarter | A complete cell from the distant copy only, in an account that has never been used |
| People | Every quarter | Safety staff, custodians and management play a case with real tools; includes a false call of the "director" |
| Year | Once a year | Failure of a place in `live` with the institution, its bank and one network |

## 10. Requirements

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `RCV-001` | Every target of §1 **MUST** be measured automatically in the drill that belongs to it, and shown with its last value and date. | F, E | High | SPEC |
| `RCV-002` | Before an instance or machine is replaced because of a finding, a copy of its memory and state **MUST** go to the archive, without help of the program itself. | F, S | High | SPEC |
| `RCV-003` | The damage report **MUST** have all sections of §3 and mark every line as `proven`, `possible` or `excluded`. For each planted intruder of the breach tests it **MUST** name everything that the intruder did. | S, E | High | WIP |
| `RCV-004` | A rebuilt cell **MUST** take nothing from the old one except data that was compared with the roots, and proofs. Programs, configuration of machines, scripts and keys **MUST** come from the release line and new ceremonies. | S, R | High | WIP |
| `RCV-005` | The replay **MUST** apply each movement with a genuine proof exactly once with its old ID, time, reference and state, and **MUST NOT** apply one without. | P, F, S | High | WIP |
| `RCV-006` | After the replay, the sums and balances of the engine **MUST** equal those of the watch for every account. If one unit differs, then the cell **MUST NOT** open. | P, F | High | WIP |
| `RCV-007` | The replay **MUST** handle at least 2,000 movements per second on RI-1 and **MUST** continue after an interruption where it stopped. | L, F | Medium | WIP |
| `RCV-008` | Money that left without a genuine proof **MUST** be booked as a loss of the institution. No wallet of a customer **MUST** be lower because of it. | I, E | High | WIP |
| `RCV-009` | A change of phone, PIN, address, limit or consent without a genuine proof **MUST** be undone, and the person **MUST** be asked at the next sign-in. | I, E | High | WIP |
| `RCV-010` | Every part **MUST** know the service levels of §5 and refuse what its level does not allow, by itself, within 5 s after a change. The table of §5 **MUST** be data from which the tests are generated. | E, S, F | High | WIP |
| `RCV-011` | The texts of every service level **MUST** be on the phone in all languages of the institution before they are needed, and appear without a connection. | E | High | SPEC |
| `RCV-012` | Each row of §5.1 **MUST** be tested by taking the thing away under load. | F, E | High | SPEC |
| `RCV-013` | The procedures of §6 **MUST** be programs that run without typing on a machine, check their own result, and can be repeated after an interruption. | F, E | High | WIP |
| `RCV-014` | The archive **MUST** receive every committed transaction within 5 s, at a place where neither the cell's administrators nor its programs can change or delete. | F, S | High | SPEC |
| `RCV-015` | The distant copy **MUST** be complete every day, open only with the parts of two of three custodians, and be read back in part every week as a test. | F, R | High | SPEC |
| `RCV-016` | The continuity file **MUST** be readable with its written description alone. A test **MUST** read it with a program that shares no code with the wallet system and pay out from it. | C, F | High | WIP |
| `RCV-017` | All drills of §9 **MUST** run at their times. A drill that was left out or failed **MUST** be shown to the institution's management until it has passed. | R, E | High | SPEC |
| `RCV-018` | While a cell is rebuilt, other cells of the installation **MUST** continue without a change of their latency. | F, L | High | SPEC |
| `RCV-019` | Every gate **MUST** have a prepared second credential, tested once a month, where the external system allows two. | C, R | High | SPEC |

## 11. Settings

| Key | Default | Bounds | Set by | Change |
|---|---|---|---|---|
| `recovery.nightlyCell` | on | on in `live` | Installation | Four-eyes |
| `recovery.archiveKeep` | 35 d of every second, 13 months of every day | At least the default | Country | Four-eyes |
| `recovery.distantPlace` | — (must be set before `live`) | Another place and administration | Institution | Four-eyes |
| `recovery.informDeadline` | 72 h | 1–72 h | Country | Four-eyes |

## 12. Acceptance examples

| ID | Given | When | Then |
|---|---|---|---|
| `RCV-003/a` | A planted intruder in `service` for `support` reads 40 conversations, tries two foreign operations and changes one row directly | The report is ordered for this part | It lists the 40 persons as `proven`, all persons with open conversations as `possible`, both refused calls, and the row without a cause |
| `RCV-005/a` | At 10:00 an intruder takes the engine. Until 10:07 customers make 9,300 genuine payments, and the intruder writes 200 false ones | The cell is rebuilt with the point of trust 09:59 | All 9,300 exist with their old references; none of the 200 exists; both ledgers are equal |
| `RCV-006/a` | One proof is damaged on purpose in the archive | The replay ends | The difference of one movement is shown, and the cell does not open until staff have decided it |
| `RCV-008/a` | Two parts were taken together, and ETB 90,000 left without a genuine confirmation | The replay runs | ETB 90,000 is on `5400`; the customers have their full balances |
| `RCV-010/a` | The level changes from `normal` to `safe` under full load | 5 s have passed | A payment to a new receiver is refused with the text of the level; a small payment to a known receiver succeeds |
| `RCV-011/a` | A phone without a connection; the bank is at `read_only` | The customer opens the app after the last contact showed this level | The text of the level is shown with the time of the last contact |
| `RCV-014/a` | All disks and backups of the cell are encrypted by an intruder at 03:12:40 | The archive is read | It contains every transaction committed until at least 03:12:35 |
| `RCV-016/a` | Only the continuity file and its description | An independent program reads it | The sum of balances equals the last witnessed total, and a payout list is produced |

## 13. Decisions taken here

| Decision | Reason | How to change it |
|---|---|---|
| A taken cell is replaced, never cleaned | Nobody can prove that a cleaned machine is clean | — |
| Losses by a break-in are carried by the institution | The customer has confirmed nothing | Law of the country |
| Balances in an emergency come from the watch | They are computed from proofs and lie outside the cell | — |
| The nightly empty cell is built and thrown away | A plan that is not carried out does not work | `recovery.nightlyCell` |
| No payment of ransom is planned for | Nothing that could be bought back is missing | Decision of the institution |
| The written description of the continuity file is [recovery/reader/CONTINUITY.md](../recovery/reader/CONTINUITY.md): sealed with AES-256-GCM to a file key of the custodians, signed with Ed25519 | `RCV-016` asks that the description alone is enough; both are in the standard library of common languages | A new version number in the first line |
| A continuity file holds proven movements only, and a cell is paid out from it once, also from a newer file | A payment twice cannot be taken back | — |
| The replay believes no row by itself: it replays from the first entry into an empty engine and judges every movement, also those before the point of trust. The facts of a row are those of its first appearance | A database that was taken can rewrite any row later | — |
| Applied again are payments between wallets and to a bank or the instant network with the person's confirmation, and money from outside with the original message and the statement. Every other type, reversals, exchange, a later day and acting for another have no check yet and are left out and named | What cannot be checked is not proven | A check for the type |
| The comparison is of every account with owner, currency and balance, of the sums by currency, and of the proven movements one by one; the watch's proven movements alone count in its books | Two missing movements that cancel out change no balance | — |
| An exit opens when the outside statement holds nothing unexplained and two staff have signed that very comparison; an exit that the installation did not enter stays closed | `QLT-035` in the stricter reading | — |
| What the statement of an exit shows as gone and no proven movement explains is booked from `5400` to the clearing account that it left through, after every proven movement is in the engine. A proven movement explains one departure to its receiver, up to its amount | `RCV-008`: a second or a larger payment has no proof | — |
| A change of phone, PIN, address, limit or consent is kept only with a genuine PIN proof of the person whose `sh` is `SignedBytes::new(cell, {attribute, key, party, value}, "").hash()`, purpose `change` for the PIN and `approve` else, counted once. A value that never had a proof is left unset | The shared library declares no subject for the act `change`, so no other confirmation of a change can be read | Declare the subjects in `proofs` and check the approval here |
| Nothing is booked as a loss for a movement that the build cannot judge, such as a type or a form without a check: the exit stays closed and staff decide | A loss cannot be taken back, and the proof may be genuine | A check for the type |
| Entries of the archive after the last root are read where they follow the witnessed chain; money in them counts only by its proof, and the clean room takes none of their bytes | `QLT-032` asks for the last seconds, `RCV-004` for compared data | — |
| A replay runs only while the new cell is closed | What an open cell has done since must not be mixed with the old | — |
| The plan of a rebuild is data in `wallet-recovery` (`plan`): programs, machine configuration and scripts from the release line, keys from a new ceremony, data and proofs from the archive or, byte for byte equal to what the roots cover, from the old cell | `RCV-004` | A row of the plan |
