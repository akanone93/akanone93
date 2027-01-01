// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Controls and limits (`CRD-030` to `CRD-035`): restricting needs a session and counts at
//! once, widening needs an approval and, for a card of the processor, its confirmation.

use kit_contract::{Admitted, Approval, Declared};
use kit_db::{Context, Tx};
use kit_errors::GeneralError;
use kit_ids::PartyId;
use kit_money::{Currency, Money};
use serde_json::{Value, json};

use crate::debts::refuse_in_debt;
use crate::policy::{Change, SWITCHES, controls_view, delay, for_processor, meet, settle, target};

use crate::life::own;
use crate::module::{CardModule, clean, person, transaction};
use crate::ports::Said;
use crate::store::{
    Controls, Fault, Once, Row, controls, message, refused, save, save_controls, tell,
};
use crate::{
    CardError, CardEvent, SetControlsRequest, SetControlsResponse, SetLimitsRequest,
    SetLimitsResponse, op,
};

/// Where a change stands after the first transaction.
enum Step<A> {
    Over(A),
    /// The widening waits for the processor.
    Confirm(Box<Row>, Box<Controls>, i64),
}

fn currency_of(row: &Row) -> Result<Currency, Fault> {
    Currency::parse(&row.currency).map_err(|_| Fault::Damaged("currency"))
}

impl CardModule {
    pub(crate) fn maximum_of(&self, row: &Row) -> [Option<i64>; 3] {
        let products = self.parts.products.all();
        let product = products.into_iter().find(|p| p.code == row.product_code);
        product.map_or([Some(0); 3], |p| p.maximum)
    }

    pub(crate) async fn change_controls(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::SetControls>,
        request: SetControlsRequest,
    ) -> Result<SetControlsResponse, Fault> {
        let written = clean(&request)?;
        let texts =
            |list: Vec<kit_contract::Code>| list.iter().map(|c| c.as_str().to_owned()).collect();
        let temporary = request.temporary.map(|t| {
            let one =
                |e: &crate::CardTemporary| (e.control.as_str().to_owned(), e.ends_at.unix_millis());
            t.entries.iter().map(one).collect()
        });
        let change = Change {
            switches: [
                request.online,
                request.abroad,
                request.contactless,
                request.cash_machine,
                request.magnetic_stripe,
            ],
            blocked: request.blocked_categories.map(|list| texts(list.codes)),
            regions: request
                .regions
                .map(|list| list.codes.iter().map(|c| c.as_str().to_owned()).collect()),
            temporary,
            merchants: request
                .blocked_merchants
                .map(|list| list.refs.iter().map(|r| r.as_str().to_owned()).collect()),
            limits: None,
            currencies: Vec::new(),
        };
        let etag = request.etag.map(|e| e.as_str().to_owned());
        self.change(
            ctx,
            admitted,
            &written,
            request.card_id,
            etag,
            change,
            "card.SetControls",
        )
        .await
    }

    pub(crate) async fn change_limits(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::SetLimits>,
        request: SetLimitsRequest,
    ) -> Result<SetLimitsResponse, Fault> {
        let written = clean(&request)?;
        let limits = [
            request.limit_payment,
            request.limit_day,
            request.limit_month,
        ];
        if limits.iter().flatten().any(|m| m.minor_units() < 0) {
            return Err(GeneralError::InvalidRequest { field: "limit" }.into());
        }
        let currencies = limits
            .iter()
            .flatten()
            .map(|m| m.currency().code().to_owned());
        let change = Change {
            currencies: currencies.collect(),
            limits: Some(limits.map(|m| m.map(Money::minor_units))),
            ..Change::default()
        };
        let etag = request.etag.map(|e| e.as_str().to_owned());
        self.change(
            ctx,
            admitted,
            &written,
            request.card_id,
            etag,
            change,
            "card.SetLimits",
        )
        .await
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "one call for both operations of §6"
    )]
    async fn change<O, A>(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<O>,
        written: &Value,
        card: kit_ids::CardId,
        etag: Option<String>,
        change: Change,
        operation: &'static str,
    ) -> Result<A, Fault>
    where
        O: Declared + Send + Sync + 'static,
        A: kit_contract::Wire + Clone + Send + 'static,
    {
        let once = Once::of(admitted, written)?;
        let party = person(admitted)?;
        let current = self.card_now(ctx, &card.to_string()).await?;
        let may_widen = current.controller.is_none() || self.guards(&current, party).await?;
        let module = self.clone();
        let step = {
            let once = once.clone();
            transaction(&self.boundaries, ctx, operation, move |tx| {
                let (module, once, admitted) = (module.clone(), once.clone(), admitted);
                let (etag, change) = (etag.clone(), change.clone());
                Box::pin(async move {
                    if let Some(first) = once.answered::<A>(tx).await? {
                        return Ok(Step::Over(first));
                    }
                    let row = own(tx, admitted, card).await?;
                    row.unchanged(etag.as_deref())?;
                    module
                        .apply(tx, &once, admitted, row, &change, may_widen)
                        .await
                })
            })
            .await?
        };
        let answer = match step {
            Step::Over(answer) => answer,
            Step::Confirm(row, wanted, version) => {
                return self
                    .confirm(ctx, once, *row, *wanted, version, operation)
                    .await;
            }
        };
        self.push_controls(ctx, &card.to_string()).await?;
        Ok(answer)
    }

    /// Checks a change and stores what of it restricts; a widening of a card of this module too.
    async fn apply<O: Declared, A: kit_contract::Wire>(
        &self,
        tx: &mut Tx<'_>,
        once: &Once,
        admitted: &Admitted<O>,
        mut row: Row,
        change: &Change,
        may_widen: bool,
    ) -> Result<Step<A>, Fault> {
        if row.is_final() {
            return Err(refused(CardError::CardState));
        }
        let (now, settings) = (self.now_ms(), self.settings());
        let mut old = controls(tx, &row.id).await?;
        settle(&mut old, now);
        let mut wanted = target(&old, change);
        self.within_bounds(&row, change, &wanted, now)?;
        let restricted = meet(&old, &wanted);
        let widens = restricted != wanted;
        if widens {
            admitted.demand(&[Approval::Approve])?;
            refuse_in_debt(tx, &row.holder).await?;
            if !may_widen {
                return Err(refused(CardError::GuardianOnly));
            }
        }
        delay(&old, &mut wanted, &settings, now);
        if widens && wanted == old {
            return Err(refused(CardError::SwitchOnWaiting));
        }
        let ask = widens && row.kind != "wallet" && row.processor_ref.is_some();
        let stored = if ask { restricted } else { wanted.clone() };
        save_controls(tx, &row.id, &stored).await?;
        // Of a prepaid card the processor needs them only where it may decide alone.
        if row.processor_ref.is_some() && (row.kind != "wallet" || settings.stand_in_day_max > 0) {
            row.controls_unsent = true;
            row = save(tx, &row).await?;
        }
        if ask {
            let version = row.version;
            return Ok(Step::Confirm(Box::new(row), Box::new(wanted), version));
        }
        self.changed(tx, once, &row, &old, &stored)
            .await
            .map(Step::Over)
    }

    fn within_bounds(
        &self,
        row: &Row,
        change: &Change,
        wanted: &Controls,
        now: i64,
    ) -> Result<(), Fault> {
        let longest = self.settings().temporary_max.as_millis();
        let longest = now.saturating_add(i64::try_from(longest).unwrap_or(i64::MAX));
        if change.currencies.iter().any(|c| *c != row.currency) {
            return Err(GeneralError::InvalidRequest { field: "limit" }.into());
        }
        let bad =
            change.temporary.iter().flatten().any(|(name, end)| {
                !SWITCHES.contains(&name.as_str()) || *end <= now || *end > longest
            });
        let lists = [&wanted.blocked, &wanted.regions, &wanted.merchants];
        if bad || lists.iter().any(|l| l.len() > 200) || wanted.temporary.len() > 5 {
            return Err(GeneralError::InvalidRequest { field: "controls" }.into());
        }
        let maximum = self.maximum_of(row);
        for (limit, most) in change.limits.iter().flatten().zip(maximum) {
            if let (Some(limit), Some(most)) = (limit, most)
                && *limit > most
            {
                let currency = currency_of(row)?;
                let maximum = Money::new(currency, most);
                return Err(refused(CardError::CardLimitMax { maximum }));
            }
        }
        Ok(())
    }

    async fn changed<A: kit_contract::Wire>(
        &self,
        tx: &mut Tx<'_>,
        once: &Once,
        row: &Row,
        old: &Controls,
        new: &Controls,
    ) -> Result<A, Fault> {
        let mut codes: Vec<&str> = SWITCHES
            .iter()
            .zip(old.switches.iter().zip(new.switches))
            .filter(|(_, (a, b))| **a != *b)
            .map(|(name, _)| *name)
            .collect();
        let others = [
            (
                "categories",
                old.blocked != new.blocked || old.unlocks != new.unlocks,
            ),
            ("regions", old.regions != new.regions),
            ("temporary", old.temporary != new.temporary),
            ("merchants", old.merchants != new.merchants),
            ("limits", old.limits != new.limits),
        ];
        codes.extend(others.iter().filter(|o| o.1).map(|o| o.0));
        let who = if row.controller.is_some() {
            "guardian"
        } else {
            "holder"
        };
        let data = json!({ "cardId": row.id, "controlCodes": codes, "who": who });
        tell(tx, &row.id, CardEvent::ControlsChanged, data).await?;
        let view = controls_view(row, new, self.maximum_of(row))?;
        let answer = message(json!({ "card": row.view()?, "controls": view }))?;
        once.answer(tx, answer).await
    }

    /// A widening of a card of the processor counts only once it is confirmed (`CRD-032`).
    async fn confirm<A: kit_contract::Wire + Send + 'static>(
        &self,
        ctx: &mut Context,
        once: Once,
        row: Row,
        wanted: Controls,
        version: i64,
        operation: &'static str,
    ) -> Result<A, Fault> {
        let card_ref = row.processor_ref.as_deref().ok_or(Fault::Damaged("card"))?;
        let processor = &self.parts.processor;
        let said = processor
            .set_controls(
                card_ref,
                &for_processor(&wanted, currency_of(&row)?, self.stand_in_of(&row)),
            )
            .await;
        if said != Said::Done(()) {
            self.push_controls(ctx, &row.id).await?;
            return Err(refused(CardError::ProcessorUnavailable));
        }
        let (module, id) = (self.clone(), row.id.clone());
        let done = transaction(&self.boundaries, ctx, operation, move |tx| {
            let (module, once, id) = (module.clone(), once.clone(), id.clone());
            let wanted = wanted.clone();
            Box::pin(async move {
                if let Some(first) = once.answered::<A>(tx).await? {
                    return Ok(Some(first));
                }
                let mut row = crate::store::lock(tx, &id).await?;
                if row.version != version {
                    // The processor may hold the widening: it gets the stored controls again.
                    row.controls_unsent = true;
                    save(tx, &row).await?;
                    return Ok(None);
                }
                let old = controls(tx, &id).await?;
                save_controls(tx, &id, &wanted).await?;
                module
                    .changed(tx, &once, &row, &old, &wanted)
                    .await
                    .map(Some)
            })
        })
        .await?;
        if let Some(answer) = done {
            return Ok(answer);
        }
        self.push_controls(ctx, &row.id).await?;
        Err(GeneralError::ChangedMeanwhile.into())
    }

    /// Whether this person controls the card and is still the guardian of its holder.
    pub(crate) async fn guards(&self, row: &Row, party: PartyId) -> Result<bool, Fault> {
        if row.controller.as_deref() != Some(party.to_string().as_str()) {
            return Ok(false);
        }
        let child = PartyId::parse(&row.holder).map_err(|_| Fault::Damaged("holder"))?;
        Ok(self.parts.parties.is_guardian(party, child).await)
    }

    /// Gives the processor the stored controls. While something still ends or waits, the card
    /// stays marked, so that the processor hears of it in time.
    /// The stand-in limits that the processor gets for this card (`CRD-049`).
    pub(crate) fn stand_in_of(&self, row: &Row) -> [i64; 2] {
        let settings = self.settings();
        if row.state == "active" {
            [settings.stand_in_payment_max, settings.stand_in_day_max]
        } else {
            [0, 0]
        }
    }

    pub(crate) async fn push_controls(&self, ctx: &mut Context, id: &str) -> Result<(), Fault> {
        let row = self.card_now(ctx, id).await?;
        let Some(card_ref) = row.processor_ref.clone().filter(|_| row.controls_unsent) else {
            return Ok(());
        };
        let card = id.to_owned();
        let mut stored = transaction(&self.boundaries, ctx, "card.Sweep", move |tx| {
            let card = card.clone();
            Box::pin(async move { controls(tx, &card).await })
        })
        .await?;
        settle(&mut stored, self.now_ms());
        let processor = &self.parts.processor;
        if processor
            .set_controls(
                &card_ref,
                &for_processor(&stored, currency_of(&row)?, self.stand_in_of(&row)),
            )
            .await
            != Said::Done(())
        {
            return Ok(());
        }
        if !stored.temporary.is_empty() || !stored.unlocks.is_empty() {
            return Ok(());
        }
        let (id, version) = (id.to_owned(), row.version);
        transaction(&self.boundaries, ctx, "card.Sweep", move |tx| {
            let id = id.clone();
            Box::pin(async move {
                let mut row = crate::store::lock(tx, &id).await?;
                if row.version == version {
                    row.controls_unsent = false;
                    save(tx, &row).await?;
                }
                Ok(())
            })
        })
        .await
    }
}
