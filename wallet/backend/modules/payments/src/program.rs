// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Programs that a person lets pay (PMT-100, PMT-104): the terms that the person confirms, the
//! list of programs and payments, and the end. Every bound counts again in `movement`, which
//! compares the confirmed content itself.

use std::collections::BTreeSet;

use kit_contract::{Admitted, Approval, Token, Wire};
use kit_db::{Cause, Context, Tx};
use kit_errors::GeneralError;
use kit_flow::{Boundary, Moment};
use kit_ids::{CalendarDate, MerchantId};
use kit_money::Money;
use serde_json::json;

use crate::fault::{Fault, invalid, not_found};
use crate::module::{PaymentModule, Reading, customer};
use crate::once::{Once, answer};
use crate::ports::{Outside, ProgramTerms, Rules};
use crate::programrun::refuse_payment;
use crate::queries::{
    EndMandateRow, EndPrograms, InsertProgram, ProgramPayments, ProgramRoom, Programs, Questions,
    UseDebitApproval,
};
use crate::records::row;
use crate::shop::honest;
use crate::{
    AllowProgramRequest, AllowProgramResponse, EndProgramRequest, EndProgramResponse,
    ListProgramPaymentsRequest, ListProgramPaymentsResponse, ListProgramsResponse, PaymentError,
    PaymentProgram, PaymentProgramPayment, PaymentProgramPeriod, PaymentSource, op,
};

const ALLOW: &str = "payment.AllowProgram";
/// How many merchants a program may pay at most.
const MERCHANTS: usize = 20;

/// The approval that the person has given for the mandate: the stronger one, and for nothing
/// else.
fn approval(admitted: &Admitted<op::AllowProgram>) -> Result<String, Fault> {
    let needed = || Fault::General(GeneralError::ApprovalRequired);
    admitted
        .demand(&[Approval::ApprovePlus])
        .map_err(|_| needed())?;
    let approved = admitted.evidence().approval();
    let approved = approved.filter(|a| a.act().as_str() == "mandate");
    Ok(approved.ok_or_else(needed)?.id().to_string())
}

/// The last day is not over and at most a year away: a mandate without an end does not exist.
fn ends(day: CalendarDate, today: &str) -> bool {
    let (year, rest) = today.split_at_checked(4).unwrap_or_default();
    let next = year
        .parse::<u16>()
        .ok()
        .and_then(|year| year.checked_add(1));
    let latest = next.map(|year| format!("{year:04}{rest}"));
    let day = day.to_string();
    day.as_str() >= today && latest.is_some_and(|latest| day <= latest)
}

/// The terms in the form in which `movement` takes them.
fn terms(rules: &Rules, request: &AllowProgramRequest) -> Result<ProgramTerms, Fault> {
    let wrong = || Fault::Own(PaymentError::ProgramTerms);
    let name = request.name.reveal_for(&Reading).as_str();
    if !honest(name) || name.chars().count() > 60 {
        return Err(invalid("name"));
    }
    let currency = request.most.currency();
    let fits = |sum: Money, least: i64| sum.currency() == currency && sum.minor_units() >= least;
    let most = request.most.minor_units();
    let sums = most > 0
        && fits(request.period_most, most)
        && request
            .ask_above
            .is_none_or(|above| fits(above, 1) && above.minor_units() <= most);
    let merchants: BTreeSet<MerchantId> = request.merchants.iter().copied().collect();
    let listed = (1..=MERCHANTS).contains(&merchants.len())
        && merchants.len() == request.merchants.len()
        && request.public_key.bytes().len() == 65;
    if !sums || !listed || !ends(request.last_day, &rules.today) {
        return Err(wrong());
    }
    Ok(ProgramTerms {
        mandate_id: request.mandate_id,
        name: request.name.clone(),
        public_key: request.public_key.clone(),
        source: request.source.clone(),
        most: request.most,
        period: match request.period {
            PaymentProgramPeriod::Daily => "daily",
            PaymentProgramPeriod::Weekly => "weekly",
            PaymentProgramPeriod::Monthly => "monthly",
        },
        period_most: request.period_most,
        ask_above: request.ask_above,
        merchants: merchants.into_iter().collect(),
        last_day: request.last_day,
    })
}

/// The row of a program, as the database takes it.
fn stored(terms: &ProgramTerms, party: &str, approval: &str) -> String {
    let (kind, source) = match &terms.source {
        PaymentSource::WalletId(id) => ("wallet", id.to_string()),
        PaymentSource::AccountId(id) => ("account", id.as_str().to_owned()),
    };
    let merchants: Vec<String> = terms.merchants.iter().map(ToString::to_string).collect();
    json!({
        "mandate_id": terms.mandate_id.to_string(), "party_id": party,
        "name": terms.name.reveal_for(&Reading), "source_kind": kind, "source_id": source,
        "currency": terms.most.currency().code(), "most": terms.most.minor_units(),
        "period": terms.period, "period_most": terms.period_most.minor_units(),
        "ask_above": terms.ask_above.map(Money::minor_units), "merchants": merchants,
        "last_day": terms.last_day.to_string(), "approval_id": approval,
    })
    .to_string()
}

fn read<T: Wire>(text: &str) -> Result<T, Fault> {
    let value = serde_json::from_str(text).map_err(|_| Fault::Damaged("program"))?;
    T::accept(value).map_err(|_| Fault::Damaged("program"))
}

/// Ends the programs of a party, or one of them: no payment starts any more, what waits for an
/// answer is refused, and `movement` is told of the end of the mandate.
pub(crate) async fn end_programs(
    tx: &mut Tx<'_>,
    party: &str,
    mandate: Option<&str>,
) -> Result<(), Fault> {
    for (ended,) in tx.all::<EndPrograms>((party, mandate)).await? {
        tx.run::<EndMandateRow>((ended.as_str(),)).await?;
        for (question,) in tx.all::<Questions>((ended.as_str(),)).await? {
            refuse_payment(tx, question, "waiting", "ended").await?;
        }
    }
    Ok(())
}

impl<O: Outside> PaymentModule<O> {
    pub(crate) async fn allow_the_program(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::AllowProgram>,
        request: AllowProgramRequest,
    ) -> Result<AllowProgramResponse, Fault> {
        let party = customer(admitted)?;
        let approval = approval(admitted)?;
        let rules = self.rules();
        if rules.programs_max == 0 {
            return Err(Fault::General(GeneralError::FeatureDisabled));
        }
        let once = Once::of(&self.keys, admitted, &request)?;
        if let Some(first) = self.begin(ctx, &once, ALLOW).await? {
            return answer(&first);
        }
        let terms = terms(&rules, &request)?;
        if self.own_source(&party, &terms.source).await? != terms.most.currency() {
            return Err(invalid("source"));
        }
        if !self.outside.active(&party).await? {
            return Err(PaymentError::ProgramTerms.into());
        }
        let mandate = terms.mandate_id.to_string();
        let asked = (party.as_str(), approval.as_str(), mandate.as_str());
        if self.room_for(ctx, &rules, asked).await? {
            let (owner, module) = self.outside.put_program(admitted, &terms).await?;
            if owner != party || module != "payments" {
                return Err(Fault::Damaged("mandate"));
            }
            self.store_program(ctx, &once, &rules, &terms, asked)
                .await?;
        }
        let program = self.program(ctx, &party, &mandate).await?;
        let response = AllowProgramResponse { program };
        self.keep_answer(ctx, &once, ALLOW, &response).await?;
        Ok(response)
    }

    /// Whether the program is still to be stored: false where this very approval has stored it
    /// and only the answer was lost.
    async fn room_for(
        &self,
        ctx: &mut Context,
        rules: &Rules,
        (party, approval, mandate): (&str, &str, &str),
    ) -> Result<bool, Fault> {
        let (today, most) = (rules.today.as_str(), i64::from(rules.programs_max));
        let found = ctx
            .read_boxed(|rx| {
                let params = (party, today, most, approval, mandate);
                Box::pin(async move { rx.optional::<ProgramRoom>(params).await })
            })
            .await?;
        match found.ok_or(Fault::Damaged("program"))? {
            (_, true, Some(by)) if by == approval => Ok(false),
            (_, true, _) => Err(Fault::General(GeneralError::ApprovalRequired)),
            (true, false, None) => Ok(true),
            _ => Err(PaymentError::ProgramTerms.into()),
        }
    }

    async fn store_program(
        &self,
        ctx: &mut Context,
        once: &Once,
        rules: &Rules,
        terms: &ProgramTerms,
        (party, approval, mandate): (&str, &str, &str),
    ) -> Result<(), Fault> {
        let (today, most) = (rules.today.as_str(), i64::from(rules.programs_max));
        let (row, key) = (stored(terms, party, approval), terms.public_key.bytes());
        self.boundaries
            .step_boundary(Boundary::new(ALLOW, "store_program", Moment::BeforeChange));
        ctx.transaction_boxed(Cause::operation(ALLOW), |tx| {
            let (row, key) = (row.as_str(), key.as_slice());
            Box::pin(async move {
                // A twin of this request may have stored it by now.
                once.claim(tx).await?;
                let asked = (party, today, most, approval, mandate);
                match tx.optional::<ProgramRoom>(asked).await? {
                    Some((_, true, Some(by))) if by == approval => return Ok(()),
                    Some((true, false, None)) => {}
                    _ => return Err(PaymentError::ProgramTerms.into()),
                }
                tx.run::<UseDebitApproval>((approval,)).await?;
                if tx.run::<InsertProgram>((row, key)).await? != 1 {
                    return Err(PaymentError::ProgramTerms.into());
                }
                Ok::<_, Fault>(())
            })
        })
        .await
    }

    async fn program(
        &self,
        ctx: &mut Context,
        party: &str,
        mandate: &str,
    ) -> Result<PaymentProgram, Fault> {
        let today = self.rules().today;
        let today = today.as_str();
        let found = ctx
            .read_boxed(|rx| {
                let params = (party, today, Some(mandate));
                Box::pin(async move { rx.optional::<Programs>(params).await })
            })
            .await?;
        read(&found.ok_or_else(not_found)?.0)
    }

    pub(crate) async fn programs_of(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::ListPrograms>,
    ) -> Result<ListProgramsResponse, Fault> {
        let (party, today) = (customer(admitted)?, self.rules().today);
        let (party, today) = (party.as_str(), today.as_str());
        let found = ctx
            .read_boxed(|rx| {
                Box::pin(async move { rx.all::<Programs>((party, today, None)).await })
            })
            .await?;
        let programs: Result<_, Fault> = found.iter().map(|(text,)| read(text)).collect();
        Ok(ListProgramsResponse {
            programs: programs?,
        })
    }

    pub(crate) async fn program_payments(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::ListProgramPayments>,
        request: ListProgramPaymentsRequest,
    ) -> Result<ListProgramPaymentsResponse, Fault> {
        let party = customer(admitted)?;
        let size = usize::try_from(request.page_size.unwrap_or(20).clamp(1, 100));
        let size = size.map_err(|_| invalid("page_size"))?;
        let after = request.page_token.as_ref().map(|t| row(t.as_str()));
        let after = after.transpose().map_err(|_| invalid("page_token"))?;
        let mandate = request.mandate_id.map(|id| id.to_string());
        if let Some(mandate) = &mandate {
            self.program(ctx, &party, mandate).await?;
        }
        let asked = (party.as_str(), mandate.as_deref());
        let mut payments = self
            .program_page(ctx, asked, after, size.saturating_add(1))
            .await?;
        let more = payments.len() > size;
        payments.truncate(size);
        let next = payments.last().filter(|_| more);
        let next_page_token = next
            .map(|p| Token::parse(p.payment_id.as_str()).map_err(|_| Fault::Damaged("token")))
            .transpose()?;
        Ok(ListProgramPaymentsResponse {
            payments,
            next_page_token,
        })
    }

    async fn program_page(
        &self,
        ctx: &mut Context,
        (party, mandate): (&str, Option<&str>),
        after: Option<kit_db::RowId>,
        size: usize,
    ) -> Result<Vec<PaymentProgramPayment>, Fault> {
        let size = i64::try_from(size).map_err(|_| invalid("page_size"))?;
        let found = ctx
            .read_boxed(|rx| {
                let params = (party, mandate, None, after, size);
                Box::pin(async move { rx.all::<ProgramPayments>(params).await })
            })
            .await?;
        found.iter().map(|(_, text)| read(text)).collect()
    }

    /// One payment of a program of this party.
    pub(crate) async fn program_payment(
        &self,
        ctx: &mut Context,
        party: &str,
        id: kit_db::RowId,
    ) -> Result<PaymentProgramPayment, Fault> {
        let found = ctx
            .read_boxed(|rx| {
                let params = (party, None, Some(id), None, 1);
                Box::pin(async move { rx.optional::<ProgramPayments>(params).await })
            })
            .await?;
        read(&found.ok_or_else(not_found)?.1)
    }

    pub(crate) async fn end_the_program(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::EndProgram>,
        request: EndProgramRequest,
    ) -> Result<EndProgramResponse, Fault> {
        let party = customer(admitted)?;
        let once = Once::of(&self.keys, admitted, &request)?;
        if let Some(first) = once.claim(tx).await? {
            return answer(&first);
        }
        let (mandate, today) = (request.mandate_id.to_string(), self.rules().today);
        end_programs(tx, &party, Some(&mandate)).await?;
        let params = (party.as_str(), today.as_str(), Some(mandate.as_str()));
        let found = tx.optional::<Programs>(params).await?;
        let program = read(&found.ok_or_else(not_found)?.0)?;
        let response = EndProgramResponse { program };
        answer(&once.keep(tx, &response.write().to_string()).await?)
    }
}
