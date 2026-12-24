# How to write a module

Read this and the document of your module. The interface itself (`.proto`, generator, fake) is in [interfaces-howto.md](interfaces-howto.md). Paths are relative to `wallet/backend`.

## 0. Start

1. `make wallet-registers` (repository root) writes `modules/<m>/src/interface/` and `fakes/<m>-fake/src/lib.rs`.
2. In the workspace folder, `new-module.py <m> <first migration number>` writes the rest: manifests, `lib.rs` with one error for each row of §8, `module.rs` with every operation answering `FeatureDisabled`, `queries.rs`, the first migration, `tests/server/`, the fake's test and, if there is none, `cases.json` with empty places. It never overwrites a file. Set class and retry of each error.
3. Build operation by operation: take its line out of `operations!`, write the function, its tests first.

## 1. An operation, from `Admitted` to the answer

The request layer has checked caller, permission, approval and key. You get `Admitted<op::X>`, never a raw principal. A `reads` operation gets `&mut Context`, a `writes` operation the open transaction, an `acts` operation the context and returns `Halt`.

From `modules/ledger/src/api.rs`:

```rust
async fn close_account(
    &self,
    tx: &mut <DbStore as Store>::Transaction<'_>,
    admitted: &Admitted<op::CloseAccount>,
    request: CloseAccountRequest,
) -> Result<CloseAccountResponse, Refusal<LedgerError>> {
    once!(self, tx, admitted, request, {
        let by = module_of(admitted)?;
        self.close_account(tx, &by, &request).await?
    })
}

fn module_of<O: Declared>(admitted: &Admitted<O>) -> Result<ModuleName, Fault> {
    let module = admitted.principal().calling_module();
    let module = module.ok_or(Fault::General(GeneralError::NotAllowed))?;
    ModuleName::parse(module.name()).map_err(|_| Fault::General(GeneralError::NotAllowed))
}
```

Inside the module a `Fault` (own error, general error, database error) is used; one function turns it into `Refusal`. An unknown result of an `acts` operation stays unknown (`Halt::Unknown`), never a refusal.

## 2. Repeats with a key

A changing request has a key. The first answer is kept, the same key and content gets it again, the same key with other content gets `WLT-0007`. All of it stands in the transaction of the change. `modules/ledger/src/api.rs`:

```rust
let key = Once::of($admitted, &$request)?;
if let Some(first) = ledger.first_answer($tx, &key).await? {
    return Ok(first);
}
let answer = $work;
ledger.keep_answer($tx, &key, &answer).await?;
```

`Once` (`modules/ledger/src/once.rs`) holds caller (`"{word}:{name}"`), operation name, key and the written request. `first_answer` runs one query that takes the key and locks it until the transaction ends; its outcomes are `NEW`, `SAME` (with the answer) and `KEY_REUSED`. Copy `once.rs`, its two queries and its table.

## 3. Database: queries, transaction, lock order

One file for each query, declared once (`kit/db/src/query.rs`); no SQL in Rust:

```rust
kit_db::queries! {
    module = "ledger", list = ALL;
    lock(10) LockAccounts = "queries/lock_accounts.sql": (&'a [RowId]) -> (RowId);
}
```

Kinds: `read`, `write`, `take`, `lock(rank)`. A transaction takes locks with a lower rank first. Parameters are a tuple, rows a tuple.

```sql
-- queries/lock_accounts.sql
SELECT l.id FROM ledger.lock_accounts($1) AS l (id) ORDER BY l.id FOR UPDATE
```

On `Tx`: `run::<Q>(params)` returns the row count, `optional::<Q>` at most one row, `all::<Q>` all, `lock::<Q>` takes locks. Lock every row of one kind with one statement, in ID order; never a query in a loop.

A module that opens its own transaction (`modules/identity/src/manage.rs`):

```rust
let done = ctx
    .transaction_boxed(Cause::operation("identity.EndSession"), |tx| {
        Box::pin(async move {
            // The list is read first, so that all rows are locked in one order.
            let live = tx.all::<LiveSessions>((person,)).await?;
            ...
            let ended = tx.run::<EndSessions>((&targets, "signed_out")).await?;
            tell(tx).await?;
            Ok(Ok(ended))
        })
    })
    .await??;
```

The closure may run again (up to 3 repeats after a conflict): it must have no effect outside the transaction. Reads use `ctx.read_boxed`. Nothing slow or outside the database runs inside a transaction.

A write gets an outcome word from the database instead of reading first and writing after (`modules/ledger/src/accounts.rs`):

```rust
let (word, old) = tx
    .optional::<SetStatus>((id, request.status.code(), reason.as_str(), by.as_str()))
    .await?
    .ok_or(Fault::Damaged("answer"))?;
```

## 4. Events

An event is written in the transaction of its change, so both stand or fall together (`modules/identity/src/tell.rs`):

```rust
kit_events::published!(IdentityEvent: source = "identity", module = crate::Storage, subscribers = []);

pub(crate) async fn tell(tx: &mut Tx<'_>) -> Result<(), Fault> {
    for row in tx.all::<TakeSignals>(()).await? {
        if let Some((subject, event)) = event(row)? {
            kit_events::write(tx, subject, &event).await?;
        }
    }
    Ok(())
}
```

There the database notes a signal with every change and `tell` turns the signals into events before the commit. The ledger instead hands each event to an `Outbox` trait that the caller supplies (`self.tell(tx, LedgerEvent::AccountStatusChanged(event))`). An event has no personal data.

## 5. Jobs and work that goes on

Work that must survive a stop of the program is a job of `kit/jobs`. A `Plan::new("cards.OrderCard")` names it (12 attempts, growing pauses). The trait, `kit/jobs/src/runner.rs`:

```rust
pub trait Job: Send + Sync {
    fn plan(&self) -> &Plan;
    fn run<'a>(&'a self, ctx: &'a mut Context, task: &'a Task) -> Running<'a>;
}
```

`run` may run again, also after success and at the same time elsewhere: the transaction that has the effect calls `task.finish(tx, module)`. Add work with `kit_jobs::add`; what staff must look at goes to `kit_jobs::report`. A `Runner` runs the jobs of one module. A full example is `kit/flow/tests/server/sample.rs`.

A loop over unfinished rows uses `repeat_until` (`modules/movement/src/recovery.rs`):

```rust
repeat_until(stopping, RESUME_PAUSE, || {
    let (engine, trouble, mut ctx) = (self.clone(), trouble.clone(), context());
    async move {
        let before = engine.now().saturating_sub(older);
        if let Err(fault) = engine.resume(&mut ctx, before, PAGE).await {
            trouble(&fault);
        }
        Step::Idle
    }
})
.await;
```

## 6. Clock, IDs, random values

Never `SystemTime`, never a random generator of your own. The module gets them when it is built (`modules/ledger/src/module.rs`):

```rust
pub fn new(
    clock: Arc<dyn Clock>,
    random: Arc<dyn Random>,
    configuration: Arc<dyn Configuration>,
    outbox: Arc<dyn Outbox>,
) -> Self
```

New ID: `LedgerAccountId::new(&*self.clock, &*self.random).row()`. A code of 6 digits without bias (`modules/identity/src/secrets.rs`):

```rust
let mut bytes = [0_u8; 4];
random.fill(&mut bytes);
let value = u32::from_be_bytes(bytes);
if value < 4_294_000_000 {
    return format!("{:06}", value % 1_000_000);
}
```

Tests use `FixedClock` and `SeededRandom` (`kit-ids` feature `testing`). Time that the database compares is the database's own (`transaction_timestamp()`).

## 7. Keyed hash and encryption

As `modules/identity/src/secrets.rs` does (`aws-lc-rs`): `hmac::Key::new(hmac::HMAC_SHA256, key)` for looking a value up, `RandomizedNonceKey::new(&AES_256_GCM, key)` for text that must be read again. Each use of the hash has a label and each part its length in front, so no two inputs give one input:

```rust
let mut context = hmac::Context::with_key(&self.hash);
for part in core::iter::once(&label.as_bytes()).chain(parts) {
    context.update(&u64::try_from(part.len()).unwrap_or(u64::MAX).to_be_bytes());
    context.update(part);
}
```

Seal with the row's own ID as additional data, so a sealed value cannot be moved to another row: `seal_in_place_append_tag(Aad::from(session), &mut sealed)`, stored as nonce then text. Compare secrets in constant time (`same` there). Keys are handed in; none stands in code, a log or the database.

## 8. Rights of the role

`new-module.py` writes `SELECT kit.add_module('m'); SELECT kit.add_part('m', '{m}', '{}');` (part, modules it writes, modules it reads). Roles `m_write`, `m_read` and the sign-in `m` exist then. After each table: `SELECT kit.keep('m.table', 'state');` (rows that change) or `'history'` (rows that are only added). This gives the rights; the migration runner refuses a table that is not kept. Every index for every filter.

What a role must not do by a plain statement is a function that only it may call (`migrations/0061_wallet_functions.sql`):

```sql
CREATE FUNCTION wallet.set_account(p_wallet uuid, p_account uuid) RETURNS void
LANGUAGE sql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    UPDATE wallet.wallet SET account_id = p_account WHERE id = p_wallet AND account_id IS NULL;
$$;
```

Always `SET search_path = pg_catalog, pg_temp`, every name with its schema. Execute rights are revoked by default: grant them to the role that calls. Counting before adding needs a lock first (`PERFORM pg_advisory_xact_lock(7360, hashtext(p_owner));` in `wallet.open`).

## 9. A state machine held by a trigger

`migrations/0080_identity_access.sql`: the database refuses every change the document does not draw, whoever asks.

```sql
CREATE FUNCTION identity.guard_access() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF TG_OP = 'INSERT' THEN
        IF NEW.state <> 'open' THEN
            RAISE EXCEPTION 'access begins open' USING ERRCODE = 'WC003';
        END IF;
    ELSIF NEW.party_id <> OLD.party_id OR (NEW.state <> OLD.state
        AND (OLD.state, NEW.state) NOT IN (('open', 'blocked'), ('blocked', 'open'), ...
```

Add `CHECK` constraints for what one row must always fulfil (`CHECK (state <> 'blocked' OR blocked_by IS NOT NULL)`).

## 10. Tests

`// Verifies: ID.` and `// Example: ID/a.` above each. Refusals, limits, repeats and races first. Each test has its own database from the template (`kit_testdb::TestDb`):

```rust
let db = TestDb::new(&migrations).await;          // those of the kit come first
let database = db.open("engine", kit_testdb::LIMITS);
```

Every module checks `kit_db::check_queries` and `unused_files` (`modules/ledger/tests/ledger/tables.rs`). The fake and the real module both pass `suite::run`; for a database module the bench implements `Door` itself (`modules/ledger/tests/ledger/interface.rs`).

Two calls at once: `tokio::join!(a, b)` in `#[tokio::test(flavor = "multi_thread")]`, then check that one effect happened (`modules/identity/tests/flows/sessions.rs`).

A stopped program (`modules/ledger/tests/ledger/concurrent.rs`): a trigger of the test ends the connection in the middle, or the test ends it before the commit:

```rust
"CREATE FUNCTION ledger.kill_process() RETURNS trigger LANGUAGE plpgsql SECURITY DEFINER
 AS $$ BEGIN PERFORM pg_terminate_backend(pg_backend_pid()); RETURN NEW; END $$"
```

Then check that nothing is stored, repeat the request and check that it has one effect.

Writing as the role of the module, to prove that the database refuses (`tables.rs`): a transaction needs a cause.

```rust
let cause = "SELECT kit.open_cause('by-hand', sha256('a'), 'ledger.Post', \
             '\\x00000000000000000000000000000001', sha256('b'), 'stf_1', NULL, NULL)";
let role = format!("SET LOCAL ROLE {role}");
world.db.psql(user, &["BEGIN", cause, &role, statement, "COMMIT"]).unwrap_err()
```

`db.ask(question)` asks as administrator. `kit_contract::testing::admitted::<op::X>(caller)` makes an `Admitted`; `kit_contract::suite::request::<op::X>(CASES, name)` takes a request from the samples.

## 11. Traps

- A table without `kit.keep`, or a change without a cause, is refused by the database.
- `make wallet-registers` writes for every module that has a `.proto`. A new fake crate without `Cargo.toml` breaks the whole workspace (`fakes/*`): run `new-module.py` for it at once, or do not keep the file.
- The generator reads the tables of the module document: caller and approval words, the permission table and the columns of events. Each event content needs a field whose name, comment or type shares a word. An events `.proto` holds messages only.
- The suite wants a second case with a **different** request for each changing operation, so a changing operation needs at least one field in its request.
- `cases.json` with a case that lost its field fails only at run time of the suite.
- A method of a trait with no `.await` is refused by `clippy::unused_async_trait_impl`.
- The repeated transaction closure borrows: move owned values in before it, do not move out of it.
- Disk is small: set `CARGO_INCREMENTAL=0` for one-off builds.
