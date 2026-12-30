// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Reading cards and authorisations, and the sessions of the processor component
//! (`CRD-003`).

use kit_contract::{Admitted, Declared};
use kit_db::{Context, Tx};
use kit_errors::GeneralError;
use kit_ids::{CardId, PartyId};
use serde_json::{Value, json};

use crate::authorise::Authorisation;
use crate::life::own;
use crate::module::{CardModule, clean, is_staff, person, transaction};
use crate::policy::{controls_view, settle};
use crate::ports::Said;
use crate::queries::{ListAuthorisationsOf, ListCards};
use crate::request::forms_of;
use crate::store::{Fault, Row, controls, message, moment, not_found, read, refused};
use crate::text::holds_card_number;
use crate::{
    CardError, GetMaskedRequest, GetMaskedResponse, GetRequest, GetResponse,
    ListAuthorisationsRequest, ListAuthorisationsResponse, ListRequest, ListResponse,
    StartDetailsViewRequest, StartDetailsViewResponse, StartPinChangeRequest,
    StartPinChangeResponse, op,
};

fn page(size: Option<u32>) -> i64 {
    size.map_or(20, |size| i64::from(size.clamp(1, 100)))
}

impl CardModule {
    pub(crate) async fn list_cards(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::List>,
        request: ListRequest,
    ) -> Result<ListResponse, Fault> {
        let party = if is_staff(admitted) {
            request
                .party_id
                .ok_or(GeneralError::InvalidRequest { field: "party_id" })?
        } else {
            let own = person(admitted)?;
            if request.party_id.is_some_and(|wanted| wanted != own) {
                return Err(not_found());
            }
            own
        };
        let size = page(request.page_size);
        let after = request
            .page_token
            .map_or_else(String::new, |t| t.as_str().to_owned());
        let owner = party.to_string();
        let found = transaction(&self.boundaries, ctx, "card.List", move |tx| {
            let (owner, after) = (owner.clone(), after.clone());
            Box::pin(async move { Ok(tx.all::<ListCards>((&owner, &after, size)).await?) })
        })
        .await?;
        let rows: Vec<Row> = found
            .iter()
            .map(|f| Row::read(&f.0))
            .collect::<Result<_, _>>()?;
        let entries: Vec<Value> = rows.iter().map(Row::view).collect::<Result<_, _>>()?;
        let full = i64::try_from(rows.len()).is_ok_and(|count| count == size);
        let next = rows.last().filter(|_| full).map(|row| row.id.clone());
        let (forms, offers) = self.offers(party).await?;
        message(json!({
            "entries": entries, "nextPageToken": next, "asOf": moment(self.now_ms())?,
            "nameForms": forms, "offers": offers,
        }))
    }

    /// What this person can ask for, with the fee that is shown before the approval.
    async fn offers(&self, party: PartyId) -> Result<(Vec<Value>, Vec<Value>), Fault> {
        let Some(facts) = self.parts.parties.person(party).await else {
            return Ok((Vec::new(), Vec::new()));
        };
        let forms = forms_of(&facts).into_iter();
        let forms = forms
            .map(|(code, name)| json!({ "code": code, "name": name }))
            .collect();
        let mut offers = Vec::new();
        for product in self.parts.products.all() {
            if product.min_level > facts.level {
                continue;
            }
            let fee = product.fee.map(|fee| {
                let minor = fee.minor_units().to_string();
                json!({ "currencyCode": fee.currency().code(), "minorUnits": minor })
            });
            for form in &product.forms {
                offers.push(json!({
                    "productCode": product.code, "fee": fee,
                    "kind": format!("CARD_KIND_{}", product.kind.to_ascii_uppercase()),
                    "form": format!("CARD_FORM_{}", form.to_ascii_uppercase()),
                }));
            }
        }
        Ok((forms, offers))
    }

    pub(crate) async fn get_card(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::Get>,
        request: GetRequest,
    ) -> Result<GetResponse, Fault> {
        let (module, admitted, now) = (self.clone(), admitted, self.now_ms());
        transaction(&self.boundaries, ctx, "card.Get", move |tx| {
            let (module, admitted) = (module.clone(), admitted);
            let id = request.card_id;
            Box::pin(async move { module.one(tx, admitted, id, now).await })
        })
        .await
    }

    /// Kind and last four digits for a message about the card, and nothing else.
    pub(crate) async fn masked_card(
        &self,
        ctx: &mut Context,
        _: &Admitted<op::GetMasked>,
        request: GetMaskedRequest,
    ) -> Result<GetMaskedResponse, Fault> {
        let id = request.card_id.to_string();
        transaction(&self.boundaries, ctx, "card.GetMasked", move |tx| {
            let id = id.clone();
            Box::pin(async move {
                let row = read(tx, &id).await?;
                let kind = format!("CARD_KIND_{}", row.kind.to_ascii_uppercase());
                message(json!({ "kind": kind, "lastFour": row.last_four }))
            })
        })
        .await
    }

    async fn one(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::Get>,
        id: CardId,
        now: i64,
    ) -> Result<GetResponse, Fault> {
        let row = own(tx, admitted, id).await?;
        let mut current = controls(tx, &row.id).await?;
        settle(&mut current, now);
        let view = controls_view(&row, &current, self.maximum_of(&row))?;
        message(json!({ "card": row.view()?, "controls": view }))
    }

    pub(crate) async fn authorisations(
        &self,
        ctx: &mut Context,
        _: &Admitted<op::ListAuthorisations>,
        request: ListAuthorisationsRequest,
    ) -> Result<ListAuthorisationsResponse, Fault> {
        let size = page(request.page_size);
        let before = request.page_token.map(|t| t.as_str().to_owned());
        let before = before.unwrap_or_else(|| "ffffffff-ffff-ffff-ffff-ffffffffffff".to_owned());
        let card = request.card_id.to_string();
        let found = transaction(
            &self.boundaries,
            ctx,
            "card.ListAuthorisations",
            move |tx| {
                let (card, before) = (card.clone(), before.clone());
                Box::pin(async move {
                    read(tx, &card).await?;
                    Ok(tx
                        .all::<ListAuthorisationsOf>((&card, &before, size))
                        .await?)
                })
            },
        )
        .await?;
        let rows: Vec<Authorisation> = found
            .iter()
            .map(|f| Authorisation::read(&f.0))
            .collect::<Result<_, _>>()?;
        let full = i64::try_from(rows.len()).is_ok_and(|count| count == size);
        let next = rows.last().filter(|_| full).map(|a| a.id.clone());
        let entries: Vec<Value> = rows.iter().map(entry).collect::<Result<_, _>>()?;
        message(
            json!({ "entries": entries, "nextPageToken": next, "asOf": moment(self.now_ms())? }),
        )
    }

    pub(crate) async fn pin_session(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::StartPinChange>,
        request: StartPinChangeRequest,
    ) -> Result<StartPinChangeResponse, Fault> {
        clean(&request)?;
        self.session(ctx, admitted, request.card_id, true).await
    }

    pub(crate) async fn details_session(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::StartDetailsView>,
        request: StartDetailsViewRequest,
    ) -> Result<StartDetailsViewResponse, Fault> {
        self.session(ctx, admitted, request.card_id, false).await
    }

    /// A new session of the processor component, for the holder only. It is kept nowhere.
    async fn session<O: Declared, A: kit_contract::Wire>(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<O>,
        card: CardId,
        pin: bool,
    ) -> Result<A, Fault> {
        let holder = person(admitted)?.to_string();
        let row = self.card_now(ctx, &card.to_string()).await?;
        if row.holder != holder {
            return Err(not_found());
        }
        let card_ref = row
            .processor_ref
            .as_deref()
            .filter(|_| row.state == "active");
        let card_ref = card_ref.ok_or_else(|| refused(CardError::CardState))?;
        let lifetime = self.settings().session_lifetime;
        let processor = &self.parts.processor;
        let session = match processor.start_session(card_ref, pin, lifetime).await {
            Said::Done(session) => session,
            Said::Refused => return Err(refused(CardError::SessionEnded)),
            Said::Unconfirmed => return Err(refused(CardError::ProcessorUnavailable)),
        };
        let now = self.now_ms();
        let longest = i64::try_from(lifetime.as_millis()).unwrap_or(i64::MAX);
        let end = session.expires_at.unix_millis();
        // A session that looks like a card number is not handed on (CRD-001).
        let number = holds_card_number(&Value::String(session.token.clone()));
        if number || end <= now || end > now.saturating_add(longest) {
            return Err(refused(CardError::SessionEnded));
        }
        message(json!({ "session": session.token, "expiresAt": moment(end)? }))
    }
}

fn entry(a: &Authorisation) -> Result<Value, Fault> {
    let money = |currency: &str, minor: i64| json!({ "currencyCode": currency, "minorUnits": minor.to_string() });
    let held = if a.state == "held" {
        a.billing_minor.saturating_sub(a.reversed_minor)
    } else {
        0
    };
    let approved = a.reason.is_none();
    Ok(json!({
        "id": a.id, "amount": money(&a.amount_currency, a.amount_minor),
        "billingAmount": money(&a.currency, a.billing_minor),
        "channel": format!("CARD_CHANNEL_{}", a.channel.to_ascii_uppercase()),
        "category": a.category, "country": a.country,
        "decision": if approved { "CARD_DECISION_APPROVE" } else { "CARD_DECISION_DECLINE" },
        "reason": a.reason, "state": a.state, "movementId": a.movement_id,
        "held": money(&a.currency, held), "decidedAt": moment(a.decided_ms)?,
    }))
}
