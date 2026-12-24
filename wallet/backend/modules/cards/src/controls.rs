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

use crate::life::own;
use crate::module::{CardModule, clean, person, transaction};
use crate::ports::{ProcessorControls, Said, Settings};
use crate::store::{
    Controls, Fault, Once, Row, controls, message, moment, refused, save, save_controls, tell,
};
use crate::{
    CardError, CardEvent, SetControlsRequest, SetControlsResponse, SetLimitsRequest,
    SetLimitsResponse, op,
};

/// The switches that a temporary permission can name, in the order of `Controls::switches`.
pub(crate) const SWITCHES: [&str; 5] = [
    "online",
    "abroad",
    "contactless",
    "cash_machine",
    "magnetic_stripe",
];

/// No country has this code: a list that would become empty must allow nothing, not all.
const NOWHERE: &str = "ZZ";

/// What a request wants to change.
#[derive(Clone, Default)]
struct Change {
    switches: [Option<bool>; 5],
    blocked: Option<Vec<String>>,
    regions: Option<Vec<String>>,
    temporary: Option<Vec<(String, i64)>>,
    merchants: Option<Vec<String>>,
    limits: Option<[Option<i64>; 3]>,
    /// The currencies that the limits were written in.
    currencies: Vec<String>,
}

fn sorted(mut list: Vec<String>) -> Vec<String> {
    list.sort();
    list.dedup();
    list
}

/// Ends what has ended: switch-ons whose time has come and permissions that are over.
pub(crate) fn settle(controls: &mut Controls, now: i64) {
    let due: Vec<String> = controls
        .unlocks
        .iter()
        .filter(|u| u.1 <= now)
        .map(|u| u.0.clone())
        .collect();
    controls.blocked.retain(|code| !due.contains(code));
    controls.unlocks.retain(|u| u.1 > now);
    controls.temporary.retain(|t| t.1 > now);
}

/// Whether the switch of this place is on now.
pub(crate) fn switched(controls: &Controls, place: usize) -> bool {
    let name = SWITCHES.get(place);
    controls.switches.get(place).copied().unwrap_or(false)
        || controls
            .temporary
            .iter()
            .any(|t| Some(&t.0.as_str()) == name)
}

/// The controls as the request wants them.
fn target(old: &Controls, change: &Change) -> Controls {
    let mut new = old.clone();
    for (place, (value, wanted)) in new.switches.iter_mut().zip(change.switches).enumerate() {
        let Some(wanted) = wanted else { continue };
        *value = wanted;
        if !wanted {
            // Switching off also ends a temporary permission for the same use.
            new.temporary
                .retain(|t| Some(&t.0.as_str()) != SWITCHES.get(place));
        }
    }
    new.blocked = sorted(change.blocked.clone().unwrap_or(new.blocked));
    new.regions = sorted(change.regions.clone().unwrap_or(new.regions));
    new.merchants = sorted(change.merchants.clone().unwrap_or(new.merchants));
    new.temporary = change.temporary.clone().unwrap_or(new.temporary);
    new.temporary.sort();
    new.limits = change.limits.unwrap_or(new.limits);
    let blocked = new.blocked.clone();
    new.unlocks.retain(|u| blocked.contains(&u.0));
    // A category that the request itself lists as blocked has no waiting switch-on: so the
    // holder cancels one at once (CRD-034).
    if let Some(listed) = &change.blocked {
        new.unlocks.retain(|u| !listed.contains(&u.0));
    }
    new
}

/// The stricter of two: everything that either forbids is forbidden.
fn meet(old: &Controls, new: &Controls) -> Controls {
    let mut met = new.clone();
    for (value, before) in met.switches.iter_mut().zip(old.switches) {
        *value &= before;
    }
    met.blocked = sorted([old.blocked.clone(), new.blocked.clone()].concat());
    met.merchants = sorted([old.merchants.clone(), new.merchants.clone()].concat());
    met.regions = match (old.regions.is_empty(), new.regions.is_empty()) {
        (true, _) => new.regions.clone(),
        (_, true) => old.regions.clone(),
        _ => {
            let both = |r: &&String| new.regions.contains(r);
            let both: Vec<String> = old.regions.iter().filter(both).cloned().collect();
            if both.is_empty() {
                vec![NOWHERE.to_owned()]
            } else {
                both
            }
        }
    };
    met.temporary = new
        .temporary
        .iter()
        .filter_map(|(name, end)| {
            let before = old.temporary.iter().find(|t| t.0 == *name)?;
            Some((name.clone(), (*end).min(before.1)))
        })
        .collect();
    for ((limit, before), after) in met.limits.iter_mut().zip(old.limits).zip(new.limits) {
        *limit = match (before, after) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        };
    }
    let blocked = met.blocked.clone();
    met.unlocks = old
        .unlocks
        .iter()
        .filter(|u| blocked.contains(&u.0))
        .cloned()
        .collect();
    met.unlocks.retain(|u| new.unlocks.contains(u));
    met
}

/// A delayed category stays blocked and gets the time from which it is switched on.
fn delay(old: &Controls, new: &mut Controls, settings: &Settings, now: i64) {
    let wait = i64::try_from(settings.unlock_delay.as_millis()).unwrap_or(i64::MAX);
    for code in &old.blocked {
        if new.blocked.contains(code) || !settings.delayed_categories.contains(code) {
            continue;
        }
        new.blocked.push(code.clone());
        let at = old.unlocks.iter().find(|u| u.0 == *code).map(|u| u.1);
        new.unlocks.retain(|u| u.0 != *code);
        new.unlocks
            .push((code.clone(), at.unwrap_or_else(|| now.saturating_add(wait))));
    }
    new.blocked = sorted(core::mem::take(&mut new.blocked));
}

/// The amounts of the controls in the currency of the card.
pub(crate) fn controls_view(
    row: &Row,
    controls: &Controls,
    maximum: [Option<i64>; 3],
) -> Result<Value, Fault> {
    let currency = Currency::parse(&row.currency).map_err(|_| Fault::Damaged("currency"))?;
    let money = |minor: Option<i64>| {
        minor.map(|m| json!({ "currencyCode": currency.code(), "minorUnits": m.to_string() }))
    };
    let on = |place: usize| controls.switches.get(place).copied().unwrap_or(false);
    let unlocks: Result<Vec<Value>, Fault> = controls
        .unlocks
        .iter()
        .map(|(code, at)| Ok(json!({ "code": code, "unlockAt": moment(*at)? })))
        .collect();
    let temporary: Result<Vec<Value>, Fault> = controls
        .temporary
        .iter()
        .map(|(name, end)| Ok(json!({ "control": name, "endsAt": moment(*end)? })))
        .collect();
    let [payment, day, month] = controls.limits;
    let [largest, largest_day, largest_month] = maximum;
    Ok(json!({
        "online": on(0), "abroad": on(1), "contactless": on(2), "cashMachine": on(3),
        "magneticStripe": on(4), "blockedCategories": controls.blocked,
        "categoryUnlock": unlocks?, "regions": controls.regions, "temporary": temporary?,
        "blockedMerchants": controls.merchants, "limitPayment": money(payment),
        "limitDay": money(day), "limitMonth": money(month), "maximumPayment": money(largest),
        "maximumDay": money(largest_day), "maximumMonth": money(largest_month),
    }))
}

fn for_processor(controls: &Controls) -> ProcessorControls {
    let mut switches = [false; 5];
    for (place, value) in switches.iter_mut().enumerate() {
        *value = switched(controls, place);
    }
    ProcessorControls {
        switches,
        limits: controls.limits,
        blocked_categories: controls.blocked.clone(),
        regions: controls.regions.clone(),
        blocked_merchants: controls.merchants.clone(),
    }
}

/// Where a change stands after the first transaction.
enum Step<A> {
    Over(A),
    /// The widening waits for the processor.
    Confirm(Box<Row>, Box<Controls>, i64),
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
            transaction(ctx, operation, move |tx| {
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
        if row.kind != "wallet" && row.processor_ref.is_some() {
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
                let currency = Currency::parse(&row.currency);
                let currency = currency.map_err(|_| Fault::Damaged("currency"))?;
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
            .set_controls(card_ref, &for_processor(&wanted))
            .await;
        if said != Said::Done(()) {
            self.push_controls(ctx, &row.id).await?;
            return Err(refused(CardError::ProcessorUnavailable));
        }
        let (module, id) = (self.clone(), row.id.clone());
        let done = transaction(ctx, operation, move |tx| {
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
    pub(crate) async fn push_controls(&self, ctx: &mut Context, id: &str) -> Result<(), Fault> {
        let row = self.card_now(ctx, id).await?;
        let Some(card_ref) = row.processor_ref.clone().filter(|_| row.controls_unsent) else {
            return Ok(());
        };
        let card = id.to_owned();
        let mut stored = transaction(ctx, "card.Sweep", move |tx| {
            let card = card.clone();
            Box::pin(async move { controls(tx, &card).await })
        })
        .await?;
        settle(&mut stored, self.now_ms());
        let processor = &self.parts.processor;
        if processor
            .set_controls(&card_ref, &for_processor(&stored))
            .await
            != Said::Done(())
        {
            return Ok(());
        }
        if !stored.temporary.is_empty() || !stored.unlocks.is_empty() {
            return Ok(());
        }
        let (id, version) = (id.to_owned(), row.version);
        transaction(ctx, "card.Sweep", move |tx| {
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
