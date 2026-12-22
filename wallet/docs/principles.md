# Principles

These rules apply to every module, every session and every review. A change that breaks one is not merged. Requirements refer to them as `P-n`.

## 1. Money

| Rule | Statement | How it is checked |
|---|---|---|
| **P-1** | Money moves only through a balanced ledger journal. No balance changes in any other way. | Database rights; property tests; daily proof |
| **P-2** | History is never edited or deleted. A correction is a new record linked to the old one. | No update or delete right on journals, lines, movements and audit entries |
| **P-3** | A final state is final. What follows is a new, linked movement. | State-model tests |
| **P-4** | Every instruction carries an idempotency key. A repeated request returns the first result and never moves money twice. | Repeat tests on every operation that changes state |
| **P-5** | An unknown outcome is treated as unknown, never as failed. Money is released only when the other side is proven not to have acted. | Time-out and crash tests for every connector |
| **P-6** | Amounts are whole minor units with a currency code. No floating-point number holds an amount, a rate or a percentage. | Lint rule; type design |
| **P-7** | What a customer approves is exactly what is executed: amount, currency, payee and fee. | Dynamic-linking tests |

## 2. Safety

| Rule | Statement | How it is checked |
|---|---|---|
| **P-8** | Access, capability, feature and network destination are denied unless granted. | Access-matrix tests |
| **P-9** | Checks on money fail closed: if a limit, risk or screening check cannot run, the payment does not proceed. Information fails softly: the last known value is shown with its age. | Fault tests |
| **P-10** | Personal data never appears in the ledger, logs, metrics, traces, events or web addresses. | Data-classification lint; log scan in tests |
| **P-11** | No single person completes a sensitive change. The person who prepares it never approves it. | Approval tests for each action listed in [operations.md](modules/operations.md) |
| **P-12** | Every action by a person is recorded, and nobody can change the record. | Hash-chain verification |
| **P-13** | A refusal always has a reason code, a text the person understands, and a next step. | Error catalogue check |

## 3. Structure

| Rule | Statement | How it is checked |
|---|---|---|
| **P-14** | Rules that differ between institutions or countries are configuration. Source code never tests for a country, bank or brand. | Source scan for country and bank identifiers |
| **P-15** | A module owns its data. Other modules use its interface, never its tables. | Import-boundary test; one database role per schema |
| **P-16** | The wallet system uses the plugin platform through published contracts. The platform never depends on the wallet system. | Dependency check in both directions |
| **P-17** | Every external system is reached through a connector contract that has a simulator and a conformance suite. | Conformance suite |
| **P-18** | Nothing is added without a requirement that needs it: no service, dependency, layer or option. | Review |

## 4. Proof

| Rule | Statement | How it is checked |
|---|---|---|
| **P-19** | A requirement is `DONE` only when an automated test or a recorded human check names its ID and passes. | Traceability check |
| **P-20** | The session that writes the code does not judge it. A separate review session checks it against the requirement. | Review record in the pull request |
| **P-21** | Accessibility, small phones, slow networks and right-to-left text are acceptance criteria, not later work. | Suites in [reach.md](modules/reach.md) |

## 5. Order when goals conflict

1. Safety of money and people.
2. Compliance with the law of the institution's country.
3. Availability of payments.
4. Speed.
5. Ease of use for customers, then for staff.
6. Ease of change.
7. Breadth of features.
