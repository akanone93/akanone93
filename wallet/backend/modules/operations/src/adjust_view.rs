// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! How an adjustment is read and shown. A person who may sign sees no amount, line or
//! balance until the own entry of the amount was equal (`OPS-069`).

use kit_contract::{Code, Hash, Principal, UuidText};
use kit_db::{Context, RowId};
use kit_errors::GeneralError;
use kit_ids::{MovementId, StaffChangeId};
use kit_money::{Currency, Money};

use crate::fault::{DAMAGED, Fault};
use crate::module::OpsModule;
use crate::once::row;
use crate::peers::Peers;
use crate::queries::{ListAdjustmentRows, ReadAdjustment};
use crate::view::{staff_of, uuid};
use crate::{
    GetAdjustmentRequest, GetAdjustmentResponse, ListAdjustmentsRequest, ListAdjustmentsResponse,
    OpsAdjustment, OpsAdjustmentState, OpsBalance, OpsLine, OpsSide,
};
use kit_contract::{Admitted, Token};

const PAGE: usize = 50;
/// The rights that let a person sign.
pub(crate) const SIGNS: [&str; 2] = [
    "wallet.ops.adjust.approve",
    "wallet.ops.adjust.approve_high",
];

/// One line of a journal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdjustmentLine {
    /// The ledger account.
    pub account: String,
    /// Debit; else credit.
    pub debit: bool,
    /// In minor units, above zero.
    pub amount: i64,
}

pub(crate) type Stored = (
    RowId,
    String,
    String,
    String,
    String,
    i64,
    Vec<String>,
    Vec<bool>,
    // The amounts of the lines, then the balances before, then those after.
    Vec<i64>,
    Vec<String>,
    String,
    Vec<u8>,
    String,
    Option<String>,
    Option<String>,
    bool,
);

/// An adjustment as it is kept.
#[derive(Clone)]
pub(crate) struct Adjustment {
    pub(crate) id: RowId,
    pub(crate) preparer: String,
    pub(crate) reason: String,
    pub(crate) case: String,
    pub(crate) currency: Currency,
    pub(crate) amount: i64,
    pub(crate) lines: Vec<AdjustmentLine>,
    before: Vec<i64>,
    after: Vec<i64>,
    pub(crate) parties: Vec<String>,
    pub(crate) change: String,
    pub(crate) hash: Vec<u8>,
    pub(crate) state: String,
    pub(crate) first: Option<String>,
    movement: Option<String>,
    /// Whether the person who reads has entered the same amount.
    pub(crate) entered: bool,
}

pub(crate) fn adjustment(stored: Stored) -> Result<Adjustment, Fault> {
    let (id, preparer, reason, case, currency, amount, accounts, debits, numbers, parties) = (
        stored.0, stored.1, stored.2, stored.3, stored.4, stored.5, stored.6, stored.7, stored.8,
        stored.9,
    );
    let (change, hash, state, first) = (stored.10, stored.11, stored.12, stored.13);
    let (movement, entered) = (stored.14, stored.15);
    let count = accounts.len();
    if count == 0 || numbers.len() != count.saturating_mul(3) {
        return Err(DAMAGED);
    }
    let mut parts = numbers.chunks(count);
    let mut part = || parts.next().map(<[i64]>::to_vec).ok_or(DAMAGED);
    let (amounts, before, after) = (part()?, part()?, part()?);
    let lines = accounts
        .into_iter()
        .zip(debits)
        .zip(amounts)
        .map(|((account, debit), amount)| AdjustmentLine {
            account,
            debit,
            amount,
        })
        .collect();
    Ok(Adjustment {
        id,
        preparer,
        reason,
        case,
        currency: Currency::parse(&currency).map_err(|_| DAMAGED)?,
        amount,
        lines,
        before,
        after,
        parties,
        change,
        hash,
        state,
        first,
        movement,
        entered,
    })
}

fn state_of(word: &str) -> Result<OpsAdjustmentState, Fault> {
    use OpsAdjustmentState as State;
    Ok(match word {
        "prepared" => State::Prepared,
        "second_approved" => State::SecondApproved,
        "approved" => State::Approved,
        "posted" => State::Posted,
        "failed" => State::Failed,
        "rejected" => State::Rejected,
        "expired" => State::Expired,
        "withdrawn" => State::Withdrawn,
        _ => return Err(DAMAGED),
    })
}

fn hex(bytes: &[u8]) -> String {
    bytes
        .iter()
        .flat_map(|byte| [byte >> 4, byte & 15])
        .filter_map(|half| char::from_digit(u32::from(half), 16))
        .collect()
}

/// The adjustment as this person may see it.
pub(crate) fn shown(kept: &Adjustment, principal: &Principal) -> Result<OpsAdjustment, Fault> {
    let person = staff_of(principal)?.to_string();
    let signs = principal
        .evidence()
        .signed()
        .is_some_and(|s| SIGNS.iter().any(|right| s.holds(right)));
    let hidden = signs && person != kept.preparer && !kept.entered;
    let money = |minor| Money::new(kept.currency, minor);
    let mut lines = Vec::new();
    let mut balances = Vec::new();
    if !hidden {
        let values = kept.lines.iter().zip(&kept.before).zip(&kept.after);
        for ((line, before), after) in values {
            let account_id = UuidText::parse(&line.account).map_err(|_| DAMAGED)?;
            lines.push(OpsLine {
                account_id: account_id.clone(),
                side: if line.debit {
                    OpsSide::Debit
                } else {
                    OpsSide::Credit
                },
                amount: money(line.amount),
            });
            balances.push(OpsBalance {
                account_id,
                before: money(*before),
                after: money(*after),
            });
        }
    }
    Ok(OpsAdjustment {
        adjustment_id: uuid(*kept.id.as_bytes())?,
        lines,
        amount: (!hidden).then(|| money(kept.amount)),
        reason_code: Code::parse(&kept.reason).map_err(|_| DAMAGED)?,
        state: state_of(&kept.state)?,
        case_id: Code::parse(&kept.case).map_err(|_| DAMAGED)?,
        change_id: Some(StaffChangeId::parse(&kept.change).map_err(|_| DAMAGED)?),
        movement_id: kept
            .movement
            .as_deref()
            .map(|m| MovementId::parse(m).map_err(|_| DAMAGED))
            .transpose()?,
        preview_hash: (!hidden)
            .then(|| Hash::parse(&hex(&kept.hash)).map_err(|_| DAMAGED))
            .transpose()?,
        balances,
    })
}

impl<P: Peers> OpsModule<P> {
    /// The adjustment, with whether this person has entered its amount.
    pub(crate) async fn adjustment_of(
        &self,
        context: &mut Context,
        id: RowId,
        person: &str,
    ) -> Result<Adjustment, Fault> {
        let person = person.to_owned();
        let found = context
            .read_boxed(|rx| {
                let person = person.clone();
                Box::pin(async move {
                    Ok::<_, Fault>(rx.optional::<ReadAdjustment>((id, &person)).await?)
                })
            })
            .await?;
        adjustment(found.ok_or(Fault::General(GeneralError::NotFound))?)
    }

    pub(crate) async fn adjustment_get(
        &self,
        context: &mut Context,
        admitted: &Admitted<crate::op::GetAdjustment>,
        request: GetAdjustmentRequest,
    ) -> Result<GetAdjustmentResponse, Fault> {
        let principal = admitted.principal();
        let person = staff_of(principal)?.to_string();
        let id = row(&request.adjustment_id.to_string()).ok_or(DAMAGED)?;
        let kept = self.adjustment_of(context, id, &person).await?;
        Ok(GetAdjustmentResponse {
            adjustment: shown(&kept, principal)?,
        })
    }

    pub(crate) async fn adjustment_list(
        &self,
        context: &mut Context,
        admitted: &Admitted<crate::op::ListAdjustments>,
        request: ListAdjustmentsRequest,
    ) -> Result<ListAdjustmentsResponse, Fault> {
        let principal = admitted.principal();
        let person = staff_of(principal)?.to_string();
        let state = request.state.map(|wanted| {
            use OpsAdjustmentState as State;
            match wanted {
                State::Prepared => "prepared",
                State::SecondApproved => "second_approved",
                State::Approved => "approved",
                State::Posted => "posted",
                State::Failed => "failed",
                State::Rejected => "rejected",
                State::Expired => "expired",
                State::Withdrawn => "withdrawn",
            }
        });
        let invalid = Fault::General(GeneralError::InvalidRequest { field: "cursor" });
        let after = match &request.cursor {
            Some(cursor) => row(cursor.as_str()).ok_or(invalid)?,
            None => RowId::new([0; 16]),
        };
        let rows = context
            .read_boxed(|rx| {
                let person = person.clone();
                Box::pin(async move {
                    let values = (&*person, state, after);
                    Ok::<_, Fault>(rx.all::<ListAdjustmentRows>(values).await?)
                })
            })
            .await?;
        let more = rows.len() > PAGE;
        let mut adjustments = Vec::new();
        let mut last = None;
        for stored in rows.into_iter().take(PAGE) {
            let kept = adjustment(stored)?;
            last = Some(kept.id);
            adjustments.push(shown(&kept, principal)?);
        }
        let next_cursor = match last.filter(|_| more) {
            Some(id) => {
                let text = uuid(*id.as_bytes())?.to_string();
                Some(Token::parse(&text).map_err(|_| DAMAGED)?)
            }
            None => None,
        };
        Ok(ListAdjustmentsResponse {
            adjustments,
            next_cursor,
        })
    }
}

/// One adjustment of the daily report (`OPS-068`): persons, reason, amount and state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReportRow {
    /// The adjustment.
    pub id: UuidText,
    /// Its state now.
    pub state: String,
    /// Why.
    pub reason: String,
    /// The sum of the debit side.
    pub amount: Money,
    /// Who prepared, signed and ended it, in this order, where there was one.
    pub persons: Vec<String>,
}

impl<P: Peers> OpsModule<P> {
    /// The adjustments prepared or ended in the 24 hours from `from`, for the finance
    /// controller and the auditor. A longer list is cut at 1,000.
    ///
    /// # Errors
    /// The database did not answer.
    pub async fn adjustment_report(
        &self,
        context: &mut Context,
        from: kit_ids::Instant,
    ) -> Result<Vec<ReportRow>, kit_contract::Refusal<crate::OpsError>> {
        let millis = from.unix_millis();
        let rows = context
            .read_boxed(|rx| {
                Box::pin(async move {
                    Ok::<_, Fault>(
                        rx.all::<crate::queries::AdjustmentReport>((millis,))
                            .await?,
                    )
                })
            })
            .await
            .map_err(crate::fault::refusal)?;
        rows.into_iter()
            .map(|(id, state, reason, currency, amount, persons)| {
                let currency = Currency::parse(&currency).map_err(|_| DAMAGED)?;
                Ok(ReportRow {
                    id: uuid(*id.as_bytes())?,
                    state,
                    reason,
                    amount: Money::new(currency, amount),
                    persons,
                })
            })
            .collect::<Result<_, Fault>>()
            .map_err(crate::fault::refusal)
    }
}
