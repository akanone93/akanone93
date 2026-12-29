// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What a customer does about direct debits (PMT-080, PMT-083, PMT-084).

use kit_contract::{Admitted, Declared, Strength, Wire};
use kit_db::{Cause, Context, Digest, Tx};
use kit_errors::GeneralError;
use kit_flow::{Boundary, Moment};
use kit_ids::MandateId;
use kit_money::{Currency, Money};
use serde_json::{Value, json};

use crate::fault::{Fault, invalid, not_found};
use crate::module::{PaymentModule, customer};
use crate::once::{Once, answer};
use crate::ports::{DebitTerms, Outside};
use crate::queries::{
    ApprovalUsed, DebitClaim, DebitMode, DebitPage, DebitPartyOf, EndMandateRow, PayeeAllow,
    PayeeBlock, PayeeKnown, PayeeOfMandate, PayeePage, PayeeReopen, PutMode, UseDebitApproval,
};
use crate::records::row;
use crate::{
    AllowDebitsRequest, AllowDebitsResponse, AnswerDebitMandateRequest, AnswerDebitMandateResponse,
    BlockDebitsRequest, BlockDebitsResponse, ListDebitsRequest, ListDebitsResponse,
    PaymentDebitMode, PaymentError, ReclaimDebitRequest, ReclaimDebitResponse, op,
};

const MANDATE: &str = "payment.AnswerDebitMandate";
const RECLAIM: &str = "payment.ReclaimDebit";

/// A member of a stored row; null where there is none.
pub(crate) fn of<'a>(value: &'a Value, name: &str) -> &'a Value {
    value.get(name).unwrap_or(&Value::Null)
}

pub(crate) fn parsed(text: &str) -> Result<Value, Fault> {
    serde_json::from_str(text).map_err(|_| Fault::Damaged("debit"))
}

pub(crate) fn field<'a>(value: &'a Value, name: &str) -> Result<&'a str, Fault> {
    of(value, name).as_str().ok_or(Fault::Damaged("debit"))
}

pub(crate) fn sum(value: &Value, name: &str) -> Result<Money, Fault> {
    let currency = Currency::parse(field(value, "currency")?);
    let currency = currency.map_err(|_| Fault::Damaged("currency"))?;
    let minor = of(value, name).as_i64().ok_or(Fault::Damaged("amount"))?;
    Ok(Money::new(currency, minor))
}

fn hash(hex: &str) -> Result<Digest, Fault> {
    let mut bytes = [0_u8; 32];
    for (at, byte) in bytes.iter_mut().enumerate() {
        let from = at.saturating_mul(2);
        let pair = hex.get(from..from.saturating_add(2));
        *byte = pair
            .and_then(|p| u8::from_str_radix(p, 16).ok())
            .ok_or(invalid("payee_id"))?;
    }
    Ok(Digest::new(bytes))
}

/// The approval of this act that the call carries.
fn approved<O: Declared>(admitted: &Admitted<O>, act: &str) -> Result<String, Fault> {
    let approval = admitted.evidence().approval();
    let approval =
        approval.filter(|a| a.strength() >= Strength::Approve && a.act().as_str() == act);
    let approval = approval.ok_or(Fault::General(GeneralError::ApprovalRequired))?;
    Ok(approval.id().to_string())
}

fn payee_value(payee: &Value, name: &str, state: &str, mandate: Option<&str>) -> Value {
    let state = format!("PAYMENT_DEBIT_PAYEE_STATE_{}", state.to_uppercase());
    let mut value = json!({ "payeeId": of(payee, "id"), "name": name, "state": state });
    if let (Some(object), Some(mandate)) = (value.as_object_mut(), mandate) {
        object.insert("mandateId".to_owned(), json!(mandate));
    }
    value
}

fn debit_value(id: &Value, debit: &Value, name: &str) -> Result<Value, Fault> {
    let state = format!(
        "PAYMENT_DEBIT_STATE_{}",
        field(debit, "state")?.to_uppercase()
    );
    // The last day to take it back stands only while it can still be taken back.
    let mut value = json!({
        "debitId": id, "payeeName": name, "amount": sum(debit, "amount")?.write(),
        "day": of(debit, "day"), "state": state,
    });
    if let Some(object) = value
        .as_object_mut()
        .filter(|_| of(debit, "state") == "executed" && !of(debit, "until").is_null())
    {
        object.insert("reclaimUntil".to_owned(), of(debit, "until").clone());
    }
    Ok(value)
}

async fn mode_of(tx: &mut Tx<'_>, party: &str) -> Result<String, Fault> {
    let mode = tx.optional::<DebitMode>((party,)).await?;
    Ok(mode.map_or_else(|| "all".to_owned(), |(m,)| m))
}

const fn word(mode: PaymentDebitMode) -> (&'static str, u8) {
    match mode {
        PaymentDebitMode::All => ("all", 1),
        PaymentDebitMode::NamedOnly => ("named_only", 2),
        PaymentDebitMode::Off => ("off", 3),
    }
}

fn rank(mode: &str) -> u8 {
    match mode {
        "all" => 1,
        "named_only" => 2,
        _ => 3,
    }
}

fn mode_answer(mode: &str) -> Value {
    json!({ "mode": format!("PAYMENT_DEBIT_MODE_{}", mode.to_uppercase()) })
}

fn typed<A: Wire>(value: Value) -> Result<A, Fault> {
    A::accept(value).map_err(|_| Fault::Damaged("answer"))
}

/// Allows the payee under its confirmed mandate; a mandate that cannot be stored is ended.
async fn allowed_with(
    ctx: &mut Context,
    party: &str,
    mandate: &str,
    approval: &str,
) -> Result<bool, Fault> {
    let found = ctx
        .read_boxed(|rx| Box::pin(rx.optional::<PayeeOfMandate>((party, mandate))))
        .await?;
    let Some((text,)) = found else {
        return Ok(false);
    };
    let payee = parsed(&text)?;
    Ok(field(&payee, "state")? == "allowed" && of(&payee, "approval").as_str() == Some(approval))
}

async fn store_confirmed(
    boundaries: &kit_flow::Boundaries,
    ctx: &mut Context,
    party: &str,
    mandate: &str,
    id: &str,
) -> Result<(), Fault> {
    boundaries.step_boundary(Boundary::new(
        MANDATE,
        "store_confirmed",
        Moment::BeforeChange,
    ));
    let stored = ctx
        .transaction_boxed(Cause::operation(MANDATE), |tx| {
            Box::pin(async move {
                tx.run::<UseDebitApproval>((id,)).await?;
                if tx.run::<PayeeAllow>((party, mandate, id)).await? == 1 {
                    return Ok::<_, Fault>(true);
                }
                // A twin of this request may have allowed it: then the mandate stays.
                let now = tx.optional::<PayeeOfMandate>((party, mandate)).await?;
                Ok(match now {
                    Some((text,)) => field(&parsed(&text)?, "state")? == "allowed",
                    None => false,
                })
            })
        })
        .await;
    if matches!(stored, Ok(true)) {
        return Ok(());
    }
    // Blocked in the meantime: the mandate is ended.
    boundaries.step_boundary(Boundary::new(
        MANDATE,
        "store_confirmed",
        Moment::BeforeChange,
    ));
    ctx.transaction_boxed(Cause::operation(MANDATE), |tx| {
        Box::pin(async move { Ok::<_, Fault>(tx.run::<EndMandateRow>((mandate,)).await?) })
    })
    .await?;
    stored.and(Err(Fault::General(GeneralError::ApprovalRequired)))
}

impl<O: Outside> PaymentModule<O> {
    pub(crate) async fn payee_name(&self, reference: &str) -> Result<String, Fault> {
        let names = self.outside.notes(&[reference]).await;
        let name = names.ok().and_then(|n| n.into_iter().next().flatten());
        name.ok_or(Fault::General(GeneralError::DependencyUnavailable {
            after: core::time::Duration::from_secs(5),
        }))
    }

    pub(crate) async fn debits_of(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::ListDebits>,
        request: ListDebitsRequest,
    ) -> Result<ListDebitsResponse, Fault> {
        let party = crate::history::party_of(admitted, request.party_id.as_ref())?;
        let size = request.page_size.unwrap_or(20).clamp(1, 100);
        let after = request.page_token.as_ref().map(|t| row(t.as_str()));
        let after = after.transpose().map_err(|_| invalid("page_token"))?;
        let party = party.as_str();
        let limit = i64::from(size).saturating_add(1);
        let (mode, known, debits) = ctx
            .read_boxed(|rx| {
                Box::pin(async move {
                    let mode = rx.optional::<DebitMode>((party,)).await?;
                    let known = rx.all::<PayeePage>((party,)).await?;
                    let debits = rx.all::<DebitPage>((party, after, limit)).await?;
                    Ok::<_, Fault>((mode, known, debits))
                })
            })
            .await?;
        let mut listed = Vec::new();
        for (text,) in known {
            let payee = parsed(&text)?;
            let name = self.payee_name(field(&payee, "nameRef")?).await?;
            let state = field(&payee, "state")?;
            listed.push(payee_value(
                &payee,
                &name,
                state,
                of(&payee, "mandate").as_str().filter(|_| state == "asked"),
            ));
        }
        let size = usize::try_from(size).map_err(|_| invalid("page_size"))?;
        let further = debits.len() > size;
        let mut all = Vec::new();
        for (text,) in debits.into_iter().take(size) {
            let debit = parsed(&text)?;
            let name = self.payee_name(field(&debit, "nameRef")?).await?;
            all.push(debit_value(of(&debit, "id"), &debit, &name)?);
        }
        let mode = mode.map_or_else(|| "all".to_owned(), |(m,)| m);
        let mut value = mode_answer(&mode);
        let last = all
            .last()
            .filter(|_| further)
            .map(|d| of(d, "debitId").clone());
        if let Some(object) = value.as_object_mut() {
            object.insert("payees".to_owned(), json!(listed));
            object.insert("debits".to_owned(), json!(all));
            if let Some(last) = last {
                object.insert("nextPageToken".to_owned(), last);
            }
        }
        typed(value)
    }

    pub(crate) async fn answer_mandate(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::AnswerDebitMandate>,
        request: AnswerDebitMandateRequest,
    ) -> Result<AnswerDebitMandateResponse, Fault> {
        let party = customer(admitted)?;
        let mandate = request.mandate_id.to_string();
        let (held_party, held_mandate) = (party.as_str(), mandate.as_str());
        let found = ctx
            .read_boxed(|rx| {
                Box::pin(async move {
                    let params = (held_party, held_mandate);
                    Ok::<_, Fault>(rx.optional::<PayeeOfMandate>(params).await?)
                })
            })
            .await?;
        let payee = parsed(&found.ok_or_else(not_found)?.0)?;
        let name = self.payee_name(field(&payee, "nameRef")?).await?;
        if request.accept {
            approved(admitted, "mandate")?;
        }
        let once = Once::of(&self.keys, admitted, &request)?;
        if let Some(first) = self.begin(ctx, &once, MANDATE).await? {
            return answer(&first);
        }
        let state = if request.accept {
            self.confirm(ctx, admitted, &payee, (&party, &mandate))
                .await?;
            "allowed"
        } else {
            let id = hash(field(&payee, "id")?)?;
            let party = party.as_str();
            self.boundaries.step_boundary(Boundary::new(
                MANDATE,
                "answer_mandate",
                Moment::BeforeChange,
            ));
            ctx.transaction_boxed(Cause::operation(MANDATE), |tx| {
                Box::pin(async move { Ok::<_, Fault>(tx.run::<PayeeBlock>((party, id)).await?) })
            })
            .await?;
            "blocked"
        };
        let payee = payee_value(&payee, &name, state, None);
        let response = typed(json!({ "payee": payee }))?;
        self.keep_answer(ctx, &once, MANDATE, &response).await?;
        Ok(response)
    }

    /// Accepting needs the approval of exactly this mandate (PMT-080).
    async fn confirm(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::AnswerDebitMandate>,
        payee: &Value,
        (party, mandate): (&str, &str),
    ) -> Result<(), Fault> {
        let approval = approved(admitted, "mandate")?;
        let state = field(payee, "state")?;
        if state == "allowed" && of(payee, "approval").as_str() == Some(&approval) {
            return Ok(());
        }
        let id = approval.as_str();
        let used = ctx
            .read_boxed(|rx| Box::pin(rx.optional::<ApprovalUsed>((id,))))
            .await?;
        if state != "asked" || used.is_none_or(|(used,)| used) {
            // A twin of this request may have allowed it since the payee was read.
            if allowed_with(ctx, party, mandate, id).await? {
                return Ok(());
            }
            return Err(Fault::General(GeneralError::ApprovalRequired));
        }
        let terms = DebitTerms {
            mandate_id: mandate.to_owned(),
            party_id: party.to_owned(),
            payee_name_ref: field(payee, "nameRef")?.to_owned(),
            most: sum(payee, "most")?,
            rhythm: field(payee, "rhythm")?.to_owned(),
            ends: of(payee, "ends").as_str().map(str::to_owned),
        };
        let taken = self.outside.put_debit_mandate(admitted, &terms).await;
        let taken = taken?;
        if taken.mandate_id != mandate || taken.party_id != party || taken.owner != "payments" {
            return Err(Fault::Damaged("mandate"));
        }
        store_confirmed(&self.boundaries, ctx, party, mandate, id).await
    }

    /// Only ever narrows (PMT-083): what would allow more is refused.
    pub(crate) async fn block(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::BlockDebits>,
        request: BlockDebitsRequest,
    ) -> Result<BlockDebitsResponse, Fault> {
        let party = customer(admitted)?;
        let once = Once::of(&self.keys, admitted, &request)?;
        if let Some(stored) = once.claim(tx).await? {
            return answer(&stored);
        }
        let payee = request.payee_id.as_ref().map(ToString::to_string);
        if payee.is_none() && request.mode.is_none() {
            return Err(invalid("mode"));
        }
        if let Some(payee) = payee {
            let id = hash(&payee)?;
            let known = tx.optional::<PayeeKnown>((&party, id)).await?;
            known.ok_or_else(not_found)?;
            tx.run::<PayeeBlock>((&party, id)).await?;
        }
        let mut mode = mode_of(tx, &party).await?;
        if let Some(asked) = request.mode {
            let (asked, narrow) = word(asked);
            if narrow < rank(&mode) {
                return Err(invalid("mode"));
            }
            tx.run::<PutMode>((&party, asked, None)).await?;
            asked.clone_into(&mut mode);
        }
        answer(&once.keep(tx, &mode_answer(&mode).to_string()).await?)
    }

    /// Lifts a block with an approval; a payee then needs a new mandate.
    pub(crate) async fn allow(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::AllowDebits>,
        request: AllowDebitsRequest,
    ) -> Result<AllowDebitsResponse, Fault> {
        let party = customer(admitted)?;
        let approval = approved(admitted, "change:payment_debit_allow:code")?;
        let once = Once::of(&self.keys, admitted, &request)?;
        if let Some(stored) = once.claim(tx).await? {
            return answer(&stored);
        }
        if request.payee_id.is_none() && request.mode.is_none() {
            return Err(invalid("mode"));
        }
        if tx.run::<UseDebitApproval>((&approval,)).await? != 1 {
            return Err(Fault::General(GeneralError::ApprovalRequired));
        }
        if let Some(payee) = request.payee_id.as_ref().map(ToString::to_string) {
            let id = hash(&payee)?;
            let known = tx.optional::<PayeeKnown>((&party, id)).await?;
            known.ok_or_else(not_found)?;
            let mandate = MandateId::new(&*self.clock, &*self.random).to_string();
            tx.run::<PayeeReopen>((&party, id, &mandate, &approval))
                .await?;
        }
        let mut mode = mode_of(tx, &party).await?;
        if let Some(asked) = request.mode {
            let (asked, wide) = word(asked);
            if wide < rank(&mode) {
                tx.run::<PutMode>((&party, asked, Some(&approval))).await?;
                asked.clone_into(&mut mode);
            }
        }
        answer(&once.keep(tx, &mode_answer(&mode).to_string()).await?)
    }

    /// The claim is stored first; the return has one key for each debit (PMT-084).
    pub(crate) async fn reclaim(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::ReclaimDebit>,
        request: ReclaimDebitRequest,
    ) -> Result<ReclaimDebitResponse, Fault> {
        let party = customer(admitted)?;
        let debit = request.debit_id.to_string();
        let id = row(&debit)?;
        let (held, now) = (party.as_str(), self.now());
        let once = Once::of(&self.keys, admitted, &request)?;
        let asked = &once;
        self.boundaries
            .step_boundary(Boundary::new(RECLAIM, "reclaim", Moment::BeforeChange));
        let found = ctx
            .transaction_boxed(Cause::operation(RECLAIM), |tx| {
                Box::pin(async move {
                    if let Some(first) = asked.take(tx).await? {
                        return Ok((Some(first), None));
                    }
                    tx.run::<DebitClaim>((id, held, now)).await?;
                    let found = tx.optional::<DebitPartyOf>((id, held)).await?;
                    Ok::<_, Fault>((None, Some(found.ok_or_else(not_found)?)))
                })
            })
            .await?;
        if let (Some(first), _) = found {
            return answer(&first);
        }
        let found = self.debit(ctx, id).await?;
        let refused = || Fault::Own(PaymentError::DebitNotReclaimable);
        match (field(&found, "state")?, of(&found, "claimed").as_bool()) {
            ("executed", Some(true)) => self.give_back(ctx, id, &found).await?,
            ("given_back", _) if of(&found, "returnedBy").as_str() == Some("customer") => {}
            _ => return Err(refused()),
        }
        let found = self.debit(ctx, id).await?;
        let name = self.payee_name(field(&found, "nameRef")?).await?;
        let value = json!({ "debit": debit_value(&json!(debit), &found, &name)? });
        let response = typed(value)?;
        self.keep_answer(ctx, &once, RECLAIM, &response).await?;
        Ok(response)
    }
}
