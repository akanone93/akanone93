// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The module `accounts` and what it asks of `wallets`. Statements and letters, and the links
//! to bank accounts, stay closed: the module refuses them while nothing is joined.

use std::sync::Arc;
use std::time::Duration;

use accounts::{
    AccountDirection, AccountEntryState, AccountFormat, AccountKind, AccountModule, Asking,
    CoreAccount, History, Hold, Item, Keys, Movement, Reading, Settings, SourceDown, Sources,
    Target,
};
use kit_contract::{Code, Language, Module, Value, Wire as _};
use kit_db::Database;
use kit_ids::{CalendarDate, Instant, MovementId, PartyId, Random, SystemClock};
use kit_jobs::Step;
use kit_money::{Currency, Rate};
use kit_program::alerts::Alerts;
use kit_program::ask::NotDone;
use kit_program::jobs::done;
use kit_program::part::{Common, ModuleKeys, Offer};
use kit_program::run::StartFault;

use crate::around::Around;
use crate::net::{Held, Line, Net};
use standing::absent_boxed;
use standing::{Chosen, House};

/// Everything around `accounts`.
struct Peers {
    net: Arc<Net>,
    house: House,
    alerts: Alerts,
    settings: Settings,
}

/// The time of one question to a source.
const WAIT: Duration = Duration::from_secs(3);

fn settings(chosen: &Chosen, house: &House) -> Result<Settings, StartFault> {
    Ok(Settings {
        balance_cache: chosen.span("account.balanceCache")?,
        stale_after: chosen.span("account.staleAfter")?,
        rate_max_age: chosen.span("account.rateMaxAge")?,
        index_lag: chosen.span("account.indexLag")?,
        history_online: chosen.count("account.historyOnline")?,
        closed_keep: chosen.months("account.closedKeep")?,
        verify_rate: chosen.count("account.verifyRateLimit")?,
        source_wait: WAIT,
        older_wait: chosen.span("account.olderWait")?,
        main_currency: house.currency,
    })
}

fn down(_: NotDone) -> SourceDown {
    SourceDown
}

fn hold(held: &Held) -> Result<Hold, SourceDown> {
    Ok(Hold {
        amount: held.amount,
        reason: Code::accept(Value::from(held.reason.to_lowercase())).map_err(|_| SourceDown)?,
        ends_at: held.ends_at,
    })
}

/// The time of an entry: that inside its identifier, as long as it fits the business date of
/// the entry. An entry that was taken over has only its date.
fn time_of(house: &House, line: &Line) -> Option<Instant> {
    let date = CalendarDate::parse(&line.business_date).ok()?;
    let digits = line.id.get(..13)?.replace('-', "");
    let within = i64::from_str_radix(&digits, 16)
        .ok()
        .and_then(|millis| Instant::from_unix_millis(millis).ok())
        .filter(|at| {
            let (day, _) = house.now(*at);
            [Some(day), day.plus_days(1), day.plus_days(-1)].contains(&Some(date))
        });
    within.or_else(|| house.starts(date))
}

fn item(house: &House, line: Line) -> Option<Item> {
    let at = time_of(house, &line)?;
    let movement = line.movement.map(|id| MovementId::parse(&id));
    Some(Item {
        source_ref: line.id,
        movement_id: movement.transpose().ok()?,
        network_ref: None,
        direction: if line.incoming {
            AccountDirection::In
        } else {
            AccountDirection::Out
        },
        amount: line.amount,
        fee: None,
        tax: None,
        state: AccountEntryState::Completed,
        r#type: Code::accept(Value::from(line.kind)).ok()?,
        counterparty_ref: None,
        payee_name: None,
        merchant_category: None,
        biller_kind: None,
        label_key: None,
        booked_at: Some(at),
        created_at: at,
    })
}

impl Sources for Peers {
    fn balance<'a>(&'a self, target: Target<'a>) -> Asking<'a, Reading> {
        Box::pin(async move {
            // A bank account needs the customer number of the bank, which `parties` does not
            // give to this module.
            if target.kind != AccountKind::Wallet {
                return Err(SourceDown);
            }
            let found = self.net.position(target.reference).await.map_err(down)?;
            Ok(Reading {
                available: found.available,
                booked: found.booked,
                as_of: found.as_of,
                holds: found
                    .holds
                    .into_iter()
                    .map(|held| hold(&held))
                    .collect::<Result<_, _>>()?,
            })
        })
    }

    fn history<'a>(&'a self, target: Target<'a>, since: Option<Instant>) -> Asking<'a, History> {
        Box::pin(async move {
            if target.kind != AccountKind::Wallet {
                return Err(SourceDown);
            }
            let first = since.map(|at| self.house.now(at).0.to_string());
            let found = self.net.lines(target.reference, first.as_deref()).await;
            let (lines, complete_to) = found.map_err(down)?;
            let items = lines.into_iter().map(|line| item(&self.house, line));
            Ok(History {
                items: items.collect::<Option<_>>().ok_or(SourceDown)?,
                complete_to,
            })
        })
    }

    // `movement.Get` answers customers only; the rates are not served; no program draws pages.
    absent_boxed! { Err(SourceDown) =>
        bank_accounts(PartyId) -> Asking<'a, Vec<CoreAccount>>;
        movement(MovementId) -> Asking<'a, Option<Movement>>;
        render(&'a str, &'a str, AccountFormat, &'a Language) -> Asking<'a, Vec<u8>>;
    }

    fn rate(&self, base: Currency, quote: Currency) -> Asking<'_, Option<(Rate, Instant)>> {
        Box::pin(async move { self.net.mid_rate(base, quote).await.map_err(down) })
    }

    fn reason(&self, _: &str) -> Option<(Code, Code)> {
        // The tables of reason codes come with the connector of a core.
        None
    }

    fn report_unknown(&self, _: &str) -> Asking<'_, ()> {
        self.alerts.raise("account.unknownReason");
        Box::pin(core::future::ready(Ok(())))
    }

    fn settings(&self) -> Settings {
        self.settings
    }
}

pub(crate) async fn serve(
    mut common: Common,
    database: Database,
    around: Around,
    keys: &ModuleKeys,
    random: Arc<dyn Random>,
) -> Result<(), StartFault> {
    common.delivers::<accounts::AccountEvent>(&database, &around.alerts)?;
    let jobs = common.jobs(Module::Accounts, &database, &around.alerts, &random);
    common
        .check(
            accounts::Storage,
            &database,
            random.as_ref(),
            accounts::QUERIES,
        )
        .await?;
    let register = include_str!("../../../../registers/settings/accounts.json");
    let keys = keys.clone();
    let random_of = random.clone();
    let module = around.live(register, move |around, chosen, house| {
        let peers = Arc::new(Peers {
            settings: settings(chosen, &house)?,
            net: around.net.clone(),
            house,
            alerts: around.alerts.clone(),
        });
        let keys = Keys::new(&keys.mark, &keys.seal);
        let clock = Arc::new(SystemClock);
        let module = AccountModule::new(clock, random_of.clone(), peers, keys);
        Ok(module)
    })?;
    let inbox = crate::news::to_accounts(module.clone());
    common.receives(Module::Accounts, &database, inbox);
    let work = kit_program::jobs!(jobs, module;
        make_papers => |ctx| match module.now().make_papers(&mut ctx).await {
                Ok(0) => Some(Step::Idle),
                Ok(_) => Some(Step::Busy),
                Err(_) => None,
            };
        begin_monthly => |ctx| done(module.now().begin_monthly(&mut ctx).await);
        expire_papers => |ctx| done(module.now().expire_papers(&mut ctx).await);
        remove_closed => |ctx| done(module.now().remove_closed(&mut ctx).await);
        prepare_older => |ctx| done(module.now().prepare_older(&mut ctx).await);
    );
    let offer = Offer {
        database,
        module: accounts::Storage,
        service: "wallet.v1.AccountService",
        operations: accounts::OPERATIONS,
        door: move |host| accounts::DbDoor(module.now(), host),
    };
    Box::pin(common.serve(offer, random, work)).await
}
