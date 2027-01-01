// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The cash position with its three scenarios and the alert floor (BUS-093).

use kit_contract::Admitted;
use kit_db::{Cause, Context, Tx};
use kit_flow::{Boundary, Moment};
use kit_ids::{BusinessDate, CompanyAccountId, WalletId};
use kit_money::{Currency, Money};
use serde_json::{Value, json};

use crate::access::{Touches, names_of};
use crate::module::{About, whom};
use crate::module::{accept, acting, tell};
use crate::once::Once;
use crate::queries::{FloorSet, PositionDays, PositionFloors, PositionIncome, PositionWarn};
use crate::{
    BusinessEvent, BusinessModule, BusinessPositionWarning, BusinessScenario, Fault,
    GetPositionRequest, GetPositionResponse, SetAlertFloorRequest, SetAlertFloorResponse, op,
};

const DAYS: usize = 90;
const SCENARIOS: [&str; 3] = ["EXPECTED", "LATE", "CAUTIOUS"];

/// Open income of one account: account, wallet, currency, days from today, amount.
type Income = (String, String, String, i32, i64, String);

/// What one account holds, expects and owes in the days to come.
struct Lines {
    wallet: String,
    balance: Money,
    income: i64,
    planned: i64,
    /// Balance at the end of each day, per scenario.
    days: [Vec<i64>; 3],
}

/// The day on which income of this due day arrives; none beyond the last day.
fn arrives(due: i32, shift: i64) -> Option<usize> {
    let day = i64::from(due).checked_add(shift)?.max(0);
    usize::try_from(day).ok().filter(|day| *day < DAYS)
}

/// Balances day by day from the change of each day.
fn running(start: i64, changes: &[i64]) -> Vec<i64> {
    changes
        .iter()
        .scan(start, |sum, change| {
            *sum = sum.saturating_add(*change);
            Some(*sum)
        })
        .collect()
}

fn add(changes: &mut [i64], day: usize, units: i64) {
    if let Some(change) = changes.get_mut(day) {
        *change = change.saturating_add(units);
    }
}

fn lines(
    wallet: &str,
    balance: Money,
    income: &[Income],
    planned: &[(u16, i64)],
    late_days: i64,
) -> Lines {
    let mut days = [vec![0_i64; DAYS], vec![0_i64; DAYS], vec![0_i64; DAYS]];
    let (mut expected, mut owed) = (0_i64, 0_i64);
    for (day, units) in planned {
        let day = usize::from(*day);
        if day < DAYS {
            owed = owed.saturating_add(*units);
            for changes in &mut days {
                add(changes, day, units.saturating_neg());
            }
        }
    }
    let [on_time, late, _] = &mut days;
    let own = income
        .iter()
        .filter(|i| i.1 == wallet && i.2 == balance.currency().code());
    for (.., due, units, _) in own {
        if let Some(day) = arrives(*due, 0) {
            expected = expected.saturating_add(*units);
            add(on_time, day, *units);
        }
        if let Some(day) = arrives(*due, late_days) {
            add(late, day, *units);
        }
    }
    Lines {
        wallet: wallet.to_owned(),
        balance,
        income: expected,
        planned: owed,
        days: days.map(|changes| running(balance.minor_units(), &changes)),
    }
}

impl BusinessModule {
    fn late_days(&self) -> Result<i64, Fault> {
        Ok(crate::account::seconds(self.settings.late_shift)? / 86_400)
    }

    async fn lines_of(&self, wallet: &str, income: &[Income]) -> Result<Lines, Fault> {
        let id = WalletId::parse(wallet).map_err(|_| Fault::Damaged("wallet"))?;
        self.boundaries.step_boundary(Boundary::new(
            "business.Position",
            "read_account",
            Moment::BeforeSending,
        ));
        let balance = self.billing.balance(id).await?;
        let planned = self.billing.planned(id).await?;
        Ok(lines(wallet, balance, income, &planned, self.late_days()?))
    }

    pub(crate) async fn do_get_position(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::GetPosition>,
        _: GetPositionRequest,
    ) -> Result<GetPositionResponse, Fault> {
        let (member, wallets) = self.reader(ctx, admitted).await?;
        let (income, dates, floors) = ctx
            .read_boxed(|rx| {
                let account = &member.account;
                Box::pin(async move {
                    let income = rx.all::<PositionIncome>((Some(account),)).await?;
                    let dates = rx.all::<PositionDays>(()).await?;
                    let floors = rx.all::<PositionFloors>((Some(account),)).await?;
                    Ok::<_, Fault>((income, dates, floors))
                })
            })
            .await?;
        let mut all = Vec::new();
        for wallet in &wallets {
            all.push(self.lines_of(wallet, &income).await?);
        }
        // One line per scenario, over the accounts in the currency of the first.
        let currency = all.first().map(|l| l.balance.currency());
        let same: Vec<&Lines> = all
            .iter()
            .filter(|l| Some(l.balance.currency()) == currency)
            .collect();
        let mut points = Vec::new();
        for (place, scenario) in SCENARIOS.iter().enumerate() {
            for (day, (date,)) in dates.iter().enumerate() {
                let balances = same.iter().filter_map(|l| l.days.get(place)?.get(day));
                let sum = balances.fold(0_i64, |sum, b| sum.saturating_add(*b));
                points.extend(currency.map(|currency| {
                    json!({ "scenario": format!("BUSINESS_SCENARIO_{scenario}"), "date": date,
                        "balance": money(Money::new(currency, sum)) })
                }));
            }
        }
        let shown: Vec<Value> = all
            .iter()
            .map(|l| {
                let of = |units| money(Money::new(l.balance.currency(), units));
                json!({ "walletId": l.wallet, "balance": money(l.balance),
                    "expectedIncome": of(l.income), "plannedPayments": of(l.planned) })
            })
            .collect();
        let as_of = self.clock.now().to_string();
        let mut answer = json!({ "wallets": shown, "points": points, "asOf": as_of });
        if let (Some((_, units, code, _)), Some(object)) = (floors.first(), answer.as_object_mut())
        {
            let code = Currency::parse(code).map_err(|_| Fault::Damaged("currency"))?;
            object.insert("alertFloor".to_owned(), money(Money::new(code, *units)));
        }
        accept(answer)
    }

    pub(crate) async fn do_set_alert_floor(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::SetAlertFloor>,
        request: SetAlertFloorRequest,
    ) -> Result<SetAlertFloorResponse, Fault> {
        let who = acting(admitted)?;
        let once = Once::of(admitted, &request)?;
        if let Some(answer) = once.first(tx).await? {
            return Ok(answer);
        }
        let names = names_of::<op::SetAlertFloor>();
        let member = self.require_in(tx, who, &names, Touches::default()).await?;
        if request.alert_floor.is_some_and(|m| m.minor_units() < 0) {
            return Err(Fault::invalid("alert_floor"));
        }
        let units = request.alert_floor.map(Money::minor_units);
        let code = request.alert_floor.map(|m| m.currency().code().to_owned());
        let actor = who.actor();
        let params = (&*member.account, units, code.as_deref(), &*actor);
        tx.optional::<FloorSet>(params).await?;
        let answer = SetAlertFloorResponse {
            alert_floor: request.alert_floor,
        };
        once.keep(tx, &answer).await?;
        self.boundaries.step_boundary(Boundary::new(
            "business.SetAlertFloor",
            "set_alert_floor",
            Moment::BeforeChange,
        ));
        Ok(answer)
    }

    /// The job that warns where the line of a scenario falls below the floor of its company,
    /// once a day and account.
    ///
    /// # Errors
    /// The others did not answer, or the database did not do the work.
    pub async fn warn_due(&self, ctx: &mut Context) -> Result<usize, Fault> {
        let (floors, income, dates) = ctx
            .read_boxed(|rx| {
                Box::pin(async move {
                    let floors = rx.all::<PositionFloors>((None,)).await?;
                    let income = rx.all::<PositionIncome>((None,)).await?;
                    let dates = rx.all::<PositionDays>(()).await?;
                    Ok::<_, Fault>((floors, income, dates))
                })
            })
            .await?;
        let mut breaches = Vec::new();
        for (account, floor, currency, wallets) in floors {
            for wallet in wallets {
                let line = self.lines_of(&wallet, &income).await?;
                if line.balance.currency().code() != currency {
                    continue;
                }
                let first = SCENARIOS.iter().zip(&line.days).find_map(|(name, days)| {
                    let day = days.iter().position(|balance| *balance < floor)?;
                    Some((*name, dates.get(day)?.0.clone()))
                });
                breaches
                    .extend(first.map(|(name, date)| (account.clone(), line.wallet, name, date)));
            }
        }
        self.boundaries.step_boundary(Boundary::new(
            "business.WarnDue",
            "warn",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation("business.WarnDue"), |tx| {
            let breaches = &breaches;
            Box::pin(async move { warned(tx, breaches).await })
        })
        .await
    }
}

/// Records each warning and publishes those that are new today.
async fn warned(
    tx: &mut Tx<'_>,
    breaches: &[(String, String, &'static str, String)],
) -> Result<usize, Fault> {
    let mut told = 0_usize;
    for (account, wallet, scenario, date) in breaches {
        let new = tx.optional::<PositionWarn>((account, wallet)).await?;
        if !new.is_some_and(|row| row.0) {
            continue;
        }
        let damaged = || Fault::Damaged("warning");
        let scenario = match *scenario {
            "EXPECTED" => BusinessScenario::Expected,
            "LATE" => BusinessScenario::Late,
            _ => BusinessScenario::Cautious,
        };
        let event = BusinessPositionWarning {
            party_ids: whom(tx, account, About::Company).await?,
            company_id: CompanyAccountId::parse(account).map_err(|_| damaged())?,
            wallet_id: WalletId::parse(wallet).map_err(|_| damaged())?,
            date: BusinessDate::parse(date).map_err(|_| damaged())?,
            scenario,
        };
        tell(tx, account, BusinessEvent::PositionWarning(event)).await?;
        told = told.saturating_add(1);
    }
    Ok(told)
}

fn money(amount: Money) -> Value {
    kit_contract::Wire::write(&amount)
}
