# Rust Standards

How Rust code of the wallet system is written. The compiler and the lints check most of it; the review checks the rest. The aim is code in which a dangerous mistake does not compile and an ordinary one is easy to see. Reasons for Rust are in [ADR W-0014](adr/w-0014-backend-in-rust.md), permitted libraries in [ADR W-0013](adr/w-0013-dependencies.md).

## 1. Workspace

| Rule | Detail |
|---|---|
| One toolchain | Version pinned in `rust-toolchain.toml`; edition 2024 |
| Three workspaces | `wallet/backend`, `wallet/guard`, `wallet/watch`; they share only `wallet/proofs` and the definitions in `wallet/proto/`, from which each generates its own code |
| One crate for each module | `backend/modules/<module>`; a program in `backend/parts/<part>` only joins modules, reads its configuration and gives up its abilities |
| Shared crates are small | `backend/kit/<name>`, one subject each, no crate named `common` or `utils` |
| Sizes | A function up to 60 lines, a file up to 500, a module crate up to about 8,000 without generated code. A larger module is split into crates by subject |
| Release profile | `overflow-checks = true`, `lto = "fat"`, `codegen-units = 1`, symbols kept beside the program. `panic = "unwind"` for parts that serve requests, `panic = "abort"` for guard, PIN service, gates, tap, `worker` and connector programs |

```toml
[workspace.lints.rust]
unsafe_code = "forbid"
unreachable_pub = "deny"
unused_must_use = "deny"
missing_docs = "warn"

[workspace.lints.clippy]
all = { level = "deny", priority = -1 }
pedantic = { level = "warn", priority = -1 }
unwrap_used = "deny"
expect_used = "deny"
panic = "deny"
todo = "deny"
unimplemented = "deny"
indexing_slicing = "deny"
arithmetic_side_effects = "deny"
float_arithmetic = "deny"
as_conversions = "deny"
await_holding_lock = "deny"
disallowed_methods = "deny"
disallowed_types = "deny"
dbg_macro = "deny"
print_stdout = "deny"
```

`clippy.toml` lists as disallowed: the system clock, random sources, environment variables, `tokio::spawn`, unbounded channels, `std::process`, `HashMap` with foreign keys and the default hasher in code whose order reaches a result, and `f32` and `f64`. The places that wrap them are in `kit`. An exception is an `#[expect(…, reason = "…")]` on the smallest item, never on a module. Tests may use `unwrap` and `expect`.

## 2. Types carry the rules

| Type | Property |
|---|---|
| `Money`, `Ppm`, `Rate` | No operator that can overflow or mix currencies; `checked_add` and its like return an error of the module. Never built from a floating-point number |
| `PartyId`, `MovementId`, … | One type for each prefix of [types](contracts/types.md) §2. Text becomes an ID only through `parse` |
| `Personal<T>` | A name, number, address or text of a person. Has no `Debug`, `Display` or `Serialize`. Leaves its wrapper only through a function that names the purpose |
| `Secret<T>` | As `Personal`, is overwritten when dropped, and is compared in constant time |
| `Approved<C>` | A content whose approval was checked. Only `identity` and the library `proofs` can build it. Functions that move money take it as an argument |
| `Permitted<C>` | An instruction with a valid permit. Only the check in `proofs` can build it. The function that sends to an external system takes it |
| `Pass<Op>` | The checked pass of a request for one operation |
| `Cause` | Needed to open a transaction that writes |
| `Deadline` | Every function that waits takes one and passes it on |

- **Read once, then trust the type.** Foreign input is turned into these types at the edge, with a limit for size and depth, and is never checked again further inside.
- Enumerations for states and codes, never text or `bool` for a choice with meaning.
- A state machine is a `match` over all pairs of state and event without a catch-all branch.
- Tests with `compile_fail` in the documentation of the types show the forbidden uses (`ARC-091`).

## 3. Errors

- Each module has one error enumeration with `thiserror`. Every variant maps to one code of the module's file in one table. A new variant without a code does not compile.
- No text as an error, no general error type (`Box<dyn Error>`, `anyhow`) in an interface.
- An error keeps its cause for the log and gives the caller only code, reason and values without personal data.
- A panic is a fault of the program. In a serving part it ends the request with `WLT-0001`, raises an alarm and lets the instance be replaced after its running requests. In the others it ends the program.
- Every outside call has three results: done, not done, unknown. The type `Outcome<T>` forces the caller to handle the third.

## 4. Waiting and cancelling

- Every future may be dropped at any `.await`. Code is written so that this loses nothing: a transaction rolls back when dropped, and before an effect outside there is a stored step.
- Tasks are started only in a task group that is awaited at shutdown. No task without an owner.
- No lock is held across an `.await`. State shared in memory is read through `arc-swap` or belongs to one task that is asked by messages.
- Channels are bounded. The code says what happens when they are full.
- Work of more than 1 ms on the processor (hashing of files, drawing of documents) runs in the blocking pool with a limit.
- Time and random values come from the context, so that a test can play a whole day in a second.

## 5. Transactions

```rust
let quote = self.quotes.read(&mut ctx, quote_id).await?;
let outcome = ctx
    .transaction_boxed(Cause::operation("movement.Submit"), |tx| {
        Box::pin(async move {
            let hold = ledger::place_hold(tx, &quote, &approved).await?;
            movements::insert(tx, &quote, hold).await?;
            events::write(tx, MovementAuthorised::from(&quote)).await
        })
    })
    .await?;
```

- `ctx.transaction` takes the context for its duration. Calls to other parts need the context, so a call to outside within an open transaction does not compile (`ARC-024`).
- `transaction_boxed` and `read_boxed` are the usual forms, because their future can move between the threads of a server. `transaction` and `read` with `async |tx|` serve work that borrows nothing from outside.
- A transaction that writes needs a `Cause`; the database refuses rows without one.
- Isolation is `READ COMMITTED` with explicit row locks in the fixed order of `ARC-023`. A repeat after a serialisation error or deadlock is done by `kit`, at most three times.
- Queries live in `queries/*.sql` beside the module and become typed functions through the generator. SQL is never put together from text.
- Each query names its columns, has a limit, and has a test that its plan uses an index on RD-1.

### 5.1 Effect of an operation

Every operation declares one of three effects in its `.proto` file. The effect fixes what its function takes and what it can answer.

| Effect | Meaning | Takes | Answers |
|---|---|---|---|
| `reads` | Changes nothing | The context | Answer or refusal |
| `writes` | All changes stand in one transaction of the own database | The open transaction | Answer or refusal |
| `acts` | Has steps outside the own database, or several transactions | The context | Answer, refusal, or *unknown* with the ID to read again |

- A module of the same part calls a function that `writes` inside its own transaction, and both changes become final together. For a caller from another part the request layer opens the transaction, looks up the key, stores the answer and commits.
- A function that `acts` cannot be called while a transaction is open, because the transaction holds the context (`ARC-024`).
- An operation that keeps something although it refuses, for example the number of wrong codes, `acts`: the count is final in a transaction of its own before the refusal is returned.
- An operation that `writes` or `acts` needs a key and names its steps (`ARC-097`). An operation that `reads` has neither.
- The declaration names in `permission` every right that opens the operation, as a list; the request layer asks for at least one. Where the right depends on the content, for example on the kind of a case, or on the kind of caller, the function checks it itself, and a test shows for each right of the list what it does not open.
- `reads` is an operation whose only change is a record of the reading itself, for example the last use or that a receipt was given out. Such a record goes through the outbox and never decides anything.
- The declaration names in `act` what a customer may confirm with the call, as a list of codes of [proofs](contracts/proofs.md) §2.1. Where only staff sign, it stays empty: staff sign the operation with its content ([staff](modules/staff.md) §4.4).
- A function of an interface takes the *admitted* call. Only the check of the declaration can build it: kind of caller, module, evidence, key, right, feature and level of the device. So no way into a module leads around the check.

## 6. Layout of a module

```
modules/<module>/
├── Cargo.toml
├── src/
│   ├── lib.rs            # the interface other modules see: one trait, its types and errors
│   ├── rules/            # pure functions and state machines, no waiting, no storage
│   ├── flows/            # one file for each operation: reads, decides with rules, writes
│   ├── store.rs          # generated queries, wrapped into types
│   ├── jobs.rs  events.rs  serve.rs
├── queries/*.sql
└── tests/                # integration tests with the database, examples of the module file
```

The fake of a module is a crate of its own, `fakes/<module>-fake`. It implements the trait of `lib.rs`, answers from a script and passes the suite of the interface (`DLV-006`). Only tests and the local cell depend on it; a program of a release that contains one does not build (`DLV-007`).

`rules/` has the highest coverage and never needs a fake. `flows/` reads like the module file: a requirement can be found in the code by its behaviour, and its ID stands in the test, not in the code.

## 7. Speed

- Measure first. Each share of [quality](quality.md) §1.1 has a benchmark that runs in CI.
- One round trip to the database for one step: statements that belong together are sent together (pipelining), rows are written in groups.
- Connections, buffers and compiled statements are kept; nothing is allocated for each row where a slice will do.
- No copy kept in memory without a named limit, an age and a reason (`ARC-027`).
- Clear code first. A faster form needs a benchmark that shows the gain, in the same pull request.

## 8. Comments and names

- Every public item says in one or two sentences what it guarantees and what it refuses. Comments explain why, not what.
- Names are the words of the [glossary](glossary.md).
- No comment refers to a session, a model, a ticket conversation or an earlier version of the code.

## 9. Tests

| Kind | Tool | Where |
|---|---|---|
| Rules | `#[test]`, `proptest` | Beside the code |
| Database | `testcontainers`, one database for each test process | `tests/` |
| Order of threads | `loom`, `shuttle` | `kit` crates with shared state |
| Whole cell with lost messages, crashes and jumps of the clock | `turmoil` with a fixed seed; the seed is part of the failure message | `test/fault` |
| Forms and parsers | `cargo-fuzz`; `kani` for the parsers of `proofs` | `proofs`, connector programs |
| Weak tests | `cargo-mutants` on the crates of `QLT-050` | Weekly and before a release |

## 10. Guard, PIN service, gate and watch

In addition: no recursion; every loop has a bound; memory use follows from the largest accepted message; a parser refuses what it does not know; no message content in a log; each file fits on two screens; every dependency is on the short list of [ADR W-0013](adr/w-0013-dependencies.md) §5. These programs are meant to be read completely by a new reviewer in one day: together at most 12,000 lines without tests and generated code.

## 11. Checklist for the review

1. Can a value of the wrong kind reach a function that moves money?
2. What happens when the future is dropped at each `.await`, and when the program is killed after each line that writes?
3. Is every outside answer handled as done, not done and unknown?
4. Is every loop, list, channel, file and wait bounded?
5. Does an error, log line or event contain something of a person?
6. Which row of the [breach analysis](breach-analysis.md) changes?
7. Is there a test that fails if this line is removed?
