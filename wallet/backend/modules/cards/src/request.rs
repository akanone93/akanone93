// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Request and delivery (`CRD-010` to `CRD-018`).

use kit_contract::Admitted;
use kit_db::{Context, Tx};
use kit_ids::{CardId, PartyId};
use serde_json::{Value, json};

use crate::debts::refuse_in_debt;
use crate::module::{CardModule, clean, person, transaction};
use crate::ports::{Funding, Issue, Issued, Person, Product, Replaced, Said};
use crate::queries::{CountLive, LockHolder};
use crate::store::{
    Controls, Fault, Once, Row, Stored, insert, lock, lock_with_replaced, message, moment,
    not_found, read, refused, save, save_controls, tell,
};
use crate::text::{holds_card_number, name_forms};
use crate::{CardError, CardEvent, RequestRequest, RequestResponse, op};

/// The forms of the name of a person, from the Latin form where the name has other letters.
pub(crate) fn forms_of(person: &Person) -> Vec<(&'static str, String)> {
    let forms = name_forms(&person.name);
    match &person.latin_name {
        Some(latin) if forms.is_empty() => name_forms(latin),
        _ => forms,
    }
}

/// Why a card gets a successor that was made at this moment: for a card that still works, its
/// end is near or it is damaged.
fn replaced_because(old: &Row, made_ms: i64) -> Result<&'static str, Fault> {
    const NEAR: i64 = 120 * 86_400_000;
    let near = moment(made_ms.saturating_add(NEAR))?;
    let near = near.get(..7).unwrap_or_default();
    Ok(match old.block_reason.as_deref() {
        Some("lost") => "lost",
        Some("stolen") => "stolen",
        _ if old.expiry_month.as_deref().is_some_and(|m| m <= near) => "renewal",
        _ => "damaged",
    })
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
        let mut stored = {
            let once = once.clone();
            transaction(&self.boundaries, ctx, "card.Request", move |tx| {
                let once = once.clone();
                Box::pin(async move { once.stored::<RequestResponse>(tx).await })
            })
            .await?
        };
        if matches!(stored, Stored::New) {
            let draft = self.draft(asks, &request).await?;
            let (module, once) = (self.clone(), once.clone());
            stored = transaction(&self.boundaries, ctx, "card.Request", move |tx| {
                let (module, once, draft) = (module.clone(), once.clone(), draft.clone());
                Box::pin(async move { module.store_request(tx, &once, draft).await })
            })
            .await?;
        }
        let id = match stored {
            Stored::Answered(first) => return Ok(*first),
            Stored::Pending(id) => id,
            Stored::New => return Err(Fault::Damaged("key")),
        };
        self.advance(ctx, &id).await?;
        transaction(&self.boundaries, ctx, "card.Request", move |tx| {
            let (once, id) = (once.clone(), id.clone());
            Box::pin(async move {
                let row = read(tx, &id).await?;
                once.finalise(tx, message(json!({ "card": row.view()? }))?)
                    .await
            })
        })
        .await
    }

    pub(crate) async fn card_now(&self, ctx: &mut Context, id: &str) -> Result<Row, Fault> {
        let id = id.to_owned();
        transaction(&self.boundaries, ctx, "card.Sweep", move |tx| {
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
        let (product, funding) = self.offered(asks, holder, facts.level, request).await?;
        let name_form = request.name_form.as_str();
        if !forms_of(&facts).iter().any(|(code, _)| *code == name_form) {
            return Err(refused(CardError::NameOnCard));
        }
        let address = request
            .delivery_address_ref
            .as_ref()
            .map(|a| a.as_str().to_owned());
        let branch = request
            .delivery_branch_code
            .as_ref()
            .map(|b| b.as_str().to_owned());
        let form = request.form.code();
        self.delivery_place(asks, holder, form, address.as_deref(), branch.as_deref())
            .await?;
        let row = Row {
            id: CardId::new(&*parts.clock, &*parts.random).to_string(),
            holder: holder.to_string(),
            controller: (holder != asks).then(|| asks.to_string()),
            kind: product.kind.clone(),
            form: form.to_owned(),
            product_code: product.code.clone(),
            design_code: request.design_code.as_str().to_owned(),
            name_form: name_form.to_owned(),
            funding_ref: request.funding_ref.to_string(),
            currency: funding.currency.code().to_owned(),
            address_ref: address,
            branch_code: branch,
            state: "requested".to_owned(),
            fee_minor: product.fee.map(kit_money::Money::minor_units),
            fee_state: if product.fee.is_some() { "due" } else { "none" }.to_owned(),
            created_ms: self.now_ms(),
            ..Row::default()
        };
        Ok(Draft {
            row,
            controls: first_controls(&product),
        })
    }

    /// The product and the funding, as far as they are offered to this person.
    async fn offered(
        &self,
        asks: PartyId,
        holder: PartyId,
        level: u8,
        request: &RequestRequest,
    ) -> Result<(Product, Funding), Fault> {
        let not_offered = || refused(CardError::CardNotOffered);
        let products = &self.parts.products;
        let product = products.all().into_iter().find(|p| {
            p.code == request.product_code.as_str()
                && p.kind == request.kind.code()
                && p.forms.iter().any(|f| f == request.form.code())
                && p.min_level <= level
        });
        let product = product.ok_or_else(not_offered)?;
        let funding = products.funding(&request.funding_ref.to_string()).await;
        let funding = funding.filter(|f| f.owner == holder || f.owner == asks);
        let funding = funding.ok_or_else(not_offered)?;
        // The fee that the person has approved is the fee of the product, shown before (CRD-013).
        let foreign = product
            .fee
            .is_some_and(|fee| fee.currency() != funding.currency);
        if request.fee != product.fee || foreign {
            return Err(not_offered());
        }
        Ok((product, funding))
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

    /// Stores the card, counted against the largest number. The key is taken with the ID of the
    /// card, so that a repeat goes on with this card and never makes a second one (`CRD-014`).
    async fn store_request(
        &self,
        tx: &mut Tx<'_>,
        once: &Once,
        draft: Draft,
    ) -> Result<Stored<RequestResponse>, Fault> {
        let stored = once.stored(tx).await?;
        if !matches!(stored, Stored::New) {
            return Ok(stored);
        }
        let Draft { row, controls } = draft;
        tx.optional::<LockHolder>((&row.holder,)).await?;
        refuse_in_debt(tx, &row.holder).await?;
        let live = tx.optional::<CountLive>((&row.holder,)).await?;
        if live.map_or(0, |count| count.0) >= self.settings().max_per_person {
            return Err(refused(CardError::CardCount));
        }
        insert(tx, &row).await?;
        save_controls(tx, &row.id, &controls).await?;
        let stored = lock(tx, &row.id).await?;
        approve(tx, stored).await?;
        once.pending(tx, &row.id).await?;
        Ok(Stored::Pending(row.id))
    }

    /// Takes a card as far as it can go: fee reserved, order at the processor, fee booked,
    /// controls given. Every step may run again.
    pub(crate) async fn advance(&self, ctx: &mut Context, id: &str) -> Result<(), Fault> {
        let row = self.card_now(ctx, id).await?;
        if row.state == "requested" && !self.reserve(ctx, &row).await? {
            return Ok(());
        }
        self.order(ctx, id).await?;
        self.book(ctx, id).await?;
        self.push_controls(ctx, id).await
    }

    async fn reserve(&self, ctx: &mut Context, row: &Row) -> Result<bool, Fault> {
        let Some(minor) = row.fee_minor else {
            return Ok(false);
        };
        let fee = fee_of(row, minor)?;
        let money = &self.parts.money;
        if !money
            .reserve_fee(row.card_id()?, &row.funding_ref, fee)
            .await
        {
            return Ok(false);
        }
        let id = row.id.clone();
        transaction(&self.boundaries, ctx, "card.Request", move |tx| {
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
        Ok(true)
    }

    /// The fee is booked once the processor has accepted the card (`CRD-013`).
    async fn book(&self, ctx: &mut Context, id: &str) -> Result<(), Fault> {
        let row = self.card_now(ctx, id).await?;
        let accepted = row.processor_ref.is_some() && row.fee_state == "reserved";
        if !accepted || !self.parts.money.book_fee(row.card_id()?).await {
            return Ok(());
        }
        let id = row.id;
        transaction(&self.boundaries, ctx, "card.Request", move |tx| {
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
        .await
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
        let name = forms_of(&facts)
            .into_iter()
            .find(|(c, _)| *c == row.name_form);
        let Some((_, name_on_card)) = name else {
            return Ok(());
        };
        let replaces = match &row.replaces_id {
            Some(old) => {
                let old = self.card_now(ctx, old).await?;
                let reason = replaced_because(&old, row.created_ms)?;
                old.processor_ref
                    .map(|card_ref| Replaced { card_ref, reason })
            }
            None => None,
        };
        let controller = row.controller.as_deref().map(PartyId::parse).transpose();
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
            controller: controller.map_err(|_| Fault::Damaged("controller"))?,
            replaces,
        };
        let said = self.parts.processor.issue(&order).await;
        self.issued(ctx, id, said).await
    }

    async fn issued(&self, ctx: &mut Context, id: &str, said: Said<Issued>) -> Result<(), Fault> {
        let hostile = match &said {
            Said::Unconfirmed => return Ok(()),
            Said::Refused => false,
            Said::Done(issued) => {
                let texts = [&issued.card_ref, &issued.scheme, &issued.connector];
                texts
                    .iter()
                    .any(|t| holds_card_number(&Value::String((*t).clone())))
            }
        };
        if hostile {
            // A card number from outside is not stored anywhere (CRD-001).
            self.parts.alerts.raise("card.processorData", id);
            return Ok(());
        }
        let (module, id, now) = (self.clone(), id.to_owned(), self.now_ms());
        transaction(&self.boundaries, ctx, "card.Request", move |tx| {
            let (module, id, said) = (module.clone(), id.clone(), said.clone());
            Box::pin(async move { module.take_issue(tx, &id, said, now).await })
        })
        .await
    }

    /// Writes what the processor answered.
    async fn take_issue(
        &self,
        tx: &mut Tx<'_>,
        id: &str,
        said: Said<Issued>,
        now: i64,
    ) -> Result<(), Fault> {
        let mut row = lock_with_replaced(tx, id).await?;
        let late = row.state == "cancelled" && row.processor_ref.is_none();
        if row.state != "approved" && !late {
            return Ok(());
        }
        let Said::Done(issued) = said else {
            if !late {
                end(tx, &mut row, "cancelled", "processor", now).await?;
            }
            return Ok(());
        };
        row.connector = Some(issued.connector);
        row.processor_ref = Some(issued.card_ref);
        row.last_four = Some(issued.last_four);
        row.scheme = Some(issued.scheme);
        row.expiry_month = Some(issued.expiry_month);
        if late {
            row.state_unsent = true;
            save(tx, &row).await?;
            return Ok(());
        }
        // The processor decides for these cards, so it must have their controls (CRD-030).
        row.controls_unsent = row.kind != "wallet";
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
        });
        tell(tx, &row.id, CardEvent::Issued, card).await?;
        if !physical {
            let data = json!({ "cardId": row.id });
            tell(tx, &row.id, CardEvent::Activated, data).await?;
            self.retire_replaced(tx, &row, now).await?;
        }
        Ok(())
    }
}

/// A new card before it is stored.
#[derive(Clone)]
struct Draft {
    row: Row,
    controls: Controls,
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
    // Once the processor has accepted the card, the fee is booked and not given back.
    if row.processor_ref.is_none() && ["due", "reserved"].contains(&row.fee_state.as_str()) {
        "releasing".clone_into(&mut row.fee_state);
    }
    *row = save(tx, row).await?;
    if state == "cancelled" {
        let data = json!({ "cardId": row.id, "reason": reason });
        tell(tx, &row.id, CardEvent::Cancelled, data).await?;
    }
    Ok(())
}
