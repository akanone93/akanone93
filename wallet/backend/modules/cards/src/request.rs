// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Request and delivery (`CRD-010` to `CRD-018`).

use kit_contract::Admitted;
use kit_db::{Context, Tx};
use kit_ids::{CardId, PartyId};
use serde_json::json;

use crate::module::{CardModule, clean, person, transaction};
use crate::ports::{Issue, Issued, Person, Product, Said};
use crate::queries::{CountLive, LockHolder};
use crate::store::{
    Controls, Fault, Once, Row, insert, lock, message, not_found, read, refused, save,
    save_controls, tell,
};
use crate::text::name_forms;
use crate::{CardError, CardEvent, RequestRequest, RequestResponse, op};

/// The forms of the name of a person, from the Latin form where the name has other letters.
pub(crate) fn forms_of(person: &Person) -> Vec<(&'static str, String)> {
    let forms = name_forms(&person.name);
    match &person.latin_name {
        Some(latin) if forms.is_empty() => name_forms(latin),
        _ => forms,
    }
}

impl CardModule {
    pub(crate) async fn request_card(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::Request>,
        request: RequestRequest,
    ) -> Result<RequestResponse, Fault> {
        let once = Once::of(admitted, &clean(&request)?)?;
        let asks = person(admitted)?;
        let first = {
            let once = once.clone();
            transaction(ctx, "card.Request", move |tx| {
                let once = once.clone();
                Box::pin(async move { once.answered::<RequestResponse>(tx).await })
            })
            .await?
        };
        if let Some(first) = first {
            return Ok(first);
        }
        let draft = self.draft(asks, &request).await?;
        let (answer, id) = {
            let module = self.clone();
            transaction(ctx, "card.Request", move |tx| {
                let (module, once, draft) = (module.clone(), once.clone(), draft.clone());
                Box::pin(async move { module.store_request(tx, &once, draft).await })
            })
            .await?
        };
        if let Some(id) = id {
            self.advance(ctx, &id).await?;
            let row = self.card_now(ctx, &id).await?;
            return message(json!({ "card": row.view()? }));
        }
        Ok(answer)
    }

    pub(crate) async fn card_now(&self, ctx: &mut Context, id: &str) -> Result<Row, Fault> {
        let id = id.to_owned();
        transaction(ctx, "card.Sweep", move |tx| {
            let id = id.clone();
            Box::pin(async move { read(tx, &id).await })
        })
        .await
    }

    /// Everything that can be checked before the card is stored.
    async fn draft(&self, asks: PartyId, request: &RequestRequest) -> Result<Draft, Fault> {
        let parts = &self.parts;
        let holder = request.for_party_id.unwrap_or(asks);
        if holder != asks && !parts.parties.is_guardian(asks, holder).await {
            return Err(not_found());
        }
        let facts = parts.parties.person(holder).await.ok_or_else(not_found)?;
        if facts.child && holder == asks {
            return Err(refused(CardError::GuardianOnly));
        }
        let kind = request.kind.code();
        let form = request.form.code();
        let product = parts.products.all().into_iter().find(|p| {
            p.code == request.product_code.as_str()
                && p.kind == kind
                && p.forms.iter().any(|f| f == form)
                && p.min_level <= facts.level
        });
        let product = product.ok_or_else(|| refused(CardError::CardNotOffered))?;
        let funding_ref = request.funding_ref.to_string();
        let funding = parts.products.funding(&funding_ref).await;
        let funding = funding.filter(|f| f.owner == holder || f.owner == asks);
        let funding = funding.ok_or_else(|| refused(CardError::CardNotOffered))?;
        if request.fee != product.fee && request.fee.is_some() {
            return Err(refused(CardError::CardNotOffered));
        }
        let name_form = request.name_form.as_str();
        if !forms_of(&facts).iter().any(|(code, _)| *code == name_form) {
            return Err(refused(CardError::NameOnCard));
        }
        let address = request.delivery_address_ref.as_ref().map(|a| a.as_str().to_owned());
        let branch = request.delivery_branch_code.as_ref().map(|b| b.as_str().to_owned());
        self.delivery_place(asks, holder, form, address.as_deref(), branch.as_deref())
            .await?;
        let row = Row {
            id: CardId::new(&*parts.clock, &*parts.random).to_string(),
            holder: holder.to_string(),
            controller: (holder != asks).then(|| asks.to_string()),
            kind: kind.to_owned(),
            form: form.to_owned(),
            product_code: product.code.clone(),
            design_code: request.design_code.as_str().to_owned(),
            name_form: name_form.to_owned(),
            funding_ref,
            currency: funding.currency.code().to_owned(),
            address_ref: address,
            branch_code: branch,
            state: "requested".to_owned(),
            fee_minor: product.fee.map(|fee| fee.minor_units()),
            fee_state: if product.fee.is_some() { "due" } else { "none" }.to_owned(),
            created_ms: self.now_ms(),
            ..Row::default()
        };
        if product.fee.is_some_and(|fee| fee.currency() != funding.currency) {
            return Err(refused(CardError::CardNotOffered));
        }
        Ok(Draft {
            row,
            controls: first_controls(&product),
        })
    }

    /// A physical card goes to a verified address or a branch, and nowhere else (`CRD-012`).
    pub(crate) async fn delivery_place(
        &self,
        asks: PartyId,
        holder: PartyId,
        form: &str,
        address: Option<&str>,
        branch: Option<&str>,
    ) -> Result<(), Fault> {
        let parties = &self.parts.parties;
        let fits = match (form == "physical", address, branch) {
            (false, None, None) => true,
            (true, Some(address), None) => {
                parties.verified_address(holder, address).await
                    || (asks != holder && parties.verified_address(asks, address).await)
            }
            (true, None, Some(branch)) => parties.branch(branch).await,
            _ => false,
        };
        if fits {
            Ok(())
        } else {
            Err(refused(CardError::DeliveryPlace))
        }
    }

    /// Stores the card, counted against the largest number. Answers with the first answer of the
    /// key, or with the ID of the new card.
    async fn store_request(
        &self,
        tx: &mut Tx<'_>,
        once: &Once,
        draft: Draft,
    ) -> Result<(RequestResponse, Option<String>), Fault> {
        if let Some(first) = once.answered(tx).await? {
            return Ok((first, None));
        }
        let Draft { row, controls } = draft;
        tx.optional::<LockHolder>((&row.holder,)).await?;
        let live = tx.optional::<CountLive>((&row.holder,)).await?;
        if live.map_or(0, |count| count.0) >= self.settings().max_per_person {
            return Err(refused(CardError::CardCount));
        }
        insert(tx, &row).await?;
        save_controls(tx, &row.id, &controls).await?;
        let stored = lock(tx, &row.id).await?;
        let stored = approve(tx, stored).await?;
        let answer = message(json!({ "card": stored.view()? }))?;
        let answer = once.answer(tx, answer).await?;
        Ok((answer, Some(stored.id)))
    }

    /// Takes a card as far as it can go: fee, order at the processor.
    pub(crate) async fn advance(&self, ctx: &mut Context, id: &str) -> Result<(), Fault> {
        let row = self.card_now(ctx, id).await?;
        if row.state == "requested" {
            let fee = row.fee_minor.map(|minor| fee_of(&row, minor)).transpose()?;
            let Some(fee) = fee else { return Ok(()) };
            let money = &self.parts.money;
            if !money.reserve_fee(row.card_id()?, &row.funding_ref, fee).await {
                return Ok(());
            }
            let id = id.to_owned();
            transaction(ctx, "card.Request", move |tx| {
                let id = id.clone();
                Box::pin(async move {
                    let mut row = lock(tx, &id).await?;
                    if row.state == "requested" {
                        "reserved".clone_into(&mut row.fee_state);
                        approve(tx, row).await?;
                    }
                    Ok(())
                })
            })
            .await?;
        }
        self.order(ctx, id).await
    }

    /// Orders an approved card; the card ID is the key at the processor (`CRD-014`).
    async fn order(&self, ctx: &mut Context, id: &str) -> Result<(), Fault> {
        let row = self.card_now(ctx, id).await?;
        if row.state != "approved" {
            return Ok(());
        }
        let holder = PartyId::parse(&row.holder).map_err(|_| Fault::Damaged("holder"))?;
        let Some(facts) = self.parts.parties.person(holder).await else {
            return Ok(());
        };
        let name = forms_of(&facts).into_iter().find(|(c, _)| *c == row.name_form);
        let Some((_, name_on_card)) = name else {
            return Ok(());
        };
        let replaces = match &row.replaces_id {
            Some(old) => self.card_now(ctx, old).await?.processor_ref,
            None => None,
        };
        let order = Issue {
            key: row.card_id()?,
            kind: row.kind.clone(),
            form: row.form.clone(),
            product: row.product_code.clone(),
            design: row.design_code.clone(),
            holder,
            name_on_card,
            funding: row.funding_ref.clone(),
            address_ref: row.address_ref.clone(),
            branch_code: row.branch_code.clone(),
            replaces,
        };
        let said = self.parts.processor.issue(&order).await;
        self.issued(ctx, id, said).await
    }

    async fn issued(&self, ctx: &mut Context, id: &str, said: Said<Issued>) -> Result<(), Fault> {
        if said == Said::Unconfirmed {
            return Ok(());
        }
        let (module, id) = (self.clone(), id.to_owned());
        let now = self.now_ms();
        let book = {
            let id = id.clone();
            transaction(ctx, "card.Request", move |tx| {
                let (module, id, said) = (module.clone(), id.clone(), said.clone());
                Box::pin(async move { module.take_issue(tx, &id, said, now).await })
            })
            .await?
        };
        if book && self.parts.money.book_fee(card_id(&id)?).await {
            transaction(ctx, "card.Request", move |tx| {
                let id = id.clone();
                Box::pin(async move {
                    let mut row = lock(tx, &id).await?;
                    if row.fee_state == "reserved" {
                        "booked".clone_into(&mut row.fee_state);
                        save(tx, &row).await?;
                    }
                    Ok(())
                })
            })
            .await?;
        }
        Ok(())
    }

    /// Writes what the processor answered; says whether the fee is now to be booked.
    async fn take_issue(
        &self,
        tx: &mut Tx<'_>,
        id: &str,
        said: Said<Issued>,
        now: i64,
    ) -> Result<bool, Fault> {
        let mut row = lock(tx, id).await?;
        let late = row.state == "cancelled" && row.processor_ref.is_none();
        if row.state != "approved" && !late {
            return Ok(false);
        }
        let Said::Done(issued) = said else {
            if !late {
                end(tx, &mut row, "cancelled", "processor", now).await?;
            }
            return Ok(false);
        };
        row.connector = Some(issued.connector);
        row.processor_ref = Some(issued.card_ref);
        row.last_four = Some(issued.last_four);
        row.scheme = Some(issued.scheme);
        row.expiry_month = Some(issued.expiry_month);
        if late {
            row.state_unsent = true;
            save(tx, &row).await?;
            return Ok(false);
        }
        let physical = row.form == "physical";
        if physical {
            "producing".clone_into(&mut row.state);
        } else {
            "active".clone_into(&mut row.state);
            row.activated_ms = Some(now);
        }
        let row = save(tx, &row).await?;
        let card = json!({
            "cardId": row.id, "kind": format!("CARD_KIND_{}", row.kind.to_ascii_uppercase()),
            "form": format!("CARD_FORM_{}", row.form.to_ascii_uppercase()),
            "maskedCard": format!("•••• {}", row.last_four.as_deref().unwrap_or_default()),
        });
        tell(tx, &row.id, CardEvent::Issued, card).await?;
        if !physical {
            let data = json!({ "cardId": row.id });
            tell(tx, &row.id, CardEvent::Activated, data).await?;
            self.retire_replaced(tx, &row, now).await?;
        }
        Ok(row.fee_state == "reserved")
    }
}

/// A new card before it is stored.
#[derive(Clone)]
struct Draft {
    row: Row,
    controls: Controls,
}

fn card_id(id: &str) -> Result<CardId, Fault> {
    CardId::parse(id).map_err(|_| Fault::Damaged("card"))
}

fn fee_of(row: &Row, minor: i64) -> Result<kit_money::Money, Fault> {
    let currency = kit_money::Currency::parse(&row.currency);
    let currency = currency.map_err(|_| Fault::Damaged("currency"))?;
    Ok(kit_money::Money::new(currency, minor))
}

fn first_controls(product: &Product) -> Controls {
    Controls {
        switches: product.switches,
        blocked: product.blocked_categories.clone(),
        limits: product.maximum,
        ..Controls::default()
    }
}

/// A requested card with nothing left to pay is approved.
async fn approve(tx: &mut Tx<'_>, mut row: Row) -> Result<Row, Fault> {
    if row.state == "requested" && ["none", "reserved"].contains(&row.fee_state.as_str()) {
        "approved".clone_into(&mut row.state);
        return save(tx, &row).await;
    }
    Ok(row)
}

/// Ends a locked card: its fee reservation ends, and the processor is told where it knows it.
pub(crate) async fn end(
    tx: &mut Tx<'_>,
    row: &mut Row,
    state: &str,
    reason: &str,
    now: i64,
) -> Result<(), Fault> {
    state.clone_into(&mut row.state);
    row.closed_ms = Some(now);
    row.state_unsent = row.processor_ref.is_some() && reason != "processor";
    if ["due", "reserved"].contains(&row.fee_state.as_str()) {
        "releasing".clone_into(&mut row.fee_state);
    }
    *row = save(tx, row).await?;
    if state == "cancelled" {
        let data = json!({ "cardId": row.id, "reason": reason });
        tell(tx, &row.id, CardEvent::Cancelled, data).await?;
    }
    Ok(())
}
