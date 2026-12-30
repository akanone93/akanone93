// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Preparing, signing and posting an adjustment (`OPS-060` to `OPS-067`).

use kit_contract::{Admitted, Declared, Principal, Wire};
use kit_db::{Cause, Context, RowId, Tx};
use kit_errors::GeneralError;
use kit_flow::{Boundary, Moment};
use kit_ids::{PartyId, StaffId};
use kit_money::Currency;

use crate::adjust_view::{Adjustment, AdjustmentLine, adjustment, shown};
use crate::books::{Account, journal};
use crate::entry::Entry;
use crate::fault::{DAMAGED, Fault};
use crate::module::OpsModule;
use crate::once::{Once, row};
use crate::peers::Peers;
use crate::queries::{
    AddAmount, AmountTries, EndAdjustment, ItemExists, NewAdjustment, ReadAdjustment, WindowSum,
};
use crate::view::{staff_of, uuid};
use crate::{
    EnterAmountRequest, EnterAmountResponse, OpsError, OpsSide, PrepareAdjustmentRequest,
    PrepareAdjustmentResponse, RejectAdjustmentRequest, RejectAdjustmentResponse,
    WithdrawAdjustmentRequest, WithdrawAdjustmentResponse, op,
};

const PREPARE: &str = "ops.PrepareAdjustment";
const REASONS: [&str; 6] = [
    "compensation",
    "correction",
    "difference",
    "write_off",
    "funding",
    "proof_repair",
];

fn invalid() -> Fault {
    Fault::Own(OpsError::AdjustmentInvalid)
}

/// The lines in their kept form, with their currency and the sum of the debit side.
fn checked(
    request: &PrepareAdjustmentRequest,
) -> Result<(Vec<AdjustmentLine>, Currency, i64), Fault> {
    let currency = request.lines.first().map(|l| l.amount.currency());
    let currency = currency.ok_or_else(invalid)?;
    let (mut debit, mut credit) = (0_i64, 0_i64);
    let mut lines = Vec::new();
    for line in &request.lines {
        let amount = line.amount.minor_units();
        let account = line.account_id.to_string();
        let twice = lines.iter().any(|l: &AdjustmentLine| l.account == account);
        if line.amount.currency() != currency || amount <= 0 || twice {
            return Err(invalid());
        }
        let side = line.side == OpsSide::Debit;
        let sum = if side { &mut debit } else { &mut credit };
        *sum = sum.checked_add(amount).ok_or_else(invalid)?;
        lines.push(AdjustmentLine {
            account,
            debit: side,
            amount,
        });
    }
    let evidence = request.evidence.len();
    let reason = REASONS.contains(&request.reason_code.as_str());
    if debit != credit || lines.len() > 20 || !(1..=20).contains(&evidence) || !reason {
        return Err(invalid());
    }
    Ok((lines, currency, debit))
}

/// Refuses a debit that the account does not cover (`OPS-064`).
pub(crate) fn covered(accounts: &[Account]) -> Result<(), Fault> {
    let short = |a: &Account| !a.may_overdraw && a.after < 0 && a.after < a.before;
    if accounts.iter().any(short) {
        return Err(Fault::Own(OpsError::AdjustmentFunds));
    }
    Ok(())
}

/// Every pair of a debited and a credited code is permitted (`OPS-061`).
fn permitted(lines: &[AdjustmentLine], accounts: &[Account], pairs: &[(String, String)]) -> bool {
    let side = |debit| {
        lines
            .iter()
            .zip(accounts)
            .filter(move |(line, _)| line.debit == debit)
            .map(|(_, account)| &account.code)
    };
    side(true).all(|from| side(false).all(|to| pairs.iter().any(|p| &p.0 == from && &p.1 == to)))
}

/// What a new adjustment is made of, besides the request.
#[derive(Clone)]
struct Draft {
    lines: Vec<AdjustmentLine>,
    currency: Currency,
    amount: i64,
    limit: i64,
    step: i64,
    parties: Vec<String>,
    before: Vec<i64>,
    after: Vec<i64>,
}

impl<P: Peers> OpsModule<P> {
    pub(crate) fn about(
        &self,
        principal: &Principal,
        action: &'static str,
        kept: &Adjustment,
    ) -> Entry {
        let party = kept.parties.first().and_then(|p| PartyId::parse(p).ok());
        let id = uuid(*kept.id.as_bytes()).map(|id| id.to_string());
        self.entry(principal, action, None)
            .party(party)
            .subject(&id.unwrap_or_default())
            .reason(&kept.reason)
    }

    /// The case, the other corrections and the accounts, as their owners see them now.
    async fn draft(
        &self,
        context: &mut Context,
        principal: &Principal,
        person: StaffId,
        request: &PrepareAdjustmentRequest,
    ) -> Result<Draft, Fault> {
        let (lines, currency, amount) = checked(request)?;
        let case = request.case_id.as_str();
        let item = case.to_owned();
        let queued = context
            .read_boxed(|rx| {
                let item = item.clone();
                Box::pin(async move { Ok::<_, Fault>(rx.optional::<ItemExists>((&item,)).await?) })
            })
            .await?;
        if queued.is_none() && !self.peers.case_exists(principal, case).await? {
            return Err(invalid());
        }
        let better = self
            .peers
            .better_correction(principal, case, &request.evidence);
        if better.await?.is_some() {
            return Err(Fault::Own(OpsError::UseOtherCorrection));
        }
        let accounts = self.peers.accounts(principal, currency, &lines).await?;
        if accounts.len() != lines.len() {
            return Err(DAMAGED);
        }
        covered(&accounts)?;
        let allowed = if request.reason_code.as_str() == "proof_repair" {
            self.peers
                .proof_difference(principal, &request.evidence)
                .await?
        } else {
            permitted(&lines, &accounts, &self.peers.adjustment_pairs())
        };
        if !allowed {
            return Err(invalid());
        }
        let mut parties: Vec<PartyId> = accounts.iter().filter_map(|a| a.party).collect();
        parties.sort_by_key(ToString::to_string);
        parties.dedup();
        let entry = self.entry(principal, PREPARE, None);
        for party in &parties {
            self.open_to(context, principal, person, *party, &entry)
                .await?;
        }
        Ok(Draft {
            currency,
            amount,
            // An unknown limit is below every amount.
            limit: self.peers.adjustment_limit(currency).unwrap_or(0).max(0),
            step: self.peers.money_step(currency).unwrap_or(0).max(0),
            parties: parties.iter().map(ToString::to_string).collect(),
            before: accounts.iter().map(|a| a.before).collect(),
            after: accounts.iter().map(|a| a.after).collect(),
            lines,
        })
    }

    pub(crate) async fn adjustment_prepare(
        &self,
        context: &mut Context,
        admitted: &Admitted<op::PrepareAdjustment>,
        request: PrepareAdjustmentRequest,
    ) -> Result<PrepareAdjustmentResponse, Fault> {
        let principal = admitted.principal();
        let person = staff_of(principal)?;
        let once = Once::of(&*self.peers, admitted, &request)?;
        if let Some(first) = self.kept_answer(context, PREPARE, &once).await? {
            return Ok(first);
        }
        let draft = self.draft(context, principal, person, &request).await?;
        let id = RowId::new(self.fresh());
        let text = uuid(*id.as_bytes())?.to_string();
        let (reason, case) = (request.reason_code.as_str(), request.case_id.as_str());
        let written = journal(&text, draft.currency, reason, case, &draft.lines);
        let hash = self.peers.digest(&written).to_vec();
        let preparer = person.to_string();
        let window = self.window(context, id, &preparer, case, &draft).await?;
        let class = if window > draft.step { 3 } else { 2 };
        let key = admitted.key().map(ToString::to_string).ok_or(DAMAGED)?;
        let change = self
            .peers
            .open_adjustment(principal, &written, class, &key)
            .await?
            .to_string();
        let life = i64::from(self.peers.change_life_seconds().clamp(3_600, 604_800));
        let evidence: Vec<String> = request.evidence.iter().map(ToString::to_string).collect();
        let entry = self
            .entry(principal, PREPARE, None)
            .subject(&text)
            .reason(reason);
        let boundary = Boundary::new("ops.AdjustmentPrepare", "store", Moment::BeforeChange);
        self.boundaries.step_boundary(boundary);
        context
            .transaction_boxed(Cause::operation(PREPARE), |tx| {
                let (once, draft, entry) = (once.clone(), draft.clone(), entry.clone());
                let (preparer, evidence) = (preparer.clone(), evidence.clone());
                let (change, hash) = (change.clone(), hash.clone());
                let (reason, case) = (reason.to_owned(), case.to_owned());
                Box::pin(async move {
                    if let Some(first) = once.answer(tx).await? {
                        return Ok(first);
                    }
                    let accounts: Vec<String> =
                        draft.lines.iter().map(|l| l.account.clone()).collect();
                    let debits: Vec<bool> = draft.lines.iter().map(|l| l.debit).collect();
                    let amounts: Vec<i64> = draft.lines.iter().map(|l| l.amount).collect();
                    let numbers: Vec<i64> =
                        [amounts, draft.before.clone(), draft.after.clone()].concat();
                    let bounds = [draft.limit, draft.step];
                    let values = (
                        id,
                        &*preparer,
                        &*reason,
                        &*case,
                        evidence.as_slice(),
                        draft.currency.code(),
                        draft.amount,
                        &bounds[..],
                        class,
                        accounts.as_slice(),
                        debits.as_slice(),
                        numbers.as_slice(),
                        draft.parties.as_slice(),
                        &*change,
                        &hash[..],
                        life,
                    );
                    tx.run::<NewAdjustment>(values).await?;
                    entry.write(tx).await?;
                    let kept = read(tx, id, &preparer).await?;
                    let answer = PrepareAdjustmentResponse {
                        adjustment: shown(&kept, principal)?,
                    };
                    once.keep(tx, Some(&answer.write().to_string())).await?;
                    Ok::<_, Fault>(answer)
                })
            })
            .await
    }

    /// The answer kept under the key; a key used for other content is refused.
    async fn kept_answer<A: Wire + Send>(
        &self,
        context: &mut Context,
        operation: &'static str,
        once: &Once,
    ) -> Result<Option<A>, Fault> {
        let boundary = Boundary::new("ops.KeptAnswer", "store", Moment::BeforeChange);
        self.boundaries.step_boundary(boundary);
        context
            .transaction_boxed(Cause::operation(operation), |tx| {
                let once = once.clone();
                Box::pin(async move { once.answer::<A>(tx).await })
            })
            .await
    }

    async fn window(
        &self,
        context: &mut Context,
        id: RowId,
        preparer: &str,
        case: &str,
        draft: &Draft,
    ) -> Result<i64, Fault> {
        let accounts: Vec<String> = draft.lines.iter().map(|l| l.account.clone()).collect();
        let (preparer, case) = (preparer.to_owned(), case.to_owned());
        let parties = draft.parties.clone();
        let (currency, amount) = (draft.currency.code(), draft.amount);
        let found = context
            .read_boxed(|rx| {
                let (preparer, case) = (preparer.clone(), case.clone());
                let (accounts, parties) = (accounts.clone(), parties.clone());
                Box::pin(async move {
                    let values = (
                        id,
                        currency,
                        amount,
                        &*preparer,
                        &*case,
                        accounts.as_slice(),
                        parties.as_slice(),
                    );
                    Ok::<_, Fault>(rx.optional::<WindowSum>(values).await?)
                })
            })
            .await?;
        found.map(|(sum,)| sum).ok_or(DAMAGED)
    }

    /// Ends an adjustment that nothing was posted for, in the transaction of the caller.
    async fn end<O: Declared>(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<O>,
        id: RowId,
        to: &'static str,
        action: &'static str,
    ) -> Result<Adjustment, Fault> {
        let principal = admitted.principal();
        let person = staff_of(principal)?.to_string();
        let kept = read(tx, id, &person).await?;
        let own = kept.preparer == person;
        if to == "withdrawn" && !own {
            return Err(Fault::General(GeneralError::NotAllowed));
        }
        if tx.run::<EndAdjustment>((id, to, &person)).await? != 1 {
            return Err(Fault::Own(OpsError::ProposalStale));
        }
        self.about(principal, action, &kept).write(tx).await?;
        self.peers
            .end_change(principal, &kept.change)
            .await
            .map_err(Fault::from)?;
        read(tx, id, &person).await
    }

    pub(crate) async fn adjustment_withdraw(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::WithdrawAdjustment>,
        request: WithdrawAdjustmentRequest,
    ) -> Result<WithdrawAdjustmentResponse, Fault> {
        let once = Once::of(&*self.peers, admitted, &request)?;
        if let Some(first) = once.answer(tx).await? {
            return Ok(first);
        }
        let id = row(&request.adjustment_id.to_string()).ok_or(DAMAGED)?;
        let action = "ops.WithdrawAdjustment";
        let kept = self.end(tx, admitted, id, "withdrawn", action).await?;
        let answer = WithdrawAdjustmentResponse {
            adjustment: shown(&kept, admitted.principal())?,
        };
        once.keep(tx, Some(&answer.write().to_string())).await?;
        Ok(answer)
    }

    pub(crate) async fn adjustment_reject(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::RejectAdjustment>,
        request: RejectAdjustmentRequest,
    ) -> Result<RejectAdjustmentResponse, Fault> {
        let once = Once::of(&*self.peers, admitted, &request)?;
        if let Some(first) = once.answer(tx).await? {
            return Ok(first);
        }
        let id = row(&request.adjustment_id.to_string()).ok_or(DAMAGED)?;
        let action = "ops.RejectAdjustment";
        let kept = self.end(tx, admitted, id, "rejected", action).await?;
        let answer = RejectAdjustmentResponse {
            adjustment: shown(&kept, admitted.principal())?,
        };
        once.keep(tx, Some(&answer.write().to_string())).await?;
        Ok(answer)
    }

    pub(crate) async fn adjustment_enter(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::EnterAmount>,
        request: EnterAmountRequest,
    ) -> Result<EnterAmountResponse, Fault> {
        let once = Once::of(&*self.peers, admitted, &request)?;
        if let Some(first) = once.answer(tx).await? {
            return Ok(first);
        }
        let principal = admitted.principal();
        let person = staff_of(principal)?.to_string();
        let id = row(&request.adjustment_id.to_string()).ok_or(DAMAGED)?;
        let kept = read(tx, id, &person).await?;
        if kept.preparer == person {
            return Err(Fault::Own(OpsError::OwnDecision));
        }
        let max = self.peers.amount_tries().clamp(1, 5);
        let max = i32::try_from(max).map_err(|_| DAMAGED)?;
        let values = (
            RowId::new(self.fresh()),
            id,
            &*person,
            request.amount.currency().code(),
            request.amount.minor_units(),
            max,
        );
        let gone = Fault::Own(OpsError::AmountNotConfirmed);
        let (equal,) = tx.optional::<AddAmount>(values).await?.ok_or(gone)?;
        let used = tx.optional::<AmountTries>((id, &person)).await?;
        let (used,) = used.ok_or(DAMAGED)?;
        let left = i64::from(max).saturating_sub(used).max(0);
        self.about(principal, "ops.EnterAmount", &kept)
            .write(tx)
            .await?;
        let answer = EnterAmountResponse {
            equal,
            tries_left: u64::try_from(left).map_err(|_| DAMAGED)?,
        };
        once.keep(tx, Some(&answer.write().to_string())).await?;
        Ok(answer)
    }
}

pub(crate) async fn read(tx: &mut Tx<'_>, id: RowId, person: &str) -> Result<Adjustment, Fault> {
    let found = tx.optional::<ReadAdjustment>((id, person)).await?;
    adjustment(found.ok_or(Fault::General(GeneralError::NotFound))?)
}
