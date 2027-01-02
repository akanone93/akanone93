<!--
SPDX-FileCopyrightText: 2026 Plux contributors
SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
-->

# Instructions for Institutions

Six instructions that every release carries (`QLT-063`): installation, daily work, key ceremony, change of version, recovery and leaving. They say who does what, in which order, and how to see that a step holds. Reasons and rules stand in the documents that are linked; if they differ, those count.

**What cannot be done yet** is marked with **Open** and the part it waits for. Such a step is never replaced by work by hand: without it the installation does not go `live`. Nobody but the writer has carried these instructions out yet, so `QLT-063` is not fulfilled.

Before any of them: work with two persons where the text says "both", never give a key or a sign-in to somebody else, and stop at the first step that does not show what it should.

## 1. Installation

Result: an empty cell with the settings of the institution, and the release in force.

| Step | Who | What | Holds when |
|---|---|---|---|
| 1 | Both administrators of the cell | Compare the digest of the release and its two signatures with the notice of the release line. Read out the public key of the release line from a second source | Both digests and the key are equal |
| 2 | Administrator | Prepare the machines and database servers of the [architecture](architecture.md) §4, one administration for each group (`ARC-086`) | **Open:** images and proven machines (`ARC-082`, `ARC-083`) |
| 3 | Administrator | Write the file of the cell with the names below | — |
| 4 | Administrator | `walletctl cell create <file>` on the machine of the database | The answer is `cell created` with the number of migrations. A second call is refused, because the release is in force |
| 5 | Custodians | Key ceremony, §3 | The record is signed |
| 6 | Administrator | Start the programs: first the one with `configuration`, then `people`, `risk`, the engine, then all others | Every program serves; a wrong setting ends it at the start with the name of the key |
| 7 | Administrator | `walletctl ledger prove <file>` | The list `differences` is empty, exit code 0. Exit code 2 names differences: stop |
| 8 | `institution_admin` | Sign roles and persons, each with a second person ([staff](modules/staff.md) §4) | No conflict is shown |
| 9 | All named roles | Go through the [launch checklist](modules/migration.md#14-launch-checklist). A point is done with its proof | Every point has a proof |

The file of the cell has one `name = value` for each line. An unknown, missing or doubled name is refused.

| Name | Value |
|---|---|
| `cell.id`, `cell.environment` | ID of the cell; `test` or `live` |
| `cell.institution`, `cell.code`, `cell.legalName`, `cell.country`, `cell.currency`, `cell.organisation` | What the contract says of the institution |
| `database.address`, `database.name`, `database.administrator` | An address of this machine only; the name; the sign-in that creates the database and is used by no later step |
| `keys.folder` | The folder in which each program finds its own keys |
| `release.folder`, `release.key` | The signed release and the public key of step 1 |

If step 4 stops, repair the cause and start it again with the same file: it finds what was done and goes on. Never delete a key that it has made; what was sealed with it could not be read again.

To see a cell before there are machines: `cell-sim up <folder>` starts one with generated data on a single computer. It is never used for real money.

## 2. Daily work

| When | Who | What | More |
|---|---|---|---|
| Start of the day | `finance_controller` | Day closing and proof of yesterday are complete, and safeguarded money covers what is owed. If not, no payout of the institution leaves | [ledger](modules/ledger.md), [wallets](modules/wallets.md) §4.3 |
| Start of each shift | Every team | Read and accept the hand-over note; it names no customer | [operations](modules/operations.md) §4 |
| All day | Every team | Take the next item of the queue, not the one that is easiest. What needs two signatures waits for the second person; nobody lends a security key | [operations](modules/operations.md) §18 |
| All day | `engineer` | For each alert: its row in the [runbooks](runbooks.md), first step first | [runbooks](runbooks.md) |
| All day | Anybody | Money leaves that should not: press the stop. One person is enough; an apology costs less than a payment | [recovery](recovery.md) §2 |
| End of the day | Named persons | Sign the checklist, each point done or not done with its reason | `ops.checklistDue` |
| Each week | `compliance_officer` | Read the reports that wait for a signature, and their last day | [reporting](modules/reporting.md) |
| Each month | `institution_admin` | Drills of the month and reviews of rights | [recovery](recovery.md) §9 |

**Help from the maker.** The maker has no access to `live` and never needs one. Ask in the operations portal for an export of the kind `help`; a second person signs it. It holds versions, digests of settings, states, error codes and technical IDs. Read it before you send it: it must hold no name, number or amount. Never send a picture of a screen or a copy of a database instead.

## 3. Key ceremony

The rules and the list of keys stand in [security](security.md) §3.2 and §3.3.

1. Choose two custodians who administer nothing in the installation, and a third who keeps a part of the copies. Write names, place, date, cell, key and purpose into the record.
2. Compare the device with its delivery note. No telephone and no other computer is in the room.
3. The programs make the keys of the PIN service, the guard and the watch themselves at their first start, in the presence of both custodians. No key is typed, and none is shown.
4. One custodian reads the public part or check value out, the other compares it with the display. Both write it down.
5. For the keys that §3.3 names, make the sealed copy. Three persons take one part each to three different places.
6. Test each copy at once: two parts open it, one part does not.
7. Both sign the key into use. The record and its hash go to the archive.
8. Switch the device off and seal it. Write the number of the seal down.

A step that went wrong ends the ceremony: destroy the key, write down why, begin again at 1.

**Open:** the key service and its device, and with them the ceremony of all other keys. Until then a cell with keys in files serves `test` only.

## 4. Change of version

Programs of two neighbouring versions work together, so nobody waits for a pause.

| Step | Who | What | Holds when |
|---|---|---|---|
| 1 | `engineer` | Read the notes of the release: changes of settings, end of security corrections (`QLT-064`), and what cannot be taken back | Every new setting has a value or a default |
| 2 | Administrators | Digest and signatures, as §1 step 1 | Equal |
| 3 | `engineer` | Install it in `test` and play one day | Day closing and `walletctl ledger prove` without differences |
| 4 | `engineer`, `finance_controller` | Choose a time without day closing and payouts. Prove the ledger of `live` | No differences |
| 5 | Administrator | Apply the migrations with `walletctl cell migrate`. They only add; the running version goes on | The programs of the old version serve |
| 6 | Administrator | Replace one instance of one part and wait 15 min; then one after the other. Guard, PIN service, gates and watch are never changed within 30 days of the cell (`ARC-095`) | Errors and times stay as before |
| 7 | `finance_controller` | Prove the ledger again | No differences |
| 8 | Administrator | If a step fails: put the build of before back for the part concerned. Migrations stay | The old build serves |

On one machine, `walletctl part replace <file>` puts an approved build in the place of a program and `walletctl part rollback <file>` goes back to an earlier one ([recovery](recovery.md) §6.1). Exit code 0: the new program is ready. 2: it was not ready in time, and the line says what stands now. 1: nothing was carried out.

**Open:** the same over several instances and machines; the step prints the plan for it, which needs the orchestrator and the identities of machines (`ARC-083`).

## 5. Recovery

First stop, then look, then repair. The full order is in [recovery](recovery.md) §2 to §4.

1. **Stop.** One safety person sets the level: `safe` if money is in doubt, `read_only` if books are, `closed` if reading is. Nobody waits for a proof.
2. **Preserve.** Switch nothing off and delete nothing before memory, disks and databases are copied to the archive.
3. **Report.** Make the damage report. Decide with two persons what is proven, possible and excluded.
4. **Inform.** The deadlines of the authorities run from the moment of knowledge ([security](security.md) §8.3). Use the prepared texts.
5. **Build new.** New machines, new keys (§3), programs from the release line. Nothing comes from the old cell except data that was compared with the roots.
6. **Restore and replay.** Restore to the point of trust, then replay by proof. A payment without a genuine proof is not repeated.
7. **Compare.** Statements of banks, networks and the card processor; `walletctl ledger prove`; the sums of the watch. One unit of difference: the cell stays closed.
8. **Open** at `safe`, then step by step, each time with two persons, never on the same day to `normal`.
9. **Learn.** Within ten working days: cause, what would have shown it earlier, one test that fails without the correction.

If only one part is broken, do not rebuild: use its row in the [runbooks](runbooks.md) and [recovery](recovery.md) §5.1, which says what works without it.

Every night the machine runs `walletctl cell prepare <file>` by itself. The file is that of the cell with another `database.name`, which ends with `_prepared`, and `keys.folder` holds the file `prove` with the key of the proof. The program builds an empty cell, checks it in six ways, signs the result and throws the cell away. Exit code 0: it can be built. 2: a check does not hold. 1: it was not carried out; the unfinished cell stays for the one who looks for the cause, until the next night. It never touches a database with another ending, or one that holds a person or a booking.

For step 6, `walletctl cell restore <file>` builds the state of a minute into an empty place and `walletctl cell replay <file>` lists what lies after that minute ([recovery](recovery.md) §6.1). Right after every base backup, `walletctl cell numbers <file>` writes what the backup states; the file is kept with it. Exit code 0 of a restore: proven, and the cell is closed. 2: not proven, and the restored server is stopped.

**Open:** the archive outside the cell, applying the listed movements (`MOV-118`), `cell.level` as a program (the watch has no operation for it), and the step that opens a restored cell.

## 6. Leaving the product

The institution takes all data with it, and no customer loses money or proof.

| Step | Who | What | More |
|---|---|---|---|
| 1 | Institution | Give notice in writing; agree on the last day of new customers, of payments and of access | Contract |
| 2 | `compliance_officer` | Tell the authority and the customers within the periods of the country. Write what happens to balances, standing orders and cards | [configuration](modules/configuration.md) |
| 3 | `finance_operator`, `finance_controller` | Start the full export (`migration.StartFullExport`, two persons). It is encrypted for the key of the institution | `MIG-081` |
| 4 | Institution | Read the export without any program of this system. Compare number of records, sums and hashes with the manifest | Every difference is explained before step 5 |
| 5 | `finance_controller` | Move the balances. The sum of all wallets, what is on its way and the safeguarded money are equal on both sides | [migration](modules/migration.md) §5.9 |
| 6 | `support_lead`, `finance_controller` | Close what stays open: disputes, claims, loans, payouts to shops and agents. Money whose owner is not found goes to the place that the law names | [wallets](modules/wallets.md) |
| 7 | `engineer` | End the credentials at banks, networks and processors. Each of them confirms the end | [connectors](modules/connectors.md) |
| 8 | Two persons | Confirm the deletion (`migration.ConfirmDeletion`) once the period of retention has ended. Before, the system refuses | `MIG-082` |
| 9 | Custodians | Destroy the keys, §3, with proof that nothing depends on them. Keep the certificate of deletion | [security](security.md) §3.3 |

Papers that customers have received can still be checked with the public certificates; publish these with the last statement.
