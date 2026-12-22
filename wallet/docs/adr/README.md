# Decision Records

One short file per decision that is hard to reverse, affects several modules, or that a later reader would question. A record is not changed after it is accepted; a new record replaces it.

**Status:** `Accepted` — in force. `Proposed` — waits for the maintainer; work that depends on it does not start. `Replaced` — see the newer record.

| Record | Decision | Status |
|---|---|---|
| [W-0001](w-0001-one-repository-one-way-dependency.md) | One repository; the wallet system depends on the platform, never the reverse | Accepted |
| [W-0002](w-0002-modular-monolith-roles.md) | One backend program with roles; no broker, no workflow product | Accepted |
| [W-0003](w-0003-database-pair-per-institution.md) | Two databases per institution: money apart from persons | Accepted |
| [W-0004](w-0004-ledger-on-postgresql.md) | An own double-entry ledger on PostgreSQL | Accepted |
| [W-0005](w-0005-native-or-connected.md) | Native or connected mode behind one interface | Accepted |
| [W-0006](w-0006-approval-methods.md) | Approval by payment signature or sealed PIN; the PIN stays outside plugins | Accepted |
| [W-0007](w-0007-connectors-out-of-process.md) | Connectors are separate programs with simulators and a conformance suite | Accepted |
| [W-0008](w-0008-structured-rules.md) | Rules are structured data, not expressions or scripts | Accepted |
| [W-0009](w-0009-portals.md) | Two portals, one look, one kit | Accepted |
| [W-0010](w-0010-audit-in-the-wallet.md) | The audit log of the wallet system stays in the wallet system | Accepted |
| [W-0011](w-0011-requirement-format.md) | Format of requirements | Accepted |
| [W-0012](w-0012-proprietary-licence.md) | Proprietary licence for everything in `wallet/` | Accepted; text needs legal review |
| [W-0013](w-0013-dependencies.md) | Allowed dependencies | Proposed: the additions in §3 need the maintainer's approval |

## Form

`# W-NNNN Title`, then **Status**, **Context**, **Decision**, **Consequences**, **Alternatives considered**. Length: at most two pages.
