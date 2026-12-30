// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Makes the situations of the samples: wallets and money with the functions of the module and
//! the ledger, then the IDs of the samples, set by the owner of the database.

use core::future::Future;
use core::pin::Pin;
use std::fmt::Write as _;

use kit_contract::EntityRef;
use kit_db::Cause;
use kit_ids::{BusinessDate, Instant, LedgerAccountId};
use kit_money::{Currency, Money};
use ledger::LedgerSide::{Credit, Debit};
use ledger::{LedgerPosting, LedgerPostingLine, OpenAccountRequest, PostRequest};
use wallets::{BankBalance, Banks, Settings};

use crate::world::{World, code};

/// The person who calls in the checks, and somebody else.
pub(crate) const PERSON: &str = "pty_01jv000000e00800000000000a";
pub(crate) const OTHER: &str = "pty_01m8qedc00e008000000000002";
pub(crate) const OPENED: &str = "2026-12-01T09:15:04.120Z";

/// The ID of the samples with this end.
pub(crate) fn sample(prefix: &str, end: &str) -> String {
    format!("{prefix}_01m8qedc00e0080000000000{end}")
}

/// The UUID of an ID as the database writes it.
pub(crate) fn uuid(id: &str) -> String {
    const DIGITS: &str = "0123456789abcdefghjkmnpqrstvwxyz";
    let (_, text) = id.split_once('_').unwrap();
    let number = text.chars().fold(0_u128, |all, digit| {
        (all << 5) | u128::try_from(DIGITS.find(digit).unwrap()).unwrap()
    });
    format!("{number:032x}")
}

pub(crate) fn xaf(units: i64) -> Money {
    Money::new(Currency::parse("XAF").unwrap(), units)
}

pub(crate) fn settings() -> Settings {
    let currencies = ["XAF", "XOF"].map(|code| Currency::parse(code).unwrap());
    let mut all = Settings::new(currencies.to_vec());
    // The samples have a review date far ahead, so that no day makes them old.
    all.review_days = u16::MAX;
    let safeguarded = kit_ids::LedgerAccountId::parse(&sample("lac", "0a")).unwrap();
    all.hand_over = Some(wallets::HandOver {
        smallest: Vec::new(),
        wait_days: 0,
    });
    // No bank answers for the account of the second currency.
    let silent = kit_ids::LedgerAccountId::parse(&sample("lac", "0b")).unwrap();
    all.safeguard_accounts = vec![(currencies[0], safeguarded), (currencies[1], silent)];
    all
}

/// The bank of the samples: it answers for the account of the first currency alone.
pub(crate) struct Bank;

impl Banks for Bank {
    fn balance<'a>(
        &'a self,
        account: LedgerAccountId,
    ) -> Pin<Box<dyn Future<Output = Option<BankBalance>> + Send + 'a>> {
        let answer = (account.to_string() == sample("lac", "0a")).then(|| BankBalance {
            account,
            balance: xaf(10_000_000),
        });
        Box::pin(async move { answer })
    }
}

/// A wallet of a situation.
pub(crate) struct Made<'a> {
    pub(crate) end: &'a str,
    pub(crate) owner: &'a str,
    pub(crate) purpose: &'a str,
    pub(crate) currency: &'a str,
    pub(crate) number: &'a str,
    pub(crate) state: &'a str,
    pub(crate) signing: &'a str,
    /// Holders beside the owner and their state.
    pub(crate) others: &'a [(&'a str, &'a str)],
}

impl<'a> Made<'a> {
    pub(crate) fn main(end: &'a str, owner: &'a str, number: &'a str) -> Self {
        Self {
            end,
            owner,
            purpose: "main",
            currency: "XAF",
            number,
            state: "active",
            signing: "single",
            others: &[],
        }
    }
}

/// The kept money of the samples: of the person, out of a wallet that no list of theirs shows,
/// and of somebody else.
pub(crate) async fn kept_money(world: &World, make_third: bool) {
    if make_third {
        let owner = "pty_01m8qedc00e008000000000003";
        let digits = crate::interface::number(50);
        let asleep = Made::main("03", owner, &digits);
        world.made(&asleep).await;
    }
    let [third, second] = ["03", "02"].map(|end| uuid(&sample("wal", end)));
    let movement = uuid(&sample("mov", "0n"));
    if make_third {
        let _ = world.db.ask(&format!(
            "ALTER TABLE wallet.activity DISABLE TRIGGER USER;
             INSERT INTO wallet.activity (wallet_id, acted_on, dormant_on, cause_id)
             VALUES ('{third}', current_date, current_date, gen_random_uuid())
             ON CONFLICT (wallet_id) DO UPDATE SET dormant_on = current_date;
             ALTER TABLE wallet.activity ENABLE TRIGGER USER;"
        ));
    }
    let _ = world.db.ask(&format!(
        "ALTER TABLE wallet.unclaimed DISABLE TRIGGER USER;
         INSERT INTO wallet.unclaimed (id, wallet_id, party_id, currency, amount, state, kept_on,
             movement_in, cause_id)
         VALUES ('00000000-0000-4000-8000-000000000021', '{third}', '{PERSON}', 'XAF', 4500,
                 'kept', current_date, '{movement}', gen_random_uuid()),
             ('00000000-0000-4000-8000-000000000022', '{second}', '{OTHER}', 'XAF', 100,
                 'kept', current_date, gen_random_uuid(), gen_random_uuid());
         ALTER TABLE wallet.unclaimed ENABLE TRIGGER USER;"
    ));
}

impl World {
    /// Inserts a wallet with its account.
    pub(crate) async fn made(&self, made: &Made<'_>) -> LedgerAccountId {
        let id = sample("wal", made.end);
        let request = OpenAccountRequest {
            code: code("2000"),
            currency: Currency::parse(made.currency).unwrap(),
            owner_ref: Some(EntityRef::parse(&id).unwrap()),
            policy: None,
            overdraft_limit: None,
            busy: false,
        };
        let account = self
            .context()
            .transaction(Cause::operation("ledger.OpenAccount"), async |tx| {
                self.ledger.open_account(tx, &request).await
            })
            .await
            .unwrap()
            .account
            .id;
        let ledger_account = account.to_string();
        let mut statements = format!(
            "ALTER TABLE wallet.wallet DISABLE TRIGGER USER;
             ALTER TABLE wallet.holder DISABLE TRIGGER USER;
             INSERT INTO wallet.wallet (id, kind, purpose, owner_ref, currency, number, state,
                 signing, account_id, open_key, opening_class, opening_hash, opened_at,
                 activated_at, cause_id)
             VALUES ('{}', 'customer', '{}', '{}', '{}', '{}', '{}', '{}', '{}',
                 gen_random_uuid(), 'sample', decode(repeat('00', 32), 'hex'), '{OPENED}',
                 CASE WHEN '{}' = 'active' THEN '{OPENED}'::timestamptz END, gen_random_uuid());",
            uuid(&id),
            made.purpose,
            made.owner,
            made.currency,
            made.number,
            made.state,
            made.signing,
            uuid(&ledger_account),
            made.state,
        );
        let owner = [(made.owner, "active")];
        for (nth, (party, state)) in owner.iter().chain(made.others).enumerate() {
            let right = if nth == 0 { "owner" } else { "joint_holder" };
            write!(
                statements,
                "INSERT INTO wallet.holder (wallet_id, party_id, holder_right, state,
                     accepted_at, cause_id)
                 VALUES ('{}', '{party}', '{right}', '{state}',
                     CASE WHEN '{state}' = 'active' THEN '{OPENED}'::timestamptz END,
                     gen_random_uuid());",
                uuid(&id)
            )
            .unwrap();
        }
        statements.push_str(
            "ALTER TABLE wallet.wallet ENABLE TRIGGER USER;
             ALTER TABLE wallet.holder ENABLE TRIGGER USER;",
        );
        let _ = self.db.ask(&statements);
        account
    }

    /// Books money from the bank and gives the journal the ID of the samples.
    pub(crate) async fn paid_in(
        &self,
        bank: LedgerAccountId,
        account: LedgerAccountId,
        units: i64,
        journal: &str,
    ) {
        let line = |account_id, side| LedgerPostingLine {
            account_id,
            side,
            amount: xaf(units),
        };
        let posting = LedgerPosting {
            source_key: code(&format!("seed:{journal}")),
            movement_id: kit_ids::MovementId::parse(&sample("mov", "02")).unwrap(),
            business_date: Some(BusinessDate::parse("2026-03-10").unwrap()),
            lines: vec![line(bank, Debit), line(account, Credit)],
            ..self.posting()
        };
        let booked = self
            .context()
            .transaction(Cause::operation("ledger.Post"), async |tx| {
                let posting = posting.clone();
                self.ledger.post(tx, &PostRequest { posting }).await
            })
            .await
            .unwrap();
        self.renamed(&booked.id.to_string(), &sample("jnl", journal));
    }

    pub(crate) async fn xaf_bank(&self) -> LedgerAccountId {
        let request = OpenAccountRequest {
            code: code("1000"),
            currency: Currency::parse("XAF").unwrap(),
            owner_ref: None,
            policy: None,
            overdraft_limit: None,
            busy: false,
        };
        self.context()
            .transaction(Cause::operation("ledger.OpenAccount"), async |tx| {
                self.ledger.open_account(tx, &request).await
            })
            .await
            .unwrap()
            .account
            .id
    }

    /// Gives a row of the ledger or the wallets, and every row that names it, a new ID.
    pub(crate) fn renamed(&self, old: &str, new: &str) {
        let _ = self.db.ask(&format!(
            "SET session_replication_role = replica;
             DO $$ DECLARE c record; BEGIN
                FOR c IN SELECT table_schema AS s, table_name AS t, column_name AS n
                    FROM information_schema.columns JOIN information_schema.tables
                    USING (table_catalog, table_schema, table_name)
                    WHERE table_schema IN ('ledger', 'wallet') AND udt_name = 'uuid'
                        AND table_type = 'BASE TABLE' LOOP
                    EXECUTE format('ALTER TABLE %I.%I DISABLE TRIGGER USER', c.s, c.t);
                    EXECUTE format('UPDATE %I.%I SET %I = %L WHERE %I = %L', c.s, c.t, c.n,
                        '{new_id}'::uuid, c.n, '{old_id}'::uuid);
                    EXECUTE format('ALTER TABLE %I.%I ENABLE TRIGGER USER', c.s, c.t);
                END LOOP;
             END $$;",
            new_id = uuid(new),
            old_id = uuid(old),
        ));
    }

    /// The end of a hold of the samples.
    pub(crate) fn hold_ends(&self, hold: &str, at: Instant) {
        let _ = self.db.ask(&format!(
            "ALTER TABLE ledger.hold DISABLE TRIGGER USER;
             UPDATE ledger.hold SET expires_at = '{at}' WHERE id = '{}';
             ALTER TABLE ledger.hold ENABLE TRIGGER USER;",
            uuid(hold)
        ));
    }
}
