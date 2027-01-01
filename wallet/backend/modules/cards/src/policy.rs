// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What a set of controls allows, and when one set is stricter than another (`CRD-031` to
//! `CRD-035`). Nothing here asks anybody or stores anything.

use kit_money::Currency;
use serde_json::{Value, json};

use crate::ports::{ProcessorControls, Settings};
use crate::store::{Controls, Fault, Row, moment};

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
pub(crate) struct Change {
    pub(crate) switches: [Option<bool>; 5],
    pub(crate) blocked: Option<Vec<String>>,
    pub(crate) regions: Option<Vec<String>>,
    pub(crate) temporary: Option<Vec<(String, i64)>>,
    pub(crate) merchants: Option<Vec<String>>,
    pub(crate) limits: Option<[Option<i64>; 3]>,
    /// The currencies that the limits were written in.
    pub(crate) currencies: Vec<String>,
}

pub(crate) fn sorted(mut list: Vec<String>) -> Vec<String> {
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
pub(crate) fn target(old: &Controls, change: &Change) -> Controls {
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
pub(crate) fn meet(old: &Controls, new: &Controls) -> Controls {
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
pub(crate) fn delay(old: &Controls, new: &mut Controls, settings: &Settings, now: i64) {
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

pub(crate) fn for_processor(
    controls: &Controls,
    currency: Currency,
    stand_in: [i64; 2],
) -> ProcessorControls {
    let mut switches = [false; 5];
    for (place, value) in switches.iter_mut().enumerate() {
        *value = switched(controls, place);
    }
    ProcessorControls {
        switches,
        currency,
        limits: controls.limits,
        blocked_categories: controls.blocked.clone(),
        regions: controls.regions.clone(),
        blocked_merchants: controls.merchants.clone(),
        stand_in,
    }
}
