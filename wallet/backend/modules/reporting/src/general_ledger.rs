// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The day export of the ledger for the general ledger (RPT-050 to RPT-052), and the
//! deliveries that staff see and repeat. A day that cannot be mapped whole and balanced is
//! blocked, alerted and tried again; a queued day is sent until it has its receipt.

use core::fmt::Write as _;
use std::collections::BTreeMap;

use aws_lc_rs::digest;
use kit_contract::{Admitted, Hash, Token};
use kit_db::{Cause, Context, Tx};
use kit_errors::GeneralError;
use kit_flow::{Boundary, Moment};
use kit_ids::BusinessDate;
use serde_json::{Value, json};

use crate::model::{Once, Seen, code, date, first, hex, instant, invalid, sha256};
use crate::queries as q;
use crate::{
    Alert, DayExport, Fault, GlMapping, ListDeliveriesRequest, ListDeliveriesResponse,
    RepeatDeliveryRequest, RepeatDeliveryResponse, ReportDelivery, ReportError, ReportEvent,
    ReportGlDelivered, ReportModule, Sent, op,
};

const LEDGER: &str = "general_ledger";
const WAREHOUSE: &str = "warehouse";

/// Debit and credit of each account of the general ledger per currency.
type Lines = BTreeMap<(String, String), (i64, i64)>;

/// A day that may be sent.
struct Mapped {
    version: i32,
    file: Vec<u8>,
    lines: Value,
    count: i32,
}

/// The control sum of the ledger's export (`LED-085`), computed again.
fn source_sum(day: BusinessDate, export: &DayExport) -> Vec<u8> {
    let mut parts = vec![format!("plux.ledger.export.v1|{day}")];
    parts.extend(export.totals.iter().map(|total| {
        let currency = total.debit.currency().code();
        let (debit, credit) = (total.debit.minor_units(), total.credit.minor_units());
        format!("{}|{currency}|{debit}|{credit}", total.account)
    }));
    let mut context = digest::Context::new(&digest::SHA256);
    for part in parts {
        let length = u64::try_from(part.len()).unwrap_or(u64::MAX);
        context.update(&length.to_be_bytes());
        context.update(part.as_bytes());
    }
    context.finish().as_ref().to_vec()
}

/// Debit and credit per currency; none where a sum does not fit.
fn per_currency<'a>(
    values: impl Iterator<Item = (&'a str, i64, i64)>,
) -> Option<BTreeMap<&'a str, (i64, i64)>> {
    let mut sums = BTreeMap::<&str, (i64, i64)>::new();
    for (currency, debit, credit) in values {
        let sum = sums.entry(currency).or_default();
        *sum = (sum.0.checked_add(debit)?, sum.1.checked_add(credit)?);
    }
    Some(sums)
}

fn fits(account: &str) -> bool {
    let allowed = |c: char| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-');
    (1..=64).contains(&account.len()) && account.chars().all(allowed)
}

/// The export in the accounts of the general ledger, or none: a code without a mapping, a
/// control sum that differs from what the ledger states, or sums that do not balance.
fn map(day: BusinessDate, export: &DayExport, mapping: &GlMapping) -> Option<Mapped> {
    if hex(&source_sum(day, export)) != export.control_sum {
        return None;
    }
    let mut lines = Lines::new();
    for total in &export.totals {
        let account = mapping.accounts.get(&total.account).filter(|a| fits(a))?;
        let (debit, credit) = (total.debit.minor_units(), total.credit.minor_units());
        if total.debit.currency() != total.credit.currency() || debit < 0 || credit < 0 {
            return None;
        }
        let currency = total.debit.currency().code().to_owned();
        let sum = lines.entry((account.clone(), currency)).or_default();
        *sum = (sum.0.checked_add(debit)?, sum.1.checked_add(credit)?);
    }
    let source = per_currency(export.totals.iter().map(|t| {
        let currency = t.debit.currency().code();
        (currency, t.debit.minor_units(), t.credit.minor_units())
    }))?;
    let mapped = per_currency(lines.iter().map(|(key, sum)| (&*key.1, sum.0, sum.1)))?;
    if source != mapped || mapped.values().any(|(debit, credit)| debit != credit) {
        return None;
    }
    let version = i32::try_from(mapping.version).ok().filter(|v| *v > 0)?;
    let mut file = format!("plux.gl.v1|{day}|{version}\n");
    for ((account, currency), (debit, credit)) in &lines {
        // Writing into a text cannot fail.
        let _ = writeln!(file, "{account}|{currency}|{debit}|{credit}");
    }
    let rows = lines.iter().map(|((account, currency), (debit, credit))| {
        json!({"account": account, "currency": currency, "debit": debit, "credit": credit})
    });
    Some(Mapped {
        version,
        file: file.into_bytes(),
        lines: Value::Array(rows.collect()),
        count: i32::try_from(lines.len()).ok()?,
    })
}

/// One day of one receiver as an answer shows it.
fn delivery(
    day: &str,
    target: &str,
    state: &str,
    sum: &str,
    receipt: Option<String>,
) -> Result<ReportDelivery, Fault> {
    Ok(ReportDelivery {
        business_date: date(day)?,
        target: code(target)?,
        state: code(state)?,
        control_sum: Hash::parse(sum).map_err(|_| Fault::Damaged("hash"))?,
        receipt_ref: receipt
            .map(|text| Token::parse(&text).map_err(|_| Fault::Damaged("receipt")))
            .transpose()?,
    })
}

impl ReportModule {
    /// Maps every closed day that has no delivery yet and every blocked one, then sends what
    /// is queued. Without a gap: the days follow the last one that has a row.
    pub(crate) async fn general_ledger(&self, context: &mut Context) -> Result<(), Fault> {
        let (last, blocked) = context
            .read_boxed::<_, Fault, _>(|rx| {
                Box::pin(async move {
                    let last = rx.optional::<q::LastGlDay>(()).await?;
                    Ok((last, rx.all::<q::BlockedGl>(()).await?))
                })
            })
            .await?;
        let last = last.and_then(|(day,)| day);
        let last = last.as_deref().map(date).transpose()?;
        let mut days: Vec<BusinessDate> = (blocked.iter())
            .map(|(day,)| date(day))
            .collect::<Result<_, _>>()?;
        days.extend(self.outside.books.closed_after(last).await?);
        // A day that cannot be read now does not hold back what is queued already.
        let mapped = self.map_days(context, days).await;
        let sent = self.send_days(context).await;
        let told = self.alert_blocked(context).await;
        mapped.and(sent).and(told)
    }

    async fn map_days(&self, context: &mut Context, days: Vec<BusinessDate>) -> Result<(), Fault> {
        for day in days {
            self.map_day(context, day).await?;
        }
        Ok(())
    }

    async fn map_day(&self, context: &mut Context, day: BusinessDate) -> Result<(), Fault> {
        let export = self.outside.books.day_export(day).await?;
        let settings = self.settings();
        let mapped = settings.gl_mapping.as_ref();
        let mapped = mapped.and_then(|mapping| map(day, &export, mapping));
        let sum = source_sum(day, &export);
        let day = day.to_string();
        context
            .transaction_boxed::<_, Fault, _>(Cause::operation("report.MapDay"), |tx| {
                let (day, sum) = (day.clone(), sum.clone());
                let mapped = &mapped;
                Box::pin(async move { store_day(tx, &day, &sum, mapped.as_ref()).await })
            })
            .await
    }

    async fn alert_blocked(&self, context: &mut Context) -> Result<(), Fault> {
        let days = context
            .read_boxed::<_, Fault, _>(|rx| {
                Box::pin(async move { Ok(rx.all::<q::UnalertedGl>(()).await?) })
            })
            .await?;
        for (day,) in days {
            let alert = Alert::GlRefused(date(&day)?);
            self.outside.alerts.raise(alert).await?;
            context
                .transaction_boxed::<_, Fault, _>(Cause::operation("report.MapDay"), |tx| {
                    let day = day.clone();
                    Box::pin(async move {
                        tx.run::<q::GlAlerted>((&day,)).await?;
                        Ok(())
                    })
                })
                .await?;
        }
        Ok(())
    }

    async fn send_days(&self, context: &mut Context) -> Result<(), Fault> {
        let mut after: Option<String> = None;
        loop {
            let from = after.clone();
            let rows = context
                .read_boxed::<_, Fault, _>(|rx| {
                    let from = from.clone();
                    Box::pin(async move { Ok(rx.all::<q::DueGl>((from.as_deref(),)).await?) })
                })
                .await?;
            for (day, sum, file, alerted, first_try) in &rows {
                after = Some(day.clone());
                self.send_day(context, day, sum, file, (*alerted, *first_try))
                    .await?;
            }
            if rows.len() < 100 {
                return Ok(());
            }
        }
    }

    async fn send_day(
        &self,
        context: &mut Context,
        day: &str,
        sum: &str,
        file: &[u8],
        (alerted, first_try): (bool, Option<i64>),
    ) -> Result<(), Fault> {
        // Only the stored bytes of the stated sum leave.
        if hex(&sha256(file)) != sum {
            return Err(Fault::Damaged("file"));
        }
        // The same day and file give the same reference, so a repeat has no second effect.
        let reference = format!("gl.{day}.{}", sum.get(..32).unwrap_or_default());
        let way = &self.outside.general_ledger;
        let boundary = Boundary::new("report.SendDay", "send", Moment::BeforeSending);
        self.boundaries.step_boundary(boundary);
        let sent = way.send(&reference, LEDGER, file).await.checked();
        if let Sent::Receipt(receipt) = sent {
            let business_date = date(day)?;
            let control_sum = Hash::parse(sum).map_err(|_| Fault::Damaged("hash"))?;
            return context
                .transaction_boxed::<_, Fault, _>(Cause::operation("report.GlSent"), |tx| {
                    let (receipt, day, control_sum) =
                        (receipt.clone(), day.to_owned(), control_sum.clone());
                    Box::pin(async move {
                        if tx.run::<q::GlSent>((&day, &receipt)).await? == 1 {
                            let event = ReportEvent::GlDelivered(ReportGlDelivered {
                                business_date,
                                control_sum,
                            });
                            kit_events::write(tx, &day, &event).await?;
                        }
                        Ok(())
                    })
                })
                .await;
        }
        let late = !alerted && self.waited(first_try);
        if late {
            let alert = Alert::GlNoReceipt(date(day)?);
            self.outside.alerts.raise(alert).await?;
        }
        let now = self.now();
        context
            .transaction_boxed::<_, Fault, _>(Cause::operation("report.GlTried"), |tx| {
                let day = day.to_owned();
                Box::pin(async move {
                    tx.run::<q::GlTried>((&day, now, late)).await?;
                    Ok(())
                })
            })
            .await
    }

    /// Whether `report.sendAlertAfter` has passed since the first try.
    pub(crate) fn waited(&self, first_try: Option<i64>) -> bool {
        first_try.is_some_and(|first| self.now().saturating_sub(first) >= self.alert_after_millis())
    }

    pub(crate) async fn repeat(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::RepeatDelivery>,
        request: RepeatDeliveryRequest,
    ) -> Result<RepeatDeliveryResponse, Fault> {
        let once = Once::of(admitted, &request, 0)?;
        if let Seen::Before(answer) = once.take(tx).await? {
            return first(answer);
        }
        let day = request.business_date.to_string();
        let target = request.target.as_str();
        let delivery = match target {
            LEDGER => {
                tx.run::<q::RepeatGl>((&day,)).await?;
                let found = tx.optional::<q::GetGl>((&day,)).await?;
                let (state, sum, receipt) = found.ok_or(GeneralError::NotFound)?;
                if state == "blocked" {
                    return Err(ReportError::GlMappingIncomplete.into());
                }
                delivery(&day, target, &state, &sum, receipt)?
            }
            WAREHOUSE => {
                tx.run::<q::RepeatWarehouse>((&day,)).await?;
                let found = tx.optional::<q::WarehouseDay>((&day,)).await?;
                let (state, sum) = found.ok_or(GeneralError::NotFound)?;
                delivery(&day, target, &state, &sum, None)?
            }
            _ => return Err(invalid("target")),
        };
        let answer = RepeatDeliveryResponse { delivery };
        once.keep(tx, &answer).await?;
        Ok(answer)
    }

    pub(crate) async fn deliveries(
        &self,
        context: &mut Context,
        request: ListDeliveriesRequest,
    ) -> Result<ListDeliveriesResponse, Fault> {
        let size = request.page_size.unwrap_or(20);
        if !(1..=100).contains(&size) {
            return Err(invalid("page_size"));
        }
        let after = request.page_token.as_ref().map(|token| {
            let (day, target) = token
                .as_str()
                .split_once('.')
                .ok_or(invalid("page_token"))?;
            let known = matches!(target, LEDGER | WAREHOUSE);
            if date(day).is_err() || !known {
                return Err(invalid("page_token"));
            }
            Ok((day.to_owned(), target.to_owned()))
        });
        let after = after.transpose()?;
        let limit = i64::from(size).saturating_add(1);
        let rows = context
            .read_boxed::<_, Fault, _>(|rx| {
                let after = after.clone();
                Box::pin(async move {
                    let (day, target) = after.unzip();
                    let params = (day.as_deref(), target.as_deref(), limit);
                    Ok(rx.all::<q::ListDeliveries>(params).await?)
                })
            })
            .await?;
        let size = usize::try_from(size).unwrap_or(usize::MAX);
        let next = (rows.len() > size)
            .then(|| rows.get(size.saturating_sub(1)))
            .flatten()
            .map(|row| Token::parse(&format!("{}.{}", row.0, row.1)))
            .transpose()
            .map_err(|_| Fault::Damaged("token"))?;
        let deliveries = (rows.into_iter().take(size))
            .map(|(day, target, state, sum, receipt)| {
                delivery(&day, &target, &state, &sum, receipt)
            })
            .collect::<Result<_, _>>()?;
        Ok(ListDeliveriesResponse {
            deliveries,
            next_page_token: next,
            as_of: instant(self.now())?,
        })
    }
}

async fn store_day(
    tx: &mut Tx<'_>,
    day: &str,
    source: &Vec<u8>,
    mapped: Option<&Mapped>,
) -> Result<(), Fault> {
    let state = if mapped.is_some() {
        "queued"
    } else {
        "blocked"
    };
    let version = mapped.map(|m| m.version);
    let file = mapped.map(|m| m.file.clone());
    let count = mapped.map(|m| m.count);
    let params = (day, state, source, version, file, count);
    // Nothing is written where another instance has queued the day.
    if tx.run::<q::PutGl>(params).await? == 1
        && let Some(mapped) = mapped
    {
        let lines = mapped.lines.to_string();
        tx.run::<q::PutGlLines>((day, &lines)).await?;
    }
    Ok(())
}
