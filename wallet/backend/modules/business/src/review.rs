// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The yearly review of the users (BUS-113, BUS-115).

use kit_contract::Admitted;
use kit_db::{Cause, Context, Tx};
use kit_flow::{Boundary, Moment};
use kit_ids::PartyId;
use serde_json::{Value, json};

use crate::access::{Touches, names_of};
use crate::account::seconds;
use crate::module::{accept, account_id, acting, said, tell};
use crate::once::Once;
use crate::orders::parsed;
use crate::queries::{ConfirmTheUsers, ReviewRun};
use crate::users::tell_removed;
use crate::{
    BusinessError, BusinessEvent, BusinessModule, BusinessReviewDue, ConfirmUsersRequest,
    ConfirmUsersResponse, Fault, op,
};

fn list<'a>(value: &'a Value, key: &str) -> impl Iterator<Item = &'a Value> {
    value
        .get(key)
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
}

impl BusinessModule {
    /// Suspends who was not confirmed in time and asks for those whose period has ended.
    pub(crate) async fn run_reviews(&self, ctx: &mut Context) -> Result<(), Fault> {
        let period = seconds(self.settings.user_review_period)?;
        let grace = seconds(self.settings.user_review_grace)?;
        self.boundaries.step_boundary(Boundary::new(
            "business.work",
            "review_users",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation("business.work"), |tx| {
            Box::pin(async move {
                let row = tx.optional::<ReviewRun>((period, grace)).await?;
                let told = parsed(&row.ok_or(Fault::Damaged("answer"))?.0)?;
                for one in list(&told, "suspended") {
                    let party = PartyId::parse(said(one, "party"));
                    let party = party.map_err(|_| Fault::Damaged("party"))?;
                    tell_removed(tx, said(one, "account"), party, "review_missed").await?;
                }
                for one in list(&told, "asked") {
                    let account = said(one, "account");
                    let parties = one.get("parties").cloned().unwrap_or(json!([]));
                    let parties = parties.as_array().cloned().unwrap_or_default();
                    let event = BusinessReviewDue {
                        company_id: account_id(account)?,
                        party_ids: parties.into_iter().map(accept).collect::<Result<_, _>>()?,
                    };
                    tell(tx, account, BusinessEvent::ReviewDue(event)).await?;
                }
                Ok::<_, Fault>(())
            })
        })
        .await
    }

    pub(crate) async fn do_confirm_users(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::ConfirmUsers>,
        request: ConfirmUsersRequest,
    ) -> Result<ConfirmUsersResponse, Fault> {
        let who = acting(admitted)?;
        let once = Once::of(admitted, &request)?;
        if let Some(answer) = once.first(tx).await? {
            return Ok(answer);
        }
        let names = names_of::<op::ConfirmUsers>();
        let member = self.require_in(tx, who, &names, Touches::default()).await?;
        let mut parties: Vec<String> = request.party_ids.iter().map(PartyId::to_string).collect();
        parties.sort_unstable();
        parties.dedup();
        if parties.is_empty() {
            return Err(Fault::invalid("party_ids"));
        }
        let person = who.person.to_string();
        let refs: Vec<&str> = parties.iter().map(String::as_str).collect();
        let row = tx
            .optional::<ConfirmTheUsers>((&member.account, &person, &refs))
            .await?;
        match row.as_ref().map(|row| row.0.as_str()) {
            Some("OK") => {}
            Some("FORBIDDEN") => return Err(BusinessError::RightMissing.into()),
            Some("OWN") => return Err(BusinessError::OwnOrder.into()),
            Some("NOT_FOUND") => return Err(Fault::not_found()),
            _ => return Err(Fault::Damaged("outcome")),
        }
        let confirmed = u32::try_from(parties.len()).map_err(|_| Fault::Damaged("count"))?;
        let answer = ConfirmUsersResponse { confirmed };
        once.keep(tx, &answer).await?;
        self.boundaries.step_boundary(Boundary::new(
            "business.ConfirmUsers",
            "confirm_users",
            Moment::BeforeChange,
        ));
        Ok(answer)
    }
}
