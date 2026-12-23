// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! A ledger on a database of its own, with an open day and a place for its events.

use std::sync::Arc;

use kit_contract::{Code, EventSet};
use kit_db::{Cause, Context, Database, DbError, Migration, Tx, Work};
use kit_ids::{
    BusinessDate, BusinessZone, ClosingTime, FixedClock, Instant, LedgerAccountId, MovementId,
    SeededRandom,
};
use kit_money::{Currency, Money};
use kit_testdb::TestDb;
use ledger::{
    Chart, Event, Fault, GetBalanceRequest, Ledger, LedgerAccountPolicy, LedgerBalance,
    LedgerPosting, LedgerPostingLine, LedgerSide, ModuleName, OpenAccountRequest, Outbox,
    PostRequest, Settings, StoredJournal,
};

pub(crate) const DAY: &str = "2026-03-10";

const PROBE: Migration = Migration::new(
    90,
    "0090_probe",
    "SELECT kit.add_module('probe');
     SELECT kit.add_part('engine', '{ledger,probe}', '{}');
     CREATE TABLE probe.event (
         no bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
         kind text NOT NULL, content text NOT NULL, cause_id uuid NOT NULL);
     SELECT kit.keep('probe.event', 'history');",
);

kit_db::queries! {
    module = "probe", list = PROBES;
    /// Writes an event down.
    write WriteEvent = "tests/queries/write_event.sql": (&'a str, &'a str) -> ();
}

/// Writes events into a table of the test.
struct Table;

impl Outbox for Table {
    fn write<'t>(&'t self, tx: &'t mut Tx<'_>, event: Event) -> Work<'t, (), DbError> {
        Box::pin(async move {
            let (kind, content) = match event {
                Event::Declared(event) => (event.kind(), event.data().to_string()),
                Event::HoldOverdue(event) => {
                    let held = event.held.minor_units();
                    let at = event.expires_at;
                    (
                        "ledger.holdOverdue.v1",
                        format!("{} {held} {at}", event.hold_id),
                    )
                }
            };
            tx.run::<WriteEvent>((kind, &content)).await?;
            Ok(())
        })
    }
}

pub(crate) struct World {
    pub(crate) db: TestDb,
    pub(crate) database: Database,
    pub(crate) ledger: Ledger,
    pub(crate) clock: Arc<FixedClock>,
    pub(crate) random: Arc<SeededRandom>,
}

pub(crate) fn settings() -> Settings {
    let zone = BusinessZone::parse("Africa/Addis_Ababa").unwrap();
    Settings::new(
        Chart::standard(),
        zone,
        ClosingTime::parse("00:00").unwrap(),
    )
}

pub(crate) fn code(text: &str) -> Code {
    Code::parse(text).unwrap()
}

pub(crate) fn date(text: &str) -> BusinessDate {
    BusinessDate::parse(text).unwrap()
}

pub(crate) fn money(units: i64) -> Money {
    Money::new(Currency::parse("ETB").unwrap(), units)
}

pub(crate) fn module(name: &str) -> ModuleName {
    ModuleName::parse(name).unwrap()
}

impl World {
    /// A migrated database without a business day.
    pub(crate) async fn without_day(settings: Settings) -> Self {
        let migrations = [ledger::MIGRATIONS, &[PROBE]].concat();
        let db = TestDb::new(&migrations).await;
        let database = db.open("engine", kit_testdb::LIMITS);
        let start = Instant::parse("2026-03-10T09:00:00.000Z").unwrap();
        let clock = Arc::new(FixedClock::new(start));
        let random = Arc::new(SeededRandom::new(7));
        let ledger = Ledger::new(
            clock.clone(),
            random.clone(),
            Arc::new(Arc::new(settings)),
            Arc::new(Table),
        );
        Self {
            db,
            database,
            ledger,
            clock,
            random,
        }
    }

    pub(crate) async fn with(settings: Settings) -> Self {
        let world = Self::without_day(settings).await;
        world.turn(DAY).await;
        world
    }

    pub(crate) async fn new() -> Self {
        Self::with(settings()).await
    }

    pub(crate) fn context(&self) -> Context {
        kit_testdb::context(&self.database, "movement")
    }

    /// Opens days until this one is open.
    pub(crate) async fn turn(&self, due: &str) {
        while self
            .change("ledger.TurnDay", async |ledger, tx| {
                ledger.turn_day(tx, date(due)).await
            })
            .await
            .unwrap()
            .is_some()
        {}
    }

    /// One change in a transaction of its own.
    pub(crate) async fn change<T>(
        &self,
        name: &'static str,
        mut work: impl AsyncFnMut(&Ledger, &mut Tx<'_>) -> Result<T, Fault>,
    ) -> Result<T, Fault> {
        self.context()
            .transaction(Cause::operation(name), async |tx| {
                work(&self.ledger, tx).await
            })
            .await
    }

    pub(crate) async fn open(
        &self,
        request: OpenAccountRequest,
    ) -> Result<ledger::LedgerAccount, Fault> {
        let opened = self
            .change("ledger.OpenAccount", async |ledger, tx| {
                ledger.open_account(tx, &request).await
            })
            .await?;
        Ok(opened.account)
    }

    /// An account in ETB for an owner of its own.
    pub(crate) async fn account(&self, chart: &str) -> LedgerAccountId {
        self.open(self.request(chart)).await.unwrap().id
    }

    pub(crate) fn request(&self, chart: &str) -> OpenAccountRequest {
        let owner = kit_ids::WalletId::new(&*self.clock, &*self.random).to_string();
        OpenAccountRequest {
            code: code(chart),
            currency: Currency::parse("ETB").unwrap(),
            owner_ref: Some(kit_contract::EntityRef::parse(&owner).unwrap()),
            policy: None,
            overdraft_limit: None,
            busy: false,
        }
    }

    /// A wallet account with this much money, and the account it came from.
    pub(crate) async fn funded(&self, units: i64) -> (LedgerAccountId, LedgerAccountId) {
        let bank = self.account("1000").await;
        let wallet = self.account("2000").await;
        if units > 0 {
            let first = self.transfer(&format!("fund/{wallet}"), bank, wallet, units);
            self.post(&first).await.unwrap();
        }
        (wallet, bank)
    }

    pub(crate) fn movement(&self) -> MovementId {
        MovementId::new(&*self.clock, &*self.random)
    }

    pub(crate) fn posting(
        &self,
        key: &str,
        lines: &[(LedgerAccountId, LedgerSide, i64)],
    ) -> LedgerPosting {
        LedgerPosting {
            source_key: code(key),
            movement_id: self.movement(),
            rule: code("transfer/1"),
            kind: code("transfer"),
            reverses: None,
            business_date: None,
            value_date: None,
            lines: lines
                .iter()
                .map(|(account_id, side, units)| LedgerPostingLine {
                    account_id: *account_id,
                    side: *side,
                    amount: money(*units),
                })
                .collect(),
            captures: Vec::new(),
        }
    }

    /// Debits the first account and credits the second.
    pub(crate) fn transfer(
        &self,
        key: &str,
        from: LedgerAccountId,
        to: LedgerAccountId,
        units: i64,
    ) -> LedgerPosting {
        let lines = [
            (from, LedgerSide::Debit, units),
            (to, LedgerSide::Credit, units),
        ];
        self.posting(key, &lines)
    }

    pub(crate) async fn post(&self, posting: &LedgerPosting) -> Result<StoredJournal, Fault> {
        let request = PostRequest {
            posting: posting.clone(),
        };
        self.change("ledger.Post", async |ledger, tx| {
            ledger.post(tx, &request).await
        })
        .await
    }

    pub(crate) async fn balance(&self, account_id: LedgerAccountId) -> LedgerBalance {
        let request = GetBalanceRequest { account_id };
        let read = self
            .context()
            .read(async |rx| self.ledger.get_balance(rx, &request).await)
            .await;
        read.unwrap().balance
    }

    /// Booked, held and available in minor units.
    pub(crate) async fn amounts(&self, account: LedgerAccountId) -> (i64, i64, i64) {
        let balance = self.balance(account).await;
        (
            balance.booked.minor_units(),
            balance.held.minor_units(),
            balance.available.minor_units(),
        )
    }

    /// Everything that a refused change must not have added to.
    pub(crate) fn stored(&self) -> String {
        self.db.ask(
            "SELECT (SELECT count(*) FROM ledger.journal), (SELECT count(*) FROM ledger.line),
                (SELECT count(*) FROM ledger.journal_key), (SELECT count(*) FROM ledger.unsealed),
                (SELECT count(*) FROM ledger.hold_change), (SELECT count(*) FROM probe.event),
                (SELECT sum(version) FROM ledger.balance)",
        )
    }

    /// How many events of a kind were written.
    pub(crate) fn events(&self, kind: &str) -> String {
        let question = format!("SELECT count(*) FROM probe.event WHERE kind = 'ledger.{kind}.v1'");
        self.db.ask(&question)
    }

    /// Whether the books agree, told by the tables alone: every journal balances, every
    /// balance is the sum of its lines, every hold total that of its holds, no gap.
    pub(crate) fn agrees(&self) {
        let wrong = self.db.ask(
            "SELECT 'journal', count(*) FROM (SELECT FROM ledger.line GROUP BY journal_id, currency
                HAVING sum(CASE side WHEN 'debit' THEN amount ELSE -amount END) <> 0) AS j
                HAVING count(*) > 0
             UNION ALL
             SELECT 'balance ' || b.account_id, 1 FROM ledger.balance AS b LEFT JOIN (
                SELECT l.account_id, sum(amount) FILTER (WHERE side = 'debit') AS debit,
                    sum(amount) FILTER (WHERE side = 'credit') AS credit, count(*) AS lines,
                    count(DISTINCT coalesce(l.account_seq, r.account_seq)) AS places,
                    max(coalesce(l.account_seq, r.account_seq)) AS last
                FROM ledger.line AS l LEFT JOIN ledger.rolled_line AS r USING (journal_id, line_no)
                WHERE NOT EXISTS (SELECT FROM ledger.pending_line AS p
                    WHERE p.journal_id = l.journal_id AND p.line_no = l.line_no)
                GROUP BY l.account_id) AS s USING (account_id)
             WHERE (b.booked_debit, b.booked_credit, b.last_seq, b.last_seq) IS DISTINCT FROM
                (coalesce(s.debit, 0), coalesce(s.credit, 0), coalesce(s.places, 0),
                    coalesce(s.last, 0))
             UNION ALL
             SELECT 'held ' || b.account_id, 1 FROM ledger.balance AS b WHERE b.held <> (
                SELECT coalesce(sum(amount - captured - released), 0) FROM ledger.hold AS h
                WHERE h.account_id = b.account_id AND h.state = 'active')",
        );
        assert_eq!(wrong, "");
    }

    pub(crate) async fn overdraft_account(&self, limit: i64) -> LedgerAccountId {
        let request = OpenAccountRequest {
            policy: Some(LedgerAccountPolicy::Overdraft),
            overdraft_limit: Some(money(limit)),
            ..self.request("2000")
        };
        self.open(request).await.unwrap().id
    }
}

/// The refusal as its reason or general code, for short comparisons.
pub(crate) fn refusal<T: core::fmt::Debug>(result: Result<T, Fault>) -> String {
    match result.unwrap_err() {
        Fault::Refused(error) => error.to_string(),
        Fault::General(error) => format!("{error:?}"),
        other => panic!("not a refusal: {other:?}"),
    }
}
