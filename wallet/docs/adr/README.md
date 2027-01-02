# Decision Records

One short file per decision that is hard to reverse, affects several modules, or that a later reader would question. A record is not changed after it is accepted; a new record replaces it.

**Status:** `Accepted` — in force. `Proposed` — waits for the maintainer; work that depends on it does not start. `Replaced`, `Partly replaced` — see the newer record.

| Record | Decision | Status |
|---|---|---|
| [W-0001](w-0001-one-repository-one-way-dependency.md) | One repository; the wallet system depends on the platform, never the reverse | Accepted |
| [W-0002](w-0002-modular-monolith-roles.md) | Modules in one code base; no broker, no workflow product | Partly replaced by W-0014 and W-0015 |
| [W-0003](w-0003-database-pair-per-institution.md) | Two databases per institution: money apart from persons | Accepted |
| [W-0004](w-0004-ledger-on-postgresql.md) | An own double-entry ledger on PostgreSQL | Accepted |
| [W-0005](w-0005-native-or-connected.md) | Native or connected mode behind one interface | Accepted |
| [W-0006](w-0006-approval-methods.md) | Approval by payment signature or sealed PIN; the PIN stays outside plugins | Replaced by W-0016 |
| [W-0007](w-0007-connectors-out-of-process.md) | Connectors are separate programs with simulators and a conformance suite | Accepted |
| [W-0008](w-0008-structured-rules.md) | Rules are structured data, not expressions or scripts | Accepted |
| [W-0009](w-0009-portals.md) | Two portals, one look, one kit | Accepted; point 1 replaced by W-0017 |
| [W-0010](w-0010-audit-in-the-wallet.md) | The audit log of the wallet system stays in the wallet system | Accepted; point 3 replaced by W-0017 |
| [W-0011](w-0011-requirement-format.md) | Format of requirements | Accepted |
| [W-0012](w-0012-proprietary-licence.md) | Proprietary licence for everything in `wallet/` | Accepted; text needs legal review |
| [W-0013](w-0013-dependencies.md) | Allowed dependencies | Accepted; each library needs a passed safety check |
| [W-0014](w-0014-backend-in-rust.md) | The whole new backend is written in Rust | Accepted |
| [W-0015](w-0015-cells-and-parts.md) | Cells and parts: a break-in must be worth nothing | Accepted |
| [W-0016](w-0016-confirmation-evidence.md) | The person's own signature travels to the exit | Accepted; points 1 and 5 changed by W-0019 |
| [W-0017](w-0017-neutral-platform.md) | The plugin platform is neutral; staff access is part of the wallet system | Accepted |
| [W-0018](w-0018-causes-witnesses-replay.md) | Every change has a cause; evidence leaves at once; recovery plays the genuine payments again | Accepted |
| [W-0019](w-0019-functions-of-the-platform.md) | Security functions belong to the platform; the cell sends codes and values | Accepted |
| [W-0020](w-0020-every-country.md) | Usable in every country: places, collections and rights set by law | Accepted |
| [W-0021](w-0021-four-open-accesses.md) | End of a payout account, sign-in of the console, first entry of a PIN, content of events | Accepted |
| [W-0022](w-0022-answers-people.md) | Answers to the open questions of sign-in, onboarding, support and security centre | Accepted |
| [W-0023](w-0023-ending-a-saving-rule.md) | Ending a saving rule needs the PIN, pausing does not | Accepted |
| [W-0024](w-0024-answers-business.md) | Answers to the open questions of business banking, marketplace and insights | Accepted |
| [W-0025](w-0025-guarantor-view.md) | What a guarantor sees before the answer | Accepted |
| [W-0026](w-0026-answers-from-the-documents.md) | Four questions that the documents answer; search before asking | Accepted |
| [W-0027](w-0027-answers-money-and-products.md) | Answers to the open questions of money, partners and products | Accepted |
| [W-0028](w-0028-one-running-system.md) | Rows for one running system and for new laws | Accepted |
| [W-0035](w-0035-answers-and-four-products.md) | Questions that the documents answer; rows for four products | Accepted |
| [W-0036](w-0036-calls-inside-a-program.md) | Modules of one program call each other inside it | Accepted |
| [W-0037](w-0037-answers-to-the-sheet.md) | Answers to the sheet of questions | Accepted |
| [W-0038](w-0038-one-payment-for-several-sellers.md) | One payment for several sellers is a container of shop payments | Accepted |
| [W-0039](w-0039-encrypted-file-store.md) | Files are sealed by the program before they reach the object store | Accepted |

## Form

`# W-NNNN Title`, then **Status**, **Context**, **Decision**, **Consequences**, **Alternatives considered**. Length: at most two pages.
