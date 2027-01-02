// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Legal holds (CNS-063, CNS-064).

use kit_contract::{Admitted, Approval, Caller, Declared, Evidence, UuidText, Wire};
use kit_db::{Context, RowId, Tx};
use kit_errors::GeneralError;
use kit_ids::{ConsentId, PartyId};

use crate::deletion::CASES;
use crate::fault::{Fault, read};
use crate::give::word;
use crate::module::ConsentModule;
use crate::once::row_of;
use crate::privacy::uuid;
use crate::queries::{
    Covered, HeldCases, Hold, LiftHoldRow, ListHoldRows, LockHold, Past, PlaceHoldRow,
};
use crate::reads::{page, token};
use crate::{
    CATEGORIES, CheckHoldRequest, CheckHoldResponse, ConsentError, ConsentEvent, ConsentHold,
    ConsentHoldLifted, ConsentHoldPlaced, LiftHoldRequest, LiftHoldResponse, ListHoldsRequest,
    ListHoldsResponse, PlaceHoldRequest, PlaceHoldResponse, op,
};

/// The persons of the staff behind a call: the one who asks and the one who signed with them.
pub(crate) fn staff<O: Declared>(
    admitted: &Admitted<O>,
) -> Result<(String, Option<String>), Fault> {
    match admitted.evidence() {
        Evidence::Staff(signed) if admitted.principal().caller() == Caller::Staff => Ok((
            signed.staff().to_string(),
            signed.second().map(|second| second.to_string()),
        )),
        _ => Err(GeneralError::NotAllowed.into()),
    }
}

/// The text of a personal or coded value.
pub(crate) fn text(value: &impl Wire) -> Result<String, Fault> {
    let written = value.write();
    let text = written.as_str().filter(|t| !t.trim().is_empty());
    Ok(text.ok_or(Fault::invalid("text"))?.to_owned())
}

impl ConsentModule {
    fn opened_hold(&self, json: &str, reason: &[u8]) -> Result<ConsentHold, Fault> {
        let mut value: serde_json::Value =
            serde_json::from_str(json).map_err(|_| Fault::Damaged("row"))?;
        let id = value.get("id").and_then(serde_json::Value::as_str);
        let context = format!("hold:{}", id.ok_or(Fault::Damaged("row"))?);
        let reason = self.secrets.open(&context, reason)?;
        let object = value.as_object_mut().ok_or(Fault::Damaged("row"))?;
        object.insert("reason".to_owned(), reason.into());
        read(&value.to_string())
    }

    async fn stored_hold(&self, tx: &mut Tx<'_>, id: &str) -> Result<(ConsentHold, String), Fault> {
        let row = tx.optional::<Hold>((id,)).await?;
        let (json, reason, state) = row.ok_or(ConsentError::RecordNotFound)?;
        Ok((self.opened_hold(&json, &reason)?, state))
    }

    /// The subject must be a case, or a party that is known.
    fn check_subject(&self, subject: &str) -> Result<(), Fault> {
        if subject.starts_with("cas_") {
            return Ok(());
        }
        let party: PartyId = subject.parse().map_err(|_| Fault::invalid("subjectRef"))?;
        let known = self.ports.person(party).is_some();
        known
            .then_some(())
            .ok_or_else(|| ConsentError::RecordNotFound.into())
    }

    pub(crate) async fn place(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::PlaceHold>,
        request: &PlaceHoldRequest,
    ) -> Result<PlaceHoldResponse, Fault> {
        admitted.demand(&[Approval::Permission, Approval::Reason])?;
        let (by, _) = staff(admitted)?;
        let (once, first) = self.first_answer(tx, admitted, request).await?;
        if let Some(first) = first {
            return Ok(first);
        }
        let subject = text(&request.subject_ref)?;
        self.check_subject(&subject)?;
        let categories: Vec<String> = request
            .categories
            .iter()
            .map(|c| c.as_str().to_owned())
            .collect();
        let known = categories.iter().all(|c| CATEGORIES.contains(&c.as_str()));
        if !known || request.all_categories != categories.is_empty() {
            return Err(Fault::invalid("categories"));
        }
        let review = text(&request.review_on)?;
        let past = tx.optional::<Past>((&review,)).await?;
        if past.is_none_or(|(past,)| past) {
            return Err(Fault::invalid("reviewOn"));
        }
        let row = RowId::new(ConsentId::new(&*self.clock, &*self.random).to_bytes());
        let id = uuid(row);
        let sealed = self
            .secrets
            .seal(&format!("hold:{id}"), &text(&request.reason)?)?;
        let params = (
            row,
            &*subject,
            &*categories,
            request.all_categories,
            &*sealed,
            &*by,
            &*review,
        );
        tx.run::<PlaceHoldRow>(params).await?;
        // `parties` refuses the erasure of a held person; a hold on a case has no person here.
        if let Ok(party) = subject.parse::<PartyId>() {
            let event = ConsentEvent::HoldPlaced(ConsentHoldPlaced {
                party_id: party,
                hold_id: UuidText::parse(&id).map_err(|_| Fault::Damaged("row"))?,
            });
            kit_events::write(tx, party, &event).await?;
        }
        let answer = PlaceHoldResponse {
            hold: self.stored_hold(tx, &id).await?.0,
        };
        self.keep_answer(tx, &once, &answer).await?;
        Ok(answer)
    }

    pub(crate) async fn lift(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::LiftHold>,
        request: &LiftHoldRequest,
    ) -> Result<LiftHoldResponse, Fault> {
        admitted.demand(&[Approval::FourEyes, Approval::Reason])?;
        let (by, second) = staff(admitted)?;
        let second = second.ok_or(GeneralError::ApprovalRequired)?;
        let (once, first) = self.first_answer(tx, admitted, request).await?;
        if let Some(first) = first {
            return Ok(first);
        }
        let id = request.hold_id.as_str();
        let row = row_of(id).ok_or(Fault::invalid("holdId"))?;
        tx.lock::<LockHold>(&[row]).await?;
        let (hold, state) = self.stored_hold(tx, id).await?;
        if state != "active" {
            return Err(ConsentError::IllegalStateChange.into());
        }
        let sealed = self
            .secrets
            .seal(&format!("lift:{id}"), &text(&request.reason)?)?;
        tx.run::<LiftHoldRow>((id, &by, &second, &sealed)).await?;
        if let Ok(party) = text(&hold.subject_ref)?.parse::<PartyId>() {
            // Another hold on the person keeps them held; no answer tells nothing.
            if tx.optional::<Covered>((&party.to_string(),)).await? == Some((false,)) {
                let event = ConsentEvent::HoldLifted(ConsentHoldLifted {
                    party_id: party,
                    hold_id: UuidText::parse(id).map_err(|_| Fault::Damaged("row"))?,
                });
                kit_events::write(tx, party, &event).await?;
            }
        }
        let answer = LiftHoldResponse {
            hold: self.stored_hold(tx, id).await?.0,
        };
        self.keep_answer(tx, &once, &answer).await?;
        Ok(answer)
    }

    /// Whether a hold covers the person (`CNS-063`), for `support` before it deletes. A hold
    /// on a case covers whom the case concerns; while that is not known, everybody.
    pub(crate) async fn under_hold(
        &self,
        ctx: &mut Context,
        request: &CheckHoldRequest,
    ) -> Result<CheckHoldResponse, Fault> {
        let party = request.party_id;
        let (covered, cases) = ctx
            .read_boxed(|rx| {
                Box::pin(async move {
                    let covered = rx.optional::<Covered>((&party.to_string(),)).await?;
                    let cases = rx.all::<HeldCases>(()).await?;
                    Ok::<_, Fault>((covered, cases))
                })
            })
            .await?;
        let cases: Vec<String> = cases.into_iter().map(|(case,)| case).collect();
        let free = covered == Some((false,))
            && (cases.is_empty()
                || (cases.len() <= CASES
                    && self.ports.cases_concern(party, &cases) == Some(false)));
        Ok(CheckHoldResponse { held: !free })
    }

    pub(crate) async fn holds(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::ListHolds>,
        request: &ListHoldsRequest,
    ) -> Result<ListHoldsResponse, Fault> {
        staff(admitted)?;
        let subject = request.subject_ref.as_ref().map(text).transpose()?;
        let state = request
            .state
            .map(|s| word(&s, "CONSENT_HOLD_STATE_"))
            .transpose()?;
        let after = request.page_token.as_ref().map(|t| t.as_str().to_owned());
        let (size, limit) = page(request.page_size);
        let rows = ctx
            .read_boxed(|rx| {
                let (subject, state, after) = (&subject, &state, &after);
                Box::pin(async move {
                    let params = (
                        subject.as_deref(),
                        state.as_deref(),
                        after.as_deref(),
                        limit,
                    );
                    Ok::<_, Fault>(rx.all::<ListHoldRows>(params).await?)
                })
            })
            .await?;
        let holds = rows
            .iter()
            .take(size)
            .map(|(json, reason, _)| self.opened_hold(json, reason))
            .collect::<Result<Vec<_>, _>>()?;
        let last = holds.last().filter(|_| rows.len() > size);
        Ok(ListHoldsResponse {
            next_page_token: last.map(|h| token(h.id.as_str())).transpose()?,
            holds,
            as_of: self.clock.now(),
        })
    }
}
