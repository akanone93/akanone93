// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The facts of one act (`risk.md` §15). What cannot be known is not there (`RSK-015`).

use kit_contract::{Code, Country};
use kit_db::{At, Tx};
use kit_ids::Instant;
use kit_money::Money;

use crate::condition::{Facts, Lit, kind_of};
use crate::fault::Fault;
use crate::queries::{Counted, Feed, Marks, SignalValues};
use crate::release::InForce;
use crate::signals::{Per, Signal, signal};
use crate::{
    DecideRequest, RiskDecisionKind, RiskHint, RiskModule, RiskNetworkClass, RiskPayeeCheck,
    RiskScoreState, RiskStartedBy, Settings,
};

/// Who and what one act concerns, as texts.
pub(crate) struct Act {
    pub(crate) party: Option<String>,
    pub(crate) owner: Option<String>,
    pub(crate) payee: Option<String>,
    pub(crate) device: Option<String>,
    pub(crate) outlet: Option<String>,
    pub(crate) approvers: Vec<String>,
    /// The keyed hash of the account behind the payee.
    pub(crate) account: Option<String>,
    pub(crate) score: Option<u32>,
    pub(crate) score_state: RiskScoreState,
}

/// An entry that the act adds to the signals.
pub(crate) struct Entry {
    pub(crate) code: &'static str,
    pub(crate) key: String,
    pub(crate) amount: i64,
    pub(crate) value: String,
}

/// The facts and what was read with them.
pub(crate) struct Gathered {
    pub(crate) facts: Facts,
    /// The fields that the rules ask for.
    asked: Vec<String>,
    pub(crate) first_payment: Option<bool>,
    pub(crate) score: Option<u32>,
    pub(crate) now: Instant,
}

impl Act {
    /// Everything whose acts are decided one after the other.
    pub(crate) fn subjects(&self) -> Vec<String> {
        let own = [&self.party, &self.owner, &self.device];
        own.into_iter()
            .flatten()
            .chain(&self.approvers)
            .cloned()
            .collect()
    }

    pub(crate) fn entries(&self, request: &DecideRequest, first: Option<bool>) -> Vec<Entry> {
        let owner = self.owner.as_ref().or(self.party.as_ref());
        let (true, Some(owner), Some(amount)) = (moves_money(request.kind), owner, request.amount)
        else {
            return Vec::new();
        };
        let entry = |code, value: &str| Entry {
            code,
            key: owner.clone(),
            amount: amount.minor_units(),
            value: value.to_owned(),
        };
        let payee = self.payee.as_deref().unwrap_or_default();
        let mut entries = vec![entry("out", payee)];
        if self.payee.is_some() && first != Some(false) {
            entries.push(entry("out_new_payees", payee));
        }
        entries
    }
}

pub(crate) const fn moves_money(kind: RiskDecisionKind) -> bool {
    matches!(
        kind,
        RiskDecisionKind::Payment
            | RiskDecisionKind::AgentService
            | RiskDecisionKind::MerchantRefund
    )
}

impl RiskModule {
    pub(crate) async fn prepare(
        &self,
        settings: &Settings,
        request: &DecideRequest,
    ) -> Result<Act, Fault> {
        if let Some(amount) = request.amount {
            let currency = amount.currency().code();
            if currency != settings.currency || amount.minor_units() < 0 {
                return Err(Fault::invalid("amount"));
            }
        }
        let payee = request.payee_ref.as_ref().map(|p| p.as_str().to_owned());
        let account = match &payee {
            Some(payee) => self.ports.account_of(payee).await,
            None => None,
        };
        Ok(Act {
            party: request.party_id.map(|p| p.to_string()),
            owner: request
                .source_owner_ref
                .as_ref()
                .map(|p| p.as_str().to_owned()),
            payee,
            device: request.device_id.map(|d| d.to_string()),
            outlet: request.outlet_id.map(|o| o.to_string()),
            approvers: request
                .approver_ids
                .iter()
                .map(ToString::to_string)
                .collect(),
            account: account.map(|a| self.account_key(&a)),
            score: None,
            score_state: RiskScoreState::Off,
        })
    }

    /// An outside score, for at most `risk.scoreTimeout` (`RSK-050`).
    pub(crate) async fn ask_score(
        &self,
        settings: &Settings,
        request: &DecideRequest,
        act: &mut Act,
    ) {
        if let Some(asked) = self.ports.score(request.subject_id.as_str()) {
            let limit = core::time::Duration::from_millis(settings.score_timeout_ms);
            let answered = tokio::time::timeout(limit, asked).await;
            (act.score, act.score_state) = match answered.map(|s| s.filter(|s| *s <= 1_000)) {
                Ok(Some(score)) => (Some(score), RiskScoreState::Used),
                Ok(None) => (None, RiskScoreState::Failed),
                Err(_) => (None, RiskScoreState::Late),
            };
        }
    }
}

/// Seconds of a duration such as `15 min`.
pub(crate) fn seconds(text: &str) -> Option<i64> {
    let (number, unit) = text.split_once(' ')?;
    let each = match unit {
        "s" => 1,
        "min" => 60,
        "h" => 3_600,
        "d" => 86_400,
        _ => return None,
    };
    number.parse::<i64>().ok()?.checked_mul(each)
}

fn age(now: Instant, then: Instant) -> i64 {
    now.unix_millis().saturating_sub(then.unix_millis()).max(0) / 1_000
}

/// The facts that the request itself carries.
fn given(facts: &mut Facts, settings: &Settings, request: &DecideRequest, now: Instant) {
    let codes = [
        ("kind", Some(request.kind.code())),
        ("type", request.r#type.as_ref().map(Code::as_str)),
        ("role", request.role.as_ref().map(Code::as_str)),
        ("channel", request.channel.as_ref().map(Code::as_str)),
        ("assurance", request.assurance.as_ref().map(Code::as_str)),
        ("started_by", request.started_by.map(RiskStartedBy::code)),
        (
            "source_kind",
            request.source_kind.as_ref().map(Code::as_str),
        ),
        (
            "destination_kind",
            request.destination_kind.as_ref().map(Code::as_str),
        ),
        (
            "destination_country",
            request.destination_country.as_ref().map(Country::as_str),
        ),
        (
            "approval_level",
            request.approval_level.as_ref().map(Code::as_str),
        ),
        ("action", request.action.as_ref().map(Code::as_str)),
        ("payee_check", request.payee_check.map(RiskPayeeCheck::code)),
        (
            "network_class",
            request.network_class.map(RiskNetworkClass::code),
        ),
        ("country", request.country.as_ref().map(Country::as_str)),
        ("region", request.region.as_ref().map(Code::as_str)),
    ];
    for (field, value) in codes {
        if let Some(value) = value {
            facts.text(field, value);
        }
    }
    numbers(facts, request);
    hints(facts, settings, request, now);
    facts.text("sim_class", sim_class(settings, request, now));
}

fn numbers(facts: &mut Facts, request: &DecideRequest) {
    let numbers = [
        ("amount", request.amount.map(Money::minor_units)),
        (
            "limit_share",
            request.limit_share.map(|p| i64::from(p.parts())),
        ),
        (
            "session_age",
            request
                .session_age
                .as_ref()
                .and_then(|d| seconds(d.as_str())),
        ),
        ("outlet_distance", request.outlet_distance.map(i64::from)),
    ];
    for (field, value) in numbers {
        if let Some(value) = value {
            facts.number(field, value);
        }
    }
}

/// What the phone reports can only make a decision stricter: only a fresh `yes` is a fact
/// (`RSK-016`).
fn hints(facts: &mut Facts, settings: &Settings, request: &DecideRequest, now: Instant) {
    let fresh = request
        .hints_measured_at
        .is_some_and(|at| age(now, at).unsigned_abs() <= settings.hint_max_age_seconds);
    let hints = [
        ("phone_call", request.phone_call),
        ("remote_control", request.remote_control),
        ("screen_shared", request.screen_shared),
        ("covered", request.covered),
        ("system_outdated", request.system_outdated),
    ];
    for (field, hint) in hints {
        if fresh && hint == Some(RiskHint::Yes) {
            facts.text(field, "yes");
        }
    }
}

fn sim_class(settings: &Settings, request: &DecideRequest, now: Instant) -> &'static str {
    // A check dated ahead of the database by more than a minute is not believed.
    let checked = request.sim_checked_at.is_some_and(|at| {
        at.unix_millis()
            <= now
                .unix_millis()
                .saturating_add(i64::from(settings.hint_skew_seconds).saturating_mul(1_000))
            && age(now, at).unsigned_abs() <= settings.sim_max_age_seconds
    });
    match request.sim_changed_at.map(|at| age(now, at)) {
        _ if !checked => "unknown",
        Some(a) if a < 86_400 => "under_24h",
        Some(a) if a < 259_200 => "under_3d",
        Some(a) if a < 604_800 => "under_7d",
        Some(a) if a < 2_592_000 => "under_30d",
        Some(_) | None => "older",
    }
}

/// Whether the events that were taken reach up to `fed` only, too far from now.
pub(crate) fn behind(settings: &Settings, fed: Instant, now: Instant) -> bool {
    age(now, fed).unsigned_abs() > settings.signal_max_lag_seconds
}

pub(crate) async fn gather(
    tx: &mut Tx<'_>,
    settings: &Settings,
    request: &DecideRequest,
    act: &Act,
    asked: &InForce,
) -> Result<Gathered, Fault> {
    let (fed, now) = tx.optional::<Feed>(()).await?.ok_or(Fault::Damaged)?;
    let (fed, now) = (fed.0, now.0);
    let mut found = Gathered {
        facts: Facts::default(),
        asked: asked
            .silent
            .iter()
            .flat_map(|(_, set)| set.fields())
            .chain(asked.rules.fields())
            .map(str::to_owned)
            .collect(),
        first_payment: None,
        score: act.score,
        now,
    };
    given(&mut found.facts, settings, request, now);
    if let Some(score) = act.score {
        found.facts.number("score", i64::from(score));
    }
    if behind(settings, fed, now) {
        return Ok(found);
    }
    marks(tx, act, &mut found).await?;
    signals(tx, settings, request, act, &mut found).await?;
    Ok(found)
}

/// What events told about the person who acts.
async fn marks(tx: &mut Tx<'_>, act: &Act, found: &mut Gathered) -> Result<(), Fault> {
    let Some(party) = act.party.as_deref() else {
        return Ok(());
    };
    let device = act.device.as_ref().map(|d| format!("device:{d}"));
    let paid = act.payee.as_ref().map(|p| format!("paid:{p}"));
    let added = act.payee.as_ref().map(|p| format!("payee_added:{p}"));
    let fixed = [
        "registered",
        "security",
        "limit_raise",
        "staff_change",
        "last_act",
    ];
    let mut names: Vec<String> = fixed.iter().map(|n| (*n).to_owned()).collect();
    names.extend([&device, &paid, &added].into_iter().flatten().cloned());
    let rows = tx.all::<Marks>((party, &names)).await?;
    if paid.is_some() {
        let first = !rows.iter().any(|r| Some(&r.0) == paid.as_ref());
        found.first_payment = Some(first);
        found.facts.flag("first_payment", first);
    }
    for (name, at, detail) in rows {
        let field = match name.as_str() {
            "registered" => "party_age",
            "security" => {
                found.facts.text("security_event", &detail);
                "security_event_age"
            }
            "limit_raise" => "limit_raise_age",
            "staff_change" => "staff_change_age",
            "last_act" => "last_act_age",
            other if Some(other) == device.as_deref() => "device_age",
            other if Some(other) == added.as_deref() => "payee_added_age",
            _ => continue,
        };
        found.facts.number(field, age(found.now, at.0));
    }
    Ok(())
}

/// One signal to read: its field, its key and its definition.
struct Wanted {
    field: String,
    key: String,
    signal: Signal,
}

fn wanted(act: &Act, asked: &[String]) -> Vec<Wanted> {
    let mut fields: Vec<&str> = asked.iter().map(String::as_str).collect();
    if fields.contains(&"amount_ratio") {
        fields.extend(["out_sum@90d", "out_count@90d"]);
        fields.sort_unstable();
        fields.dedup();
    }
    let of = |field: &str| {
        let signal = signal(field)?;
        let key = match signal.per {
            Per::Owner => act.owner.as_ref().or(act.party.as_ref()),
            Per::Device => act.device.as_ref(),
            Per::Payee => act.payee.as_ref(),
            Per::Outlet => act.outlet.as_ref(),
        };
        Some(Wanted {
            field: field.to_owned(),
            key: key?.clone(),
            signal,
        })
    };
    fields.into_iter().filter_map(of).collect()
}

/// Every signal of the rules, in one statement, with the act under decision counted once
/// (§4.3 rule 4).
async fn signals(
    tx: &mut Tx<'_>,
    settings: &Settings,
    request: &DecideRequest,
    act: &Act,
    found: &mut Gathered,
) -> Result<(), Fault> {
    let wanted = wanted(act, &found.asked);
    if wanted.is_empty() {
        return Ok(());
    }
    let codes: Vec<String> = wanted.iter().map(|w| w.signal.code.to_owned()).collect();
    let keys: Vec<String> = wanted.iter().map(|w| w.key.clone()).collect();
    let windows: Vec<i64> = wanted.iter().map(|w| w.signal.seconds).collect();
    let measures: Vec<String> = wanted.iter().map(|w| w.signal.measure.to_owned()).collect();
    let zone = settings.zone_offset_seconds;
    let params = (
        &*codes,
        &*keys,
        &*windows,
        &*measures,
        None::<At>,
        zone,
        settings.distinct_max,
    );
    let rows = tx.all::<SignalValues>(params).await?;
    let entries = act.entries(request, found.first_payment);
    for (wanted, (_, mut value)) in wanted.iter().zip(rows) {
        let own = |e: &&crate::facts::Entry| e.code == wanted.signal.code && e.key == wanted.key;
        if let Some(entry) = entries.iter().find(own) {
            let source = request.subject_id.as_str();
            let params = (source, entry.code, &*entry.key);
            let counted = tx.optional::<Counted>(params).await?.is_some_and(|r| r.0);
            if !counted {
                let more = match wanted.signal.measure {
                    "sum" => entry.amount,
                    _ => 1,
                };
                value = value.saturating_add(more);
            }
        }
        found.facts.number(&wanted.field, value);
    }
    ratio(request, found);
    Ok(())
}

/// The amount divided by the average outgoing payment of 90 d, rounded up; unknown below 5.
fn ratio(request: &DecideRequest, found: &mut Gathered) {
    let number = |field: &str| match found.facts.0.get(field) {
        Some(Lit::Number(n)) => Some(i128::from(*n)),
        _ => None,
    };
    let (Some(sum), Some(count), Some(amount)) = (
        number("out_sum@90d"),
        number("out_count@90d"),
        request.amount,
    ) else {
        return;
    };
    if count < 5 || sum <= 0 {
        return;
    }
    let product = i128::from(amount.minor_units()).checked_mul(count);
    let ratio = product
        .and_then(|p| p.checked_add(sum.saturating_sub(1)))
        .and_then(|p| p.checked_div(sum));
    if let Some(ratio) = ratio.and_then(|r| i64::try_from(r).ok()) {
        found.facts.number("amount_ratio", ratio);
    }
}

impl Gathered {
    /// Every field that was known or asked for, in the form of a code.
    pub(crate) fn shown(&self) -> impl Iterator<Item = (String, Option<String>)> {
        let mut names: Vec<&String> = self.facts.0.keys().chain(&self.asked).collect();
        names.sort_unstable();
        names.dedup();
        names
            .into_iter()
            .filter(|n| kind_of(n).is_some())
            .map(|name| {
                let value = self.facts.0.get(name).map(|value| match value {
                    Lit::Text(text) => text.clone(),
                    Lit::Flag(flag) => flag.to_string(),
                    Lit::Number(number) => grouped(*number),
                });
                (name.replace('@', "."), value)
            })
    }
}

/// A number with `_` between groups of three digits: a code has no long run of digits.
fn grouped(number: i64) -> String {
    let digits = number.unsigned_abs().to_string();
    let mut text = String::new();
    for (place, digit) in digits.chars().enumerate() {
        if place > 0 && digits.len().saturating_sub(place).is_multiple_of(3) {
            text.push('_');
        }
        text.push(digit);
    }
    if number < 0 { format!("-{text}") } else { text }
}
