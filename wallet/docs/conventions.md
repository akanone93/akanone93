# Conventions

How requirements are written, named, checked and changed. The reasons are in [ADR W-0011](adr/w-0011-requirement-format.md).

## 1. Language

- **MUST**, **MUST NOT**, **SHOULD**, **SHOULD NOT** and **MAY** have the meaning of RFC 2119 and RFC 8174 when written in bold capitals.
- Every requirement is binding for the first release. A row that uses only **SHOULD** or **MAY** may be postponed with a reason in the note of its step.
- Sentences are short and formal. The reader is never addressed as "you". No marketing words.
- A number in a requirement is either a law of the design or the name of a setting. A value that a bank or country may change is always a setting.

## 2. Requirement identifiers

`<PREFIX>-<NNN>`: three capital letters and three digits, for example `LED-012`. Prefixes are listed in [module-map.md](module-map.md). An ID is never reused and never changes its meaning. Numbers are grouped in tens by topic, with gaps left for later additions. A requirement that no longer applies becomes `WITHDRAWN` and stays in place.

Principles are `P-n`, decisions `W-nnnn`, acceptance examples `LED-012/a`.

## 3. Requirement rows

Requirements are table rows with exactly these columns:

```markdown
| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `LED-012` | When a journal is posted, the ledger **MUST** … | U, P, I | High | SPEC |
```

The rows of a prefix stand in the file that the [module map](module-map.md) names. These prefixes have rows in further files:

| Prefix | File |
|---|---|
| `ARC` | [architecture.md](architecture.md), [contracts/types.md](contracts/types.md), [contracts/errors.md](contracts/errors.md), [contracts/events.md](contracts/events.md) |

### 3.1 Sentence patterns (EARS)

| Pattern | Form | Use |
|---|---|---|
| Always true | The *module* **MUST** … | Properties that never stop holding |
| Event | When *event*, the *module* **MUST** … | A reaction |
| State | While *state*, the *module* **MUST** … | Behaviour during a state |
| Unwanted case | If *condition*, then the *module* **MUST** … | Refusal, time-out, duplicate, loss of connection |
| Optional part | Where *feature is enabled*, the *module* **MUST** … | Behaviour that depends on configuration |

One row holds one behaviour. Two behaviours joined by "and" are allowed only when testing one without the other would be meaningless.

### 3.2 Verify

| Code | Method |
|---|---|
| `U` | Unit test |
| `P` | Property-based test over generated input |
| `M` | Model: random sequences of operations compared with a simple model, or a formal model in `wallet/models/` that a checker has gone through |
| `I` | Integration test with a real PostgreSQL |
| `C` | Contract or conformance test of an interface or connector |
| `E` | End-to-end test against the simulators |
| `S` | Security test: refused access, tampering, replay, leakage; breach test with an intruder inside a part ([breach analysis](breach-analysis.md) §10) |
| `L` | Load or latency test on the reference installation |
| `F` | Fault test: crash, time-out, lost connection, clock change, in real programs or in a deterministic simulation |
| `A` | Accessibility test, automated and with a screen reader |
| `R` | Recorded review by a person, used only when no automated test can decide |

A requirement that lists several codes needs a passing test for each code.

### 3.3 Risk

| Risk | Meaning | Review before merge |
|---|---|---|
| High | Money, identity, personal data, keys, or legal duty | Independent review session and the maintainer |
| Medium | Behaviour customers or staff depend on | Independent review session |
| Low | Convenience, presentation | Automated checks |

### 3.4 Status

| Status | Meaning | Set by |
|---|---|---|
| `SPEC` | Specified | Author |
| `WIP` | Being built in a step of the [build plan](build-plan.md) | The session that claims the step |
| `DONE` | Every listed verification passes and names the ID | The pull request that makes them pass; checked by `reqcheck` |
| `WITHDRAWN` | No longer applies | Maintainer |

Status is written nowhere else.

## 4. Module files

One file per module in `docs/modules/`, always with these sections in this order. A section without content says "None." One section that explains how the module works may stand between States and Requirements, and reference tables may follow after the last section.

1. **Header table:** purpose in one paragraph, then module, prefix, risk, depends on, used by, package, schema, error range.
2. **Scope:** in and out.
3. **Data:** one table per entity: field, type, notes. Personal fields are marked `personal`, secret fields `secret`.
4. **States:** a diagram and a table of transitions for every entity with a life cycle.
5. **Requirements:** grouped under short headings, in rows.
6. **Operations:** the interface other parties call.
7. **Events:** what the module announces.
8. **Errors:** codes from the module's range.
9. **Settings:** everything a bank or country may change.
10. **Permissions:** rights of staff.
11. **App pages:** plugin, page, purpose, data, guards and special states.
12. **Portal pages:** links to the portal specification.
13. **Acceptance examples:** Given, When, Then.
14. **Decisions taken here:** choices made while writing, and how to change them.

### 4.1 Column formats

| Section | Columns |
|---|---|
| Data | `Field \| Type \| Notes` |
| Transitions | `From \| To \| When` |
| Operations | `Operation \| Caller \| Purpose \| Approval` |
| Events | `Event \| When \| Content` |
| Errors | `Code \| Reason \| When \| Customer sees` |
| Settings | `Key \| Default \| Bounds \| Set by \| Change` |
| Permissions | `Permission \| Allows \| Operations` |
| Rights of companies and shops (inside Permissions) | `Right \| Allows \| Operations` |
| App pages | `Plugin / page \| Purpose \| Guard \| Special states` |
| Acceptance examples | `ID \| Given \| When \| Then` |
| Decisions | `Decision \| Reason \| How to change it` |

### 4.2 Fixed vocabulary

| Column | Values |
|---|---|
| Caller | `customer`, `agent`, `merchant`, `business`, `partner`, `staff`, `system`, `connector`, and `public`: a request without a signed-in person, only with the approval `none`. In brackets behind `system` stand only the modules that may call; without brackets every module may. Who among the callers may see or do something is said in the column Purpose |
| Approval (customer side) | `none` (public), `session` (signed in), `approve` (payment-grade approval of the exact content), `approve+` (approval plus a second factor or a second person) |
| Approval (staff side) | `permission` (the named permission), `four-eyes` (two people sign), `reason` (a written reason is recorded); combined with `+`. How they are signed is fixed in [staff](modules/staff.md) §4.4: an operation with `permission` that only reads or stops is of class `S0`, one that changes something of class `S1`; `four-eyes` is `S2`, or `S3` or `S4` where [staff](modules/staff.md) §15 names the action |
| Several approvals in one row | For one kind of caller at most one approval stands without words; it is demanded before the module sees the call. Every other one carries the words that say when it counts; the module compares the content and refuses a weaker approval with `WLT-0012`. Of two that differ, the lighter one is demanded first, whichever stands without words. Each heavier one has an example in which the lighter one is refused. Operations with different approvals stand in rows of their own |
| Pass of a module | `session` of `module.Operation`, several joined by a comma, behind `system`: the module brings the pass of exactly these operations of its own, and no other pass is taken. A change that a module makes below the pass of another operation stands in the register of calls ([proofs](contracts/proofs.md) §2.4) |
| Operations of a permission | The operations that the right opens; after the first one the package is left out. An operation with `four-eyes` that stands in the row of one right is prepared and signed with this right by two persons. Where another row says "signs", only the right of that row signs. "Drafts of" names the kinds of [configuration](modules/configuration.md) §15 for which this right, instead of `wallet.config.edit`, opens `config.PutDraft`, `Validate`, `Withdraw` and `Submit`. An operation that no row names is refused to everybody (`STF-027`) |
| Operations of a right of a company or shop | As above, for persons of a company, shop or partner. Each right opens exactly the operations of its row (`BUS-019`, `MER-016`) |
| Set by | `Installation`, `Country`, `Institution`, `Product`, `Customer` |
| Change | `Restart`, `Live` (at once), `Four-eyes` (after approval), `Dated` (after approval, from a chosen date) |

## 5. Names

| Thing | Rule | Example |
|---|---|---|
| Operation | `<package>.<Verb><Object>`; service `wallet.v1.<Package>Service` | `ledger.GetBalance` |
| Event | `<package>.<pastTense>` in camelCase | `movement.completed` |
| Error | `WLT-<4 digits>` and an `UPPER_SNAKE_CASE` reason | `WLT-1003` `INSUFFICIENT_FUNDS` |
| Setting | `<package>.<camelCase>` | `ledger.holdMaxLifetime` |
| Permission | `wallet.<package>.<action>` in lower case | `wallet.ledger.view` |
| Plugin | lower case, one word or snake_case | `send`, `agent_tools` |
| State, type code | lower snake_case | `awaiting_approval` |
| Database | schema = package name; tables singular snake_case | `ledger.journal` |
| Entity ID | prefix and 26 characters, [contracts/types.md](contracts/types.md) §2 | `mov_01jv…` |

`<package>` is the package name in [module-map.md](module-map.md), which is sometimes shorter than the module name: `pricing` for pricing-limits, `config` for configuration, `party` for parties. Every event, error, setting and permission is defined in exactly one file. Other files refer to it by name in backticks.

## 6. Ready and done

**A requirement is ready to build when** its behaviour, refusals, settings, errors and verification are written, everything it depends on exists or has a simulator, and no question about it is open.

**A step is done when** all of these hold:

- [ ] Every requirement it names is implemented and set to `DONE`, with tests that name the IDs. A row that has to stay `WIP` is named in the note with the missing code and the step that brings it (`DLV-014`).
- [ ] All acceptance examples of those requirements are automated under their IDs.
- [ ] `make wallet-check` passes.
- [ ] A separate review session has compared the change with the requirements and recorded its result.
- [ ] Interfaces, events, errors, settings and permissions match the module file; differences were settled as described in §7.
- [ ] The note of the step is complete, and requests to others are sent.

**A package is done when** all its steps are done: no fake is left, its journeys pass from end to end, and the intruder in its part stays within its row (`DLV-015`).

## 7. Questions and changes to the specification

**Search first, ask last.** The documents answer almost every question. Before anything is asked, or recorded as open:

- Search all documents, not only the file of the module: the wallet documents with contracts and decision records, `docs/` of the plugin platform for everything that belongs to the phone, the plugins or the way of a call, and the requests in `coordination/`. Look also at how the other side has built it already.
- If one place is general and another names the exact case, the exact one holds. If a document gives a job to one side, the other side does not do it again.
- If the documents answer, then follow them, write the place beside the decision, and do not ask.
- Only what remains is asked: the question in one plain sentence, the places that were read, what is missing or contradicts, the options, and a recommendation. A recommendation against a document says so.

1. If the code cannot or should not follow the text, work stops and the difference is described: the text, the need, option A (change the text), option B (change the code), a recommendation.
2. The maintainer decides. The text and the code change in the same pull request.
3. A change to a principle, a contract, a security control or a High-risk requirement also gets a decision record in `adr/`.
4. Values of settings may change without a decision record; their bounds may not.

## 8. Tests name what they prove

```rust
/// Verifies: LED-012, LED-013
#[test]
fn post_refuses_a_journal_that_does_not_balance() { … }

/// Example: LED-012/a
#[tokio::test]
async fn led_012_a() { … }
```

In Dart and TypeScript the same lines stand as a comment above the test, and an acceptance example uses its ID as the name of the test. `reqcheck` reads these lines, compares the results of the test run with the requirement rows, and fails when a `DONE` row has no passing test for one of its verification codes, when a test names an unknown ID, or when an ID, event, error, setting or permission is defined twice or used without a definition.
