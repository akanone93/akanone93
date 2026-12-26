// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Recurring payments as they are stored: found and followed with the entries that bring them,
//! in the same commit, and confirmed or dismissed by the customer (`INS-040`, `INS-041`).

use std::collections::BTreeMap;

use jiff::civil::Date;
use kit_contract::{Admitted, Token, UuidText};
use kit_db::{Context, Tx};
use kit_flow::{Boundary, Moment};
use kit_ids::PartyId;

use crate::bounds::{one_more, whole};
use crate::calendar::{add_months, date};
use crate::entries::{day, money};
use crate::gate::require;
use crate::module::session_party;
use crate::once::Once;
use crate::queries::{AddRecurring, DecideRecurring, MoveRecurring, ReceiverPayments, Recurring};
use crate::recurring::{Every, Paid, Tolerance, add_days, detect, near, rose, similar};
use crate::{
    Fault, InsightDecision, InsightError, InsightEvent, InsightModule, InsightPriceIncreased,
    InsightRecurring, InsightRecurringState, InsightState, ListRecurringResponse,
    SetRecurringRequest, SetRecurringResponse, Settings, op,
};

/// ID, receiver, currency, interval, usual amount, last, next, state and account.
pub(crate) type Row = (
    String,
    String,
    String,
    String,
    i64,
    String,
    String,
    String,
    Option<String>,
);

/// A rise that is older than this is history, not news.
const NEWS_DAYS: i64 = 35;

/// What moves with each further payment.
struct Followed {
    id: String,
    every: Every,
    usual: i64,
    last: Date,
    account: Option<String>,
    stopped: bool,
    moved: bool,
}

/// A rise of the usual amount: old, new and the day of the payment.
type Rise = (String, i64, i64, Date);

impl Followed {
    fn of(row: &Row) -> Result<Self, Fault> {
        Ok(Self {
            id: row.0.clone(),
            every: Every::of(&row.3)?,
            usual: row.4,
            last: date(&row.5)?,
            account: row.8.clone(),
            stopped: row.7 == "stopped",
            moved: false,
        })
    }

    /// The payment that continues the series: on a due day, after the last one or after one
    /// that was missed, and of the amount closest to the usual one. A stopped series takes any
    /// later payment of a similar amount.
    fn next<'a>(&self, paid: &'a [Paid], rules: &Settings) -> Result<Option<&'a Paid>, Fault> {
        let tolerance = rules.interval_tolerance_days;
        let mut fitting: Vec<&Paid> = Vec::new();
        for payment in paid.iter().filter(|p| p.day > self.last) {
            let alike = similar(payment.amount, self.usual, rules.amount_tolerance_percent);
            let fits = if self.stopped {
                alike
            } else {
                let on_time = near(payment.day, self.every.after(self.last, 1)?, tolerance)?
                    || near(payment.day, self.every.after(self.last, 2)?, tolerance)?;
                on_time && (alike || payment.amount > self.usual)
            };
            if fits {
                fitting.push(payment);
            }
        }
        // Of the payments around the first due one, the closest to the usual amount.
        let Some(first) = fitting.iter().map(|p| p.day).min() else {
            return Ok(None);
        };
        fitting.retain(|p| matches!(near(p.day, first, tolerance), Ok(true)));
        Ok(fitting
            .into_iter()
            .min_by_key(|p| p.amount.abs_diff(self.usual)))
    }

    fn follow(&mut self, paid: &[Paid], rules: &Settings) -> Result<Vec<Rise>, Fault> {
        let mut rises = Vec::new();
        while let Some(payment) = self.next(paid, rules)? {
            let higher = rose(payment.amount, self.usual, rules.price_rise_percent);
            if higher && !self.stopped {
                rises.push((self.id.clone(), self.usual, payment.amount, payment.day));
            }
            if higher || payment.amount < self.usual {
                self.usual = payment.amount;
            }
            self.last = payment.day;
            self.account.clone_from(&payment.account);
            self.stopped = false;
            self.moved = true;
        }
        Ok(rises)
    }
}

/// The payments to each receiver and currency, newest first.
async fn payments(
    tx: &mut Tx<'_>,
    party: &str,
    receivers: &[String],
    today: Date,
    bound: u32,
) -> Result<BTreeMap<(String, String), Vec<Paid>>, Fault> {
    // Three payments of a year apart lie within this.
    let from = add_months(today, -48)?.to_string();
    let params = (party, receivers, &*from, one_more(bound));
    let rows = whole(tx.all::<ReceiverPayments>(params).await?, bound)?;
    let mut found: BTreeMap<(String, String), Vec<Paid>> = BTreeMap::new();
    for (receiver, currency, day, amount, account) in rows {
        let paid = Paid {
            day: date(&day)?,
            amount,
            account,
        };
        found.entry((receiver, currency)).or_default().push(paid);
    }
    Ok(found)
}

/// A series that the payments show and that is not known yet, stored as detected.
async fn found(
    tx: &mut Tx<'_>,
    (party, number): (&str, i64),
    (receiver, currency): (&str, &str),
    (paid, known): (&[Paid], &[&Row]),
    rules: &Settings,
) -> Result<Option<Followed>, Fault> {
    let tolerance = Tolerance {
        days: rules.interval_tolerance_days,
        percent: rules.amount_tolerance_percent,
    };
    let Some(series) = detect(paid, tolerance)? else {
        return Ok(None);
    };
    // Dismissed for this receiver and interval is final.
    if known.iter().any(|row| row.3 == series.every.code()) {
        return Ok(None);
    }
    let (last, next) = (series.last.to_string(), series.next.to_string());
    let params = (
        party,
        number,
        receiver,
        currency,
        series.every.code(),
        series.account.as_deref(),
        series.usual,
        &*last,
        &*next,
    );
    let added = tx.optional::<AddRecurring>(params).await?;
    Ok(added.map(|row| Followed {
        id: row.0,
        every: series.every,
        usual: series.usual,
        last: series.last,
        account: series.account,
        stopped: false,
        moved: false,
    }))
}

/// Looks at the receivers of new entries. The status of the person is held by the caller.
pub(crate) async fn observe(
    tx: &mut Tx<'_>,
    (party, number): (PartyId, i64),
    receivers: &[String],
    today: Date,
    rules: &Settings,
) -> Result<(), Fault> {
    if receivers.is_empty() {
        return Ok(());
    }
    let id = party.to_string();
    let rows = tx.all::<Recurring>((&id,)).await?;
    let paid = payments(tx, &id, receivers, today, rules.sum_rows).await?;
    for ((receiver, currency), paid) in paid {
        let known: Vec<&Row> = rows
            .iter()
            .filter(|row| row.1 == receiver && row.2 == currency)
            .collect();
        let live = known.iter().find(|row| row.7 != "dismissed");
        let series = if let Some(row) = live {
            Some(Followed::of(row)?)
        } else {
            let of = (&*receiver, &*currency);
            found(tx, (&id, number), of, (&paid, &known), rules).await?
        };
        let Some(mut series) = series else {
            continue;
        };
        let rises = series.follow(&paid, rules)?;
        if series.moved {
            let (last, next) = (series.last, series.every.after(series.last, 1)?);
            let params = (
                &*id,
                &*series.id,
                series.usual,
                &*last.to_string(),
                &*next.to_string(),
                series.account.as_deref(),
            );
            tx.run::<MoveRecurring>(params).await?;
        }
        announce(tx, party, &currency, rises, add_days(today, -NEWS_DAYS)?).await?;
    }
    Ok(())
}

/// `insight.priceIncreased`, with the commit that moves the series past the payment.
async fn announce(
    tx: &mut Tx<'_>,
    party: PartyId,
    currency: &str,
    rises: Vec<Rise>,
    since: Date,
) -> Result<(), Fault> {
    for (series, old, new, of) in rises {
        if of < since {
            continue;
        }
        let event = InsightEvent::PriceIncreased(InsightPriceIncreased {
            party_id: party,
            recurring_id: UuidText::parse(&series).map_err(|_| Fault::Damaged("series"))?,
            old_amount: money(currency, old)?,
            new_amount: money(currency, new)?,
        });
        kit_events::write(tx, &party.to_string(), &event).await?;
    }
    Ok(())
}

fn view(row: &Row) -> Result<InsightRecurring, Fault> {
    let state = match row.7.as_str() {
        "detected" => InsightRecurringState::Detected,
        "confirmed" => InsightRecurringState::Confirmed,
        "dismissed" => InsightRecurringState::Dismissed,
        "stopped" => InsightRecurringState::Stopped,
        _ => return Err(Fault::Damaged("state")),
    };
    Ok(InsightRecurring {
        id: UuidText::parse(&row.0).map_err(|_| Fault::Damaged("series"))?,
        receiver_key: Token::parse(&row.1).map_err(|_| Fault::Damaged("receiver"))?,
        interval_days: Every::of(&row.3)?.days(),
        usual_amount: money(&row.2, row.4)?,
        last_date: day(&row.5)?,
        next_date: day(&row.6)?,
        state,
    })
}

impl InsightModule {
    pub(crate) async fn series(
        &self,
        ctx: &mut Context,
        party: PartyId,
    ) -> Result<Vec<Row>, Fault> {
        let person = party.to_string();
        ctx.read_boxed(|rx| {
            let person = person.clone();
            Box::pin(async move { Ok::<_, Fault>(rx.all::<Recurring>((&person,)).await?) })
        })
        .await
    }

    pub(crate) async fn recurring_list(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::ListRecurring>,
    ) -> Result<ListRecurringResponse, Fault> {
        let party = session_party(admitted)?;
        let standing = self.standing("insight.ListRecurring", party).await;
        let found = self.analysis(ctx, &party.to_string()).await?;
        require(&found, standing)?;
        if found.state != InsightState::Ready {
            return Err(InsightError::NotReady.into());
        }
        let rows = self.series(ctx, party).await?;
        let recurring = rows.iter().map(view).collect::<Result<_, _>>()?;
        Ok(ListRecurringResponse { recurring })
    }

    pub(crate) async fn decide(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::SetRecurring>,
        request: &SetRecurringRequest,
    ) -> Result<SetRecurringResponse, Fault> {
        let party = session_party(admitted)?;
        let number = self.gate_change("insight.SetRecurring", tx, party).await?;
        let once = Once::of(admitted, request)?;
        if let Some(first) = once.first(tx).await? {
            return Ok(first);
        }
        let person = party.to_string();
        let id = request.recurring_id.as_str();
        let rows = tx.all::<Recurring>((&person,)).await?;
        // A series of somebody else looks like one that does not exist.
        let mut row = rows
            .into_iter()
            .find(|row| row.0 == id)
            .ok_or_else(Fault::not_found)?;
        let state = match request.decision {
            InsightDecision::Confirm => "confirmed",
            InsightDecision::Dismiss => "dismissed",
        };
        self.boundaries.step_boundary(Boundary::new(
            "insight.SetRecurring",
            "store",
            Moment::BeforeChange,
        ));
        // Only a detected series is decided.
        let params = (&*person, id, state);
        let done = tx.optional::<DecideRecurring>(params).await?;
        row.7 = done.ok_or_else(Fault::changed)?.0;
        let answer = SetRecurringResponse {
            recurring: view(&row)?,
        };
        once.keep(tx, (&person, number), &answer).await?;
        Ok(answer)
    }
}
