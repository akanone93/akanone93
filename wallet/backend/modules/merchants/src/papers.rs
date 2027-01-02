// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Receipts and credit notes that the authority of the place registers (MER-100). The database
//! opens a paper together with the money; here it gets its number, once, however often it is tried.

use kit_contract::{Admitted, Wire};
use kit_db::{At, Cause, Context};
use kit_errors::GeneralError;
use kit_flow::{Boundary, Moment};
use kit_money::{Currency, Money};
use serde_json::{Value, json};

use crate::core::{parse, read, read_id, text};
use crate::fault::{DAMAGED, Fault};
use crate::ports::{Answer, Authority, Paper, Unanswered};
use crate::queries::{PaperTried, PapersDue, SetPaperRule};
use crate::{GetPaperRequest, GetPaperResponse, MerchantModule, Outside, PaperRule, op};

/// Papers of one run.
const PAGE: i32 = 100;

fn stored(rule: PaperRule) -> (&'static str, Option<i32>) {
    match rule {
        PaperRule::Free => ("none", None),
        PaperRule::Before(hours) => ("before", hours.map(i32::from)),
        PaperRule::After(hours) => ("after", Some(i32::from(hours))),
    }
}

fn paper(due: &Value) -> Result<Paper, Fault> {
    let own = |name| text(due, name).map(str::to_owned);
    let currency = Currency::parse(text(due, "currency")?).map_err(|_| DAMAGED)?;
    Ok(Paper {
        id: own("id")?,
        kind: own("kind")?,
        merchant: own("merchantId")?,
        shop: own("shopId")?,
        number: own("number")?,
        issued_at: own("issuedAt")?,
        amount: Money::new(currency, read_id(text(due, "amount")?)?),
        corrects: due
            .get("corrects")
            .and_then(Value::as_str)
            .map(str::to_owned),
    })
}

/// What may be kept of an answer; anything else is no answer.
fn usable(given: &Authority) -> bool {
    let fits = |text: &str, most: usize| {
        !text.is_empty() && text.chars().count() <= most && !text.chars().any(char::is_control)
    };
    let extra = |text: &Option<String>| text.as_deref().is_none_or(|text| fits(text, 1_000));
    fits(&given.number, 64) && extra(&given.signature) && extra(&given.code)
}

impl<O: Outside> MerchantModule<O> {
    /// Keeps the rules of the pack for papers: work of the program, before the papers themselves.
    /// Until the first time no receipt is handed out.
    ///
    /// # Errors
    /// Where the database or the settings do not answer.
    pub async fn take_paper_rules(&self, ctx: &mut Context) -> Answer<()> {
        self.keep_paper_rules(ctx).await.map_err(|_| Unanswered)
    }

    async fn keep_paper_rules(&self, ctx: &mut Context) -> Result<(), Fault> {
        let values = self.values().await?;
        let rules = [
            ("receipt", stored(values.receipts)),
            ("credit_note", stored(values.credit_notes)),
        ];
        self.boundaries.step_boundary(Boundary::new(
            "merchants.PaperRules",
            "keep",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation("merchants.PaperRules"), |tx| {
            Box::pin(async move {
                for (kind, (rule, hours)) in rules {
                    tx.optional::<SetPaperRule>((kind, rule, hours)).await?;
                }
                Ok::<_, Fault>(())
            })
        })
        .await
    }

    /// Registers what is due. A paper without an answer comes again and never stops the others.
    pub(crate) async fn register_papers(&self, ctx: &mut Context) -> Result<(), Fault> {
        let params = (At(self.clock.now()), PAGE);
        let found = ctx
            .read_boxed(|tx| {
                Box::pin(async move { Ok::<_, Fault>(tx.optional::<PapersDue>(params).await?) })
            })
            .await?;
        let Some(found) = found.and_then(|(rows,)| rows) else {
            return Ok(());
        };
        for due in parse(&found)?.as_array().ok_or(DAMAGED)? {
            let asked = paper(due)?;
            self.sending("merchants.RegisterPaper");
            let given = self.outside.register_paper(&asked).await;
            let given = match given.ok().filter(usable) {
                Some(a) => json!({"number": a.number, "signature": a.signature, "code": a.code}),
                None => json!({}),
            };
            let (row, given): (i64, String) = (read_id(text(due, "row")?)?, given.to_string());
            let at = At(self.clock.now());
            self.boundaries.step_boundary(Boundary::new(
                "merchants.RegisterPaper",
                "note",
                Moment::BeforeChange,
            ));
            ctx.transaction_boxed(Cause::operation("merchants.RegisterPaper"), |tx| {
                let given = given.as_str();
                Box::pin(async move {
                    tx.optional::<PaperTried>((row, at, given)).await?;
                    Ok::<_, Fault>(())
                })
            })
            .await?;
        }
        Ok(())
    }

    /// The paper of the own payment (MER-100).
    pub(crate) async fn own_paper(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::GetPaper>,
        request: GetPaperRequest,
    ) -> Result<GetPaperResponse, Fault> {
        let person = admitted.principal().party();
        let person = person.ok_or(GeneralError::NotAllowed)?;
        let who = json!({"person": person.to_string()});
        let asked = (&who, &request.write(), &Value::Null);
        read(self.read_as(ctx, "get_paper", asked).await?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Verifies: MER-100.
    #[test]
    fn an_answer_of_the_authority_that_cannot_be_kept_is_none() {
        let of = |number: &str, code: Option<&str>| {
            usable(&Authority {
                number: number.to_owned(),
                signature: None,
                code: code.map(str::to_owned),
            })
        };
        assert!(of("A-1", None) && of("A-1", Some("code")));
        assert!(!of("", None) && !of("A-1", Some("")));
        assert!(!of(&"9".repeat(65), None) && !of("A-1", Some("a\nb")));
    }
}
