// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The first payment of a simulated cell: two customers, money for one of them, and a transfer
//! through the engine as its program composes it, over the running programs of the cell. The
//! confirmation is made here, because the app and the guard are not part of this cell.

use std::path::Path;
use std::sync::Arc;

use aws_lc_rs::digest::{SHA256, digest};
use configuration::Reader;
use configuration::pack::Pack;
use engine_part::{Compiler, Core, Current, Follower, NoGuard, NoPin, Outside, People, Risk, Seal};
use kit_contract::{
    Admitted, Approved, Assurance, Call, Caller, Channel, Code, Declared, Device, EntityRef, Hash,
    Module, Principal, Session, Strength, UuidText,
};
use kit_db::{Cause, Context, Database, DbError, Tx, Work};
use kit_ids::{
    ApprovalId, BusinessDate, BusinessZone, Clock as _, ClosingTime, DeviceId, Instant,
    LedgerAccountId, MovementId, PartyId, Random as _, SessionId, SystemClock, SystemRandom,
    WalletId,
};
use kit_money::{Currency, Money};
use kit_program::ask::Asking;
use kit_program::part::context;
use kit_program::tls::FolderSource;
use kit_request::Part;
use ledger::{LedgerPosting, LedgerSide, ModuleName};
use movement::{
    Ends, EndsPage, Engine, MovementAmountMode, MovementEndpoint, MovementEndpointKind,
    MovementQuote, MovementState, NoAnswer, QuoteRequest, SubmitRequest, op,
};
use wallets::{CellLevel, Evidence, Line, Opening, Place, Wallets};

use crate::certificates::home;
use crate::customers::person;
use crate::programs::Programs;
use crate::release::{CURRENCY, Refused, cell};

/// What the payer has at first, and what is paid.
const FUNDS: i64 = 100_000;
const AMOUNT: i64 = 10_000;

/// What the payment has done.
#[derive(Clone, Debug)]
pub struct Paid {
    /// The movement.
    pub movement: String,
    /// What the payer has left, in minor units.
    pub payer: i64,
    /// What the receiver has.
    pub receiver: i64,
}

/// No session has ended; `identity` is not part of this cell.
struct NothingEnded;

impl Ends for NothingEnded {
    fn since<'a>(&'a self, _: Option<&'a str>) -> Work<'a, EndsPage, NoAnswer> {
        let position = "0".to_owned();
        let (ended, more) = (Vec::new(), false);
        Box::pin(std::future::ready(Ok(EndsPage {
            ended,
            position,
            more,
        })))
    }
}

/// No wallet is under a legal stop; `operations` is not part of this cell.
struct NoStops;

impl wallets::Stops for NoStops {
    fn holds<'t>(
        &'t self,
        _: &'t mut Tx<'_>,
        _: &'t wallets::About,
    ) -> Work<'t, Option<bool>, DbError> {
        Box::pin(std::future::ready(Ok(Some(false))))
    }
}

/// A customer with a wallet, on a phone of his own.
struct Person {
    party: PartyId,
    wallet: WalletId,
    session: SessionId,
    device: DeviceId,
}

struct Bench {
    database: Database,
    engine: Engine,
    ledger: ledger::Ledger,
    wallets: Wallets,
}

fn refused(fault: impl core::fmt::Debug) -> Refused {
    format!("{fault:?}").into()
}

fn word(text: &str) -> Result<Code, Refused> {
    Code::parse(text).map_err(refused)
}

fn money(units: i64) -> Result<Money, Refused> {
    Ok(Money::new(
        Currency::parse(CURRENCY).map_err(refused)?,
        units,
    ))
}

fn key() -> Result<UuidText, Refused> {
    let mut bytes = [0_u8; 16];
    SystemRandom.fill(&mut bytes);
    let text = crate::release::hex(&bytes);
    let part = |range| text.get(range).unwrap_or_default();
    let text = format!(
        "{}-{}-4{}-8{}-{}",
        part(0..8),
        part(8..12),
        part(13..16),
        part(17..20),
        part(20..32)
    );
    UuidText::parse(&text).map_err(refused)
}

/// The engine as its program composes it, with the certificates of its part.
async fn composed(
    folder: &Path,
    programs: &Programs,
    database: Database,
) -> Result<Bench, Refused> {
    let read = |name: &str| std::fs::read(folder.join("release").join(name));
    let pack = Pack::load(&read("pack.json")?, Some(&read("base.json")?)).map_err(refused)?;
    let (clock, random) = (Arc::new(SystemClock), Arc::new(SystemRandom));
    let currency = money(0)?.currency();
    let keys = folder.join("keys/engine");
    let compiler = Compiler {
        pack: pack.clone(),
        clock: clock.clone(),
        currency,
    };
    let trust = engine_part::trust(&keys, cell()?).ok_or("the staff key list")?;
    let reader = Reader::empty(
        pack.clone(),
        Arc::new(compiler),
        clock.clone(),
        Arc::new(trust),
    );
    let reader = Arc::new(reader);
    let own = home(Part::home(Module::Movement).ok_or("no part")?)?;
    let source = Arc::new(FolderSource::new(programs.caller.clone()));
    let follower = Follower::new(own, source.clone(), programs.configuration);
    let follower = follower.ok_or("no follower")?;
    for _ in 0..50 {
        if reader.ready() {
            break;
        }
        follower.follow(&reader).await;
    }
    if !reader.ready() {
        return Err("the configuration is not taken".into());
    }
    let asking = |module, address, service| {
        Asking::new(Module::Movement, own, source.clone(), clock.clone())
            .reaching(module, address, service)
    };
    let people = asking(Module::Parties, programs.people, "wallet.v1.PartyService");
    let risk = asking(Module::Risk, programs.risk, "wallet.v1.RiskService");
    let core = Core {
        cell: own.cell,
        country: pricing_limits::Code::parse(&pack.country).map_err(refused)?,
        currency,
        zone: BusinessZone::parse("America/La_Paz").map_err(refused)?,
        closing: ClosingTime::parse("00:00").map_err(refused)?,
    };
    let outside = Outside {
        configuration: Arc::new(Current(reader)),
        screening: Arc::new(Risk(Some(risk))),
        people: Arc::new(People::new(Some(people), clock.clone())),
        ends: Arc::new(NothingEnded),
        pins: Arc::new(NoPin),
        guard: Arc::new(NoGuard),
        stops: Arc::new(NoStops),
        chain_key: Arc::new(Seal::read(&keys.join("chain")).ok_or("the chain key")?),
    };
    let (engine, ledger) = engine_part::compose(
        core,
        database.clone(),
        clock.clone(),
        random.clone(),
        outside,
    );
    let settings = Arc::new(wallets::Settings::new(vec![currency]));
    let outbox = Arc::new(wallets::EventOutbox);
    let wallets = Wallets::new(
        ledger.clone(),
        clock,
        random,
        settings,
        outbox,
        Arc::new(NoStops),
    );
    Ok(Bench {
        database,
        engine,
        ledger,
        wallets: wallets.with_levels(Arc::new(CellLevel::Normal)),
    })
}

impl Bench {
    fn context(&self) -> Result<Context, Refused> {
        context(&self.database, &SystemRandom, "movement").ok_or_else(|| "no context".into())
    }

    /// Opens the business day and the accounts of the institution; answers that of its bank.
    async fn books(&self) -> Result<LedgerAccountId, Refused> {
        let today: String = SystemClock.now().to_string().chars().take(10).collect();
        let today = BusinessDate::parse(&today).map_err(refused)?;
        let mut ctx = self.context()?;
        let turn = Cause::operation("ledger.TurnDay");
        let turned = ctx.transaction(turn, async |tx| {
            while self.ledger.turn_day(tx, today).await?.is_some() {}
            Ok::<_, ledger::Fault>(())
        });
        turned.await.map_err(refused)?;
        let mut bank = None;
        for code in ["4000", "2500.service_duty", "2500.sales_tax", "1000"] {
            let request = ledger::OpenAccountRequest {
                code: word(code)?,
                currency: money(0)?.currency(),
                owner_ref: None,
                policy: None,
                overdraft_limit: None,
                busy: false,
            };
            let open = Cause::operation("ledger.OpenAccount");
            let opened = ctx.transaction(open, async |tx| {
                self.ledger.open_account(tx, &request).await
            });
            bank = Some(opened.await.map_err(refused)?.account.id);
        }
        bank.ok_or_else(|| "no account".into())
    }

    async fn customer(
        &self,
        people: &Path,
        database: &Database,
        name: &str,
    ) -> Result<Person, Refused> {
        let party = person(people, database, name).await?;
        let opening = Opening {
            key: key()?,
            kind: wallets::WalletKind::Customer,
            purpose: wallets::WalletPurpose::Main,
            currency: money(0)?.currency(),
            owner: EntityRef::parse(&party.to_string()).map_err(refused)?,
            signing: None,
            holders: Vec::new(),
            evidence: Evidence {
                class: word("confirmation")?,
                hash: [7; 32],
                confirmed_by: Some(party),
            },
        };
        let mut ctx = self.context()?;
        let opened = ctx.transaction(Cause::operation("wallet.Open"), async |tx| {
            self.wallets.open(tx, &opening).await
        });
        Ok(Person {
            party,
            wallet: opened.await.map_err(refused)?.wallet_id,
            session: SessionId::new(&SystemClock, &SystemRandom),
            device: DeviceId::new(&SystemClock, &SystemRandom),
        })
    }

    /// Money that came from the bank of the institution.
    async fn fund(&self, wallet: WalletId, bank: LedgerAccountId) -> Result<(), Refused> {
        let posting = LedgerPosting {
            source_key: word("unused")?,
            movement_id: MovementId::new(&SystemClock, &SystemRandom),
            rule: word("transfer:1")?,
            kind: word("transfer")?,
            reverses: None,
            business_date: None,
            value_date: None,
            lines: Vec::new(),
            captures: Vec::new(),
        };
        let amount = money(FUNDS)?;
        let line = |place, side| Line {
            place,
            side,
            amount,
        };
        let lines = [
            line(Place::Account(bank), LedgerSide::Debit),
            line(Place::Wallet(wallet), LedgerSide::Credit),
        ];
        let intent = ledger::Intent {
            module: ModuleName::parse("movement").map_err(refused)?,
            key: word(&format!("funds.{}", wallet.to_string().replace('_', ".")))?,
        };
        let mut ctx = self.context()?;
        let done = ctx.transaction(Cause::operation("wallet.Fund"), async |tx| {
            let posting = posting.clone();
            self.wallets.post(tx, &intent, posting, &lines, &[]).await
        });
        done.await.map(drop).map_err(refused)
    }

    async fn available(&self, person: &Person) -> Result<i64, Refused> {
        let mut ctx = self.context()?;
        let read = ctx.transaction(Cause::operation("wallet.Balance"), async |tx| {
            self.wallets.balance(tx, person.wallet).await
        });
        Ok(read.await.map_err(refused)?.available.minor_units())
    }

    async fn paid(&self, from: &Person, to: &Person) -> Result<String, Refused> {
        let endpoint = |wallet: WalletId| {
            Ok::<_, Refused>(MovementEndpoint {
                kind: MovementEndpointKind::Wallet,
                reference: Some(EntityRef::parse(&wallet.to_string()).map_err(refused)?),
                account_id: None,
                account_code: None,
            })
        };
        let request = QuoteRequest {
            movement_type: word("p2p_transfer")?,
            source: endpoint(from.wallet)?,
            destination: endpoint(to.wallet)?,
            amount_mode: MovementAmountMode::Send,
            amount: money(AMOUNT)?,
            parts: Vec::new(),
            structured_reference: None,
            second_person: None,
            service_step: false,
            parent_id: None,
            relation: None,
            mandate: None,
            counter: None,
            counter_receiver: None,
        };
        let mut ctx = self.context()?;
        let asked = admitted::<op::Quote>(from, None)?;
        let quote = self.engine.quote(&mut ctx, &asked, request).await;
        let quote = quote.map_err(refused)?.quote;
        let confirmed = admitted::<op::Submit>(from, Some(confirmed(&quote)?))?;
        let request = SubmitRequest {
            quote_id: quote.quote_id,
            proofs: Vec::new(),
            confirm_duplicate: true,
            note_ref: None,
        };
        let done = self.engine.submit(&mut ctx, &confirmed, request).await;
        let movement = done.map_err(refused)?.movement;
        if movement.state == MovementState::Completed {
            Ok(movement.movement_id.to_string())
        } else {
            Err(format!("the payment is {}", movement.state.code()).into())
        }
    }
}

/// What the payer has seen and confirmed: act and hash of the content of the quote.
fn confirmed(quote: &MovementQuote) -> Result<(String, Hash), Refused> {
    struct Shown;
    impl kit_class::Purpose for Shown {
        fn name(&self) -> &'static str {
            "movement.simulated"
        }
    }
    let content = quote.content.as_ref().ok_or("a quote without content")?;
    let rows: Vec<_> = content
        .rows
        .iter()
        .map(|row| {
            serde_json::json!({
                "key": row.key.as_str(), "type": row.r#type.as_str(),
                "value": row.value.reveal_for(&Shown),
            })
        })
        .collect();
    let act = content.act.as_str().to_owned();
    let all = serde_json::json!({
        "act": act, "ref": quote.quote_id.to_string(), "rows": rows,
        "until": content.until.to_string(), "v": "1",
    });
    let text = configuration::json::canonical(&all);
    let hash = crate::release::hex(digest(&SHA256, text.as_bytes()).as_ref());
    Ok((act, Hash::parse(&hash).map_err(refused)?))
}

/// A call of this person. In a real cell the request layer makes it from the proofs of the app.
#[expect(
    clippy::disallowed_methods,
    reason = "the simulated cell has no app that could prove a session and a confirmation"
)]
fn admitted<O: Declared>(
    who: &Person,
    approval: Option<(String, Hash)>,
) -> Result<Admitted<O>, Refused> {
    let holder = Hash::parse(&"ab".repeat(32)).map_err(refused)?;
    let session = Session::proven(who.session, who.party, holder);
    let approved = match approval {
        Some((act, content)) => {
            let id = ApprovalId::new(&SystemClock, &SystemRandom);
            let act = word(&act)?;
            Some(Approved::proven(id, Strength::Approve, act, content))
        }
        None => None,
    };
    let own = cell()?.id;
    let principal = Principal::person(own, Channel::App, Caller::Customer, session, approved);
    let principal = principal.ok_or("no principal")?.on_device(Device {
        id: who.device,
        assurance: Assurance::Al3,
    });
    let deadline =
        Instant::from_unix_millis(SystemClock.now().unix_millis().saturating_add(60_000));
    let call = Call::new(principal, deadline.map_err(refused)?).with_key(key()?);
    Admitted::check(&call).map_err(refused)
}

/// Opens two customers in the running cell, gives one of them money and pays from him to the
/// other one.
///
/// # Errors
/// The first step that did not work.
pub async fn pay(folder: &Path, programs: &Programs) -> Result<Paid, Refused> {
    let open = |user| programs.database(user);
    let bench = composed(folder, programs, open("engine")?).await?;
    let bank = bench.books().await?;
    let (people, database) = (folder.join("keys/people"), open("people")?);
    let payer = bench.customer(&people, &database, "Ada").await?;
    let receiver = bench.customer(&people, &database, "Bela").await?;
    bench.fund(payer.wallet, bank).await?;
    let movement = bench.paid(&payer, &receiver).await?;
    Ok(Paid {
        movement,
        payer: bench.available(&payer).await?,
        receiver: bench.available(&receiver).await?,
    })
}
