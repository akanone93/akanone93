// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What the institution and the country pack say about the help of customers: deadlines of
//! complaints, the kinds of disputes (support.md §15) and what the law gives back.

use core::future::{Future, ready};
use core::time::Duration;
use std::sync::Arc;

use kit_contract::shared::queue::QueueItem;
use kit_contract::{Code, Language, Refusal};
use kit_db::Context;
use kit_ids::{
    CalendarDate, Clock as _, Instant, MovementId, PartyId, ServiceNoticeId, StaffId, SystemClock,
};
use kit_money::Money;
use kit_program::alerts::Alerts;
use kit_program::config::ConfigFault;
use standing::{Chosen, House};
use support::{
    Alert, Calendar, Deadline, DisputeSettings, DisputedMovement, KindRule, Settings,
    SystemMovement, Team, TrickedRule,
};

use crate::net::{Facts, Filled, Net, step};

const DAY: u64 = 86_400;
const HOUR: u64 = 3_600;

/// Kind, window in days, days to decide, whether those are business days, hours for the other
/// side, and whether money is credited before the decision.
type Kind = (&'static str, u32, u32, bool, Option<u64>, bool);

/// The kinds that need no word of the country pack.
const KINDS: &[Kind] = &[
    ("not_me", 120, 10, true, None, true),
    ("wrong_amount", 60, 10, true, Some(48), false),
    ("twice", 60, 5, true, Some(120), false),
    ("not_received", 60, 10, true, Some(120), false),
    ("not_delivered", 60, 3, true, Some(24), false),
    ("failed_but_charged", 90, 3, true, None, true),
    ("wrong_receiver", 60, 10, true, Some(120), false),
    ("no_cash_from_agent", 30, 5, true, Some(48), false),
    ("cash_wrong_at_agent", 30, 5, true, Some(48), false),
    ("goods_or_service", 120, 30, false, Some(120), false),
    ("refund_missing", 90, 10, true, Some(120), false),
    ("atm_no_cash", 90, 10, true, Some(120), false),
];

/// What the module is told: its settings, and the answers of the parts that it may ask.
pub(crate) struct Settled {
    pub(crate) settings: Settings,
    pub(crate) net: Arc<Net>,
    pub(crate) alerts: Alerts,
    pub(crate) languages: Vec<Language>,
    /// The help of the release, in every language.
    pub(crate) articles: Vec<support::Article>,
}

/// The alarm for staff. It names no person; the case itself stands in the portal.
const fn alarm(alert: &Alert) -> &'static str {
    match alert {
        Alert::ScanOverdue(_) => "support.ScanOverdue",
        Alert::WrongCallCodes(..) => "support.WrongCallCodes",
        Alert::NoticesOverdue(_) => "support.NoticesOverdue",
        Alert::CallbacksMissed(_) => "support.CallbacksMissed",
        Alert::DeskDelayed(_) => "support.DeskDelayed",
        Alert::ComplaintsUnclaimed(_) => "support.ComplaintsUnclaimed",
        Alert::ComplaintsLate(_) => "support.ComplaintsLate",
        Alert::ComplaintsOverdue(_) => "support.ComplaintsOverdue",
        Alert::CreditAboveLimit(_) => "support.CreditAboveLimit",
        Alert::CreditLate(_) => "support.CreditLate",
        Alert::ProvisionalLate(_) => "support.ProvisionalLate",
        Alert::HandlerExcluded(_) => "support.HandlerExcluded",
        Alert::DeceptionLate(_) => "support.DeceptionLate",
        Alert::DeceptionPeriodMissing(_) => "support.DeceptionPeriodMissing",
    }
}

/// The dispute kinds of §15 that fit a type of movement; none for what no person started.
/// `not_delivered` is opened by the system alone, and the module refuses it from a person.
fn kinds(movement_type: &str) -> &'static [&'static str] {
    match movement_type {
        "p2p_transfer" | "claim_transfer" | "bank_transfer_out" | "instant_out"
        | "account_transfer" | "remit_out" | "bulk_payment" => &[
            "not_me",
            "tricked",
            "wrong_amount",
            "twice",
            "not_received",
            "failed_but_charged",
            "wrong_receiver",
        ],
        "cash_in" => &["cash_wrong_at_agent", "wrong_amount", "twice"],
        "cash_out" => &[
            "not_me",
            "tricked",
            "no_cash_from_agent",
            "cash_wrong_at_agent",
            "twice",
            "failed_but_charged",
        ],
        "bill_payment" | "airtime_purchase" | "prepaid_purchase" | "partner_payment" => &[
            "not_me",
            "tricked",
            "wrong_amount",
            "twice",
            "not_delivered",
            "failed_but_charged",
            "wrong_receiver",
        ],
        "merchant_payment" | "card_payment" => &[
            "not_me",
            "tricked",
            "wrong_amount",
            "twice",
            "failed_but_charged",
            "goods_or_service",
            "refund_missing",
        ],
        "card_withdrawal" => &["not_me", "atm_no_cash", "twice", "failed_but_charged"],
        "network_debit" => &["not_me", "wrong_amount", "twice", "failed_but_charged"],
        "card_topup" | "loan_repayment" | "savings_contribution" => {
            &["not_me", "wrong_amount", "twice", "failed_but_charged"]
        }
        _ => &[],
    }
}

/// Whether the person paid or received.
fn belongs(facts: &Facts, owner: PartyId) -> bool {
    [facts.payer, facts.receiver].contains(&Some(owner))
}

/// A payment as the module takes it. Of what the person has told about a lost phone or card,
/// `movement` knows nothing, so nothing is said of it.
fn disputed(facts: &Facts, asks: Option<PartyId>) -> Option<DisputedMovement> {
    let parsed = kinds(&facts.movement_type)
        .iter()
        .map(|kind| Code::parse(kind));
    let other = if asks == facts.payer {
        facts.receiver
    } else {
        facts.payer
    };
    Some(DisputedMovement {
        amount: facts.amount,
        created_at: facts.created_at,
        kinds: parsed.collect::<Result<_, _>>().ok()?,
        other_party: other.filter(|other| Some(*other) != asks),
        pending: !facts.known,
        at_agent: matches!(facts.movement_type.as_str(), "cash_in" | "cash_out"),
        reported_at: None,
        outside: matches!(facts.destination.as_str(), "EXTERNAL_ACCOUNT" | "PARTNER"),
    })
}

impl support::DisputePorts for Settled {
    /// `movement` answers only for a payment of the person whose pass goes along.
    async fn disputed_movement(
        &self,
        owner: &str,
        movement: MovementId,
    ) -> Option<Option<DisputedMovement>> {
        let found = self.net.facts(&movement.to_string()).await.ok()?;
        let Some(facts) = found else {
            return Some(None);
        };
        let owner = PartyId::parse(owner).ok()?;
        if !belongs(&facts, owner) {
            return Some(None);
        }
        disputed(&facts, Some(owner)).map(Some)
    }

    async fn event_movement(&self, movement: MovementId) -> Option<Option<SystemMovement>> {
        let found = self.net.facts(&movement.to_string()).await.ok()?;
        let Some((facts, party)) = found.and_then(|facts| {
            let party = facts.payer?;
            Some((facts, party))
        }) else {
            return Some(None);
        };
        Some(Some(SystemMovement {
            party,
            movement: disputed(&facts, Some(party))?,
            unpaid: facts.known && facts.money_missing,
        }))
    }

    async fn needs_care(&self, party: PartyId) -> Option<bool> {
        self.net.needs_care(&party.to_string()).await.ok()
    }
}

/// How many cases or disputes one question for the ended ones brings.
const RETAINED: u32 = 100;

/// The years for which the country pack keeps complaints (`SUP-086`).
pub(crate) fn complaint_years(chosen: &Chosen) -> Option<u32> {
    chosen.law_number("retention.complaints")
}

/// The end of the period that `retention.complaints` of the country pack names, in years and
/// counted long, so that nothing goes early. Without a period there is none.
fn ended_before(now: Instant, years: Option<u32>) -> Option<Instant> {
    let days = i64::from(years?).checked_mul(366)?;
    let millis = days.checked_mul(86_400_000)?;
    Instant::from_unix_millis(now.unix_millis().checked_sub(millis)?).ok()
}

/// Deletes what closed long enough ago (`SUP-086`); a case or dispute under a hold, open or
/// with open money stays, as the module says.
pub(crate) async fn retain<P: support::Ports>(
    module: &support::SupportModule<P>,
    ctx: &mut Context,
    now: Instant,
    years: Option<u32>,
) -> Result<(), Refusal<support::SupportError>> {
    let Some(before) = ended_before(now, years) else {
        return Ok(());
    };
    let mut after = None;
    loop {
        let due = module.retention_due(ctx, before, after, RETAINED).await?;
        for case in &due {
            module.delete_complaint(ctx, case.id).await?;
        }
        after = due.last().map(|case| case.id);
        if u32::try_from(due.len()).is_ok_and(|brought| brought < RETAINED) {
            break;
        }
    }
    let mut after = None;
    loop {
        let due = module
            .expired_disputes(ctx, before, after, RETAINED)
            .await?;
        for (dispute, ..) in &due {
            module.delete_dispute(ctx, *dispute).await?;
        }
        after = due.last().map(|(dispute, ..)| *dispute);
        if u32::try_from(due.len()).is_ok_and(|brought| brought < RETAINED) {
            return Ok(());
        }
    }
}

impl support::Ports for Settled {
    async fn under_hold(&self, party: PartyId) -> Option<bool> {
        self.net.under_hold(&party.to_string()).await.ok()
    }

    fn settings(&self) -> impl Future<Output = Option<Settings>> + Send {
        ready(Some(self.settings.clone()))
    }

    fn languages(&self) -> impl Future<Output = Option<Vec<Language>>> + Send {
        ready(Some(self.languages.clone()))
    }

    fn articles(
        &self,
        language: &Language,
    ) -> impl Future<Output = Option<Vec<support::Article>>> + Send {
        let own = self.articles.iter().filter(|one| one.language == *language);
        ready(Some(own.cloned().collect()))
    }

    fn alert(&self, alert: Alert) -> impl Future<Output = Option<()>> + Send {
        self.alerts.raise(alarm(&alert));
        ready(Some(()))
    }

    async fn owns_movement(&self, owner: &str, movement: MovementId) -> Option<bool> {
        let owner = PartyId::parse(owner).ok()?;
        let facts = self.net.facts(&movement.to_string()).await.ok()?;
        Some(facts.is_some_and(|facts| belongs(&facts, owner)))
    }

    async fn movement_state(&self, owner: &str, movement: MovementId) -> Option<Code> {
        let owner = PartyId::parse(owner).ok()?;
        let facts = self.net.facts(&movement.to_string()).await.ok()??;
        let own = belongs(&facts, owner);
        own.then(|| Code::parse(&facts.state.to_lowercase()).ok())?
    }

    async fn conflicted(&self, staff: StaffId, party: PartyId) -> Option<bool> {
        let party = party.to_string();
        self.net.own_record(staff, &party).await.ok()
    }

    async fn queue_case(&self, item: QueueItem) -> Option<()> {
        self.net.asking().queue_put(item).await.ok()
    }

    async fn withdraw_case(&self, item: Code) -> Option<()> {
        self.net.asking().queue_withdraw(item).await.ok()
    }

    async fn notice_over(
        &self,
        party: PartyId,
        notice: ServiceNoticeId,
        services: &[Code],
    ) -> Option<()> {
        let key = step(&["notice_over", &notice.to_string(), &party.to_string()]).ok()?;
        let services: Vec<_> = services.iter().map(Code::as_str).collect();
        let values = Filled::default().text("service", &services.join(", "));
        let told = self.net.tell("notice_over", party, &key, values);
        told.await.ok()
    }
}

fn code(text: &str) -> Result<Code, ConfigFault> {
    Code::parse(text).map_err(|_| ConfigFault::Invalid("support", "a code"))
}

/// The local days without business, counted from 1970.
fn holidays(house: &House) -> Vec<i64> {
    let days = house.holidays().filter_map(|day| {
        let start = CalendarDate::parse(day).ok()?.to_string();
        let start = kit_ids::Instant::parse(&format!("{start}T00:00:00.000Z")).ok()?;
        start.unix_millis().checked_div_euclid(86_400_000)
    });
    days.collect()
}

fn minute(text: &str) -> Option<u16> {
    let (hour, minute) = text.split_once(':')?;
    let (hour, minute): (u16, u16) = (hour.parse().ok()?, minute.parse().ok()?);
    let within = hour < 24 && minute < 60;
    within
        .then(|| hour.checked_mul(60)?.checked_add(minute))
        .flatten()
}

fn offset(house: &House) -> Result<i32, ConfigFault> {
    let seconds = house.offset_seconds(SystemClock.now())?;
    let wrong = |_| ConfigFault::Invalid("calendar.timeZone", "a time zone");
    i32::try_from(seconds.div_euclid(60)).map_err(wrong)
}

/// One team, open on every day of business.
fn team(chosen: &Chosen, house: &House) -> Result<Team, ConfigFault> {
    let key = "support.openingHours";
    let hours = |at| {
        let text = chosen.text_at(key, at)?;
        minute(text.split(' ').next_back()?)
    };
    let open = hours(0).zip(hours(1)).filter(|(from, to)| from < to);
    let open = open.ok_or(ConfigFault::Invalid(key, "two times of the day"))?;
    let mut week = [Some(open); 7];
    for (day, hours) in (1_i8..).zip(&mut week) {
        if house.rests(day) {
            *hours = None;
        }
    }
    Ok(Team {
        code: code("first_line")?,
        week,
        utc_offset: offset(house)?,
        holidays: holidays(house),
    })
}

/// The time for each category of complaint. The word `all` of the pack counts for every
/// category that it does not name. A pack without deadlines gives none, and then no complaint
/// is promised a date.
fn deadlines(chosen: &Chosen) -> Result<Vec<Deadline>, ConfigFault> {
    let Some(table) = chosen.law_table("complaints.deadlines") else {
        return Ok(Vec::new());
    };
    let unit = chosen.law_word("complaints.deadlineUnit");
    let business_days = unit.as_deref() == Some("business_days");
    let named = table.as_object().into_iter().flatten();
    let named = named.map(|(category, days)| {
        let days = days.as_u64().and_then(|days| u32::try_from(days).ok());
        let days = days.ok_or(ConfigFault::Invalid("complaints.deadlines", "days"))?;
        // The institution can promise an earlier answer, never a later one.
        let usual = Duration::from_secs(u64::from(days).saturating_mul(DAY));
        let own = chosen.span_named("support.complaintDeadline", category, usual)?;
        let own = u32::try_from(own.as_secs().div_euclid(DAY)).unwrap_or(days);
        let days = own.clamp(1, days.max(1));
        Ok(Deadline {
            category: code(category)?,
            days,
            business_days,
        })
    });
    named.collect()
}

/// The times of the institution for each kind of dispute. It can only give its customers more
/// time, and itself less.
fn own_times(chosen: &Chosen, rules: &mut [KindRule]) -> Result<(), ConfigFault> {
    for rule in rules {
        let (kind, days) = (rule.kind.as_str(), |days: u32| {
            Duration::from_secs(u64::from(days).saturating_mul(DAY))
        });
        let whole = |time: Duration| u32::try_from(time.as_secs().div_euclid(DAY)).ok();
        let window = chosen.span_named("support.disputeWindow", kind, days(rule.window_days))?;
        rule.window_days = whole(window).map_or(rule.window_days, |own| own.max(rule.window_days));
        let longest = chosen.span_named("support.disputeTime", kind, days(rule.longest_days))?;
        rule.longest_days = whole(longest)
            .filter(|own| *own > 0)
            .map_or(rule.longest_days, |own| own.min(rule.longest_days));
        if let Some(usual) = rule.other_side {
            let other = chosen.span_named("support.otherSideTime", kind, usual)?;
            rule.other_side = Some(other);
        }
    }
    Ok(())
}

fn disputes(chosen: &Chosen, house: &House) -> Result<DisputeSettings, ConfigFault> {
    let units = chosen.count("support.fourEyesAmount")?;
    let four_eyes = whole_money(house, units);
    let mut rules = Vec::new();
    for (kind, window, longest, business_days, other, provisional) in KINDS {
        rules.push(KindRule {
            kind: code(kind)?,
            window_days: *window,
            longest_days: *longest,
            business_days: *business_days,
            other_side: other.map(|hours| Duration::from_secs(hours.saturating_mul(HOUR))),
            provisional_max: provisional_max(chosen, house, kind, *provisional, units)?,
        });
    }
    own_times(chosen, &mut rules)?;
    failed_payments(chosen, &mut rules);
    let law = |key| chosen.law_number(key);
    if let Some(days) = law("tricked.decideDays") {
        rules.push(KindRule {
            kind: code("tricked")?,
            window_days: law("tricked.reportDays").unwrap_or(days),
            longest_days: days,
            business_days: true,
            other_side: None,
            provisional_max: None,
        });
    }
    Ok(DisputeSettings {
        rules,
        four_eyes_amount: four_eyes,
        execution_days: execution_days(chosen)?,
        provisional_days: chosen.count("support.provisionalTime")?,
        appeal_window: chosen.span("support.appealWindow")?,
        credit_days: law("liability.creditDays"),
        credit_max: chosen
            .law_amount("liability.creditMax")
            .map(|units| Money::new(house.currency, units)),
        institution_errors: Vec::new(),
        customer_max: customer_max(chosen, house),
        tricked: tricked(chosen, house)?,
    })
}

/// An amount of whole units of the currency.
fn whole_money(house: &House, units: u32) -> Option<Money> {
    let whole = 10_i64.checked_pow(u32::from(house.currency.decimals()))?;
    let minor = i64::from(units).checked_mul(whole)?;
    Some(Money::new(house.currency, minor))
}

/// The most that is credited before the decision (`support.provisionalCredit`, by kind, in whole
/// units). Where the institution names no amount for a kind, the delivered rule of §15 counts: on
/// up to `support.fourEyesAmount`, or off. Nothing named as 0 is off.
fn provisional_max(
    chosen: &Chosen,
    house: &House,
    kind: &str,
    delivered: bool,
    four_eyes: u32,
) -> Result<Option<Money>, ConfigFault> {
    let usual = if delivered { four_eyes } else { 0 };
    let units = chosen.count_named("support.provisionalCredit", kind, usual)?;
    Ok(whole_money(house, units).filter(|_| units > 0))
}

/// The days until a decided result is carried out, never more than the law gives for a refund
/// (`complaints.refundDays`).
fn execution_days(chosen: &Chosen) -> Result<u32, ConfigFault> {
    let own = chosen.count_at("support.executionTime", 0)?;
    let law = chosen.law_number("complaints.refundDays");
    Ok(law.map_or(own, |most| own.min(most)))
}

/// A payment that failed and was charged is reversed within `complaints.reversalHours` of the law,
/// counted in whole days, at least one. The law counts hours, so the days are those of the
/// calendar: a weekend gives no more time.
fn failed_payments(chosen: &Chosen, rules: &mut [KindRule]) {
    let Some(hours) = chosen.law_number("complaints.reversalHours") else {
        return;
    };
    let most = hours.div_euclid(24).max(1);
    for rule in rules {
        if rule.kind.as_str() == "failed_but_charged" {
            rule.longest_days = rule.longest_days.min(most);
            rule.business_days = false;
        }
    }
}

/// What the place gives back to a deceived customer (`tricked.*`).
fn tricked(chosen: &Chosen, house: &House) -> Result<TrickedRule, ConfigFault> {
    let money = |key| {
        let units = chosen.law_amount(key);
        units.map(|units| Money::new(house.currency, units))
    };
    let share = chosen.law_number("tricked.receiverShare").unwrap_or(0);
    let share = u8::try_from(share).ok().filter(|share| *share <= 100);
    let reasons = chosen.law_words("tricked.refusalReasons");
    let reasons: Result<Vec<_>, _> = reasons.iter().map(|word| code(word)).collect();
    Ok(TrickedRule {
        refund: chosen.law_flag("tricked.refund") == Some(true),
        report_days: chosen.law_number("tricked.reportDays"),
        refund_hours: chosen.law_number("tricked.refundHours"),
        refund_max: money("tricked.refundMax"),
        excess_max: money("tricked.excessMax"),
        receiver_share: share.ok_or(ConfigFault::Invalid(
            "tricked.receiverShare",
            "0 to 100 percent",
        ))?,
        refusal_reasons: reasons?,
    })
}

/// What a customer bears at most: one amount for every time of the report, or a table with the
/// times `in_time` (until `liability.reportDays`), `<n>_days`, `<n>_business_days` and `later`.
/// A business day counts as three days, so that no weekend shortens the time of the customer. A
/// table that cannot be read leaves nothing to the customer.
fn customer_max(chosen: &Chosen, house: &House) -> Vec<(Duration, Money)> {
    let key = "liability.customerMax";
    let money = |units: i64| Money::new(house.currency, units);
    if let Some(units) = chosen.law_amount(key) {
        return vec![(Duration::MAX, money(units))];
    }
    let Some(table) = chosen.law_table(key) else {
        return Vec::new();
    };
    let days = |time: &str| {
        let (count, unit) = time.split_once('_')?;
        let each = match unit {
            "days" => 1,
            "business_days" => 3,
            _ => return None,
        };
        count.parse::<u64>().ok()?.checked_mul(each)
    };
    let steps = table.as_object().into_iter().flatten();
    let steps: Option<Vec<_>> = steps
        .map(|(time, units)| {
            let days = match time.as_str() {
                "later" => None,
                "in_time" => Some(chosen.law_number("liability.reportDays")?.into()),
                named => Some(days(named)?),
            };
            let time = days.map_or(Some(Duration::MAX), |days: u64| {
                Some(Duration::from_secs(days.checked_mul(DAY)?))
            });
            Some((time?, money(units.as_str()?.parse().ok()?)))
        })
        .collect();
    let mut steps = steps.unwrap_or_else(|| vec![(Duration::MAX, money(0))]);
    steps.sort_by_key(|(time, _)| *time);
    steps
}

/// The languages of the place, in which every notice has to stand.
pub(crate) fn languages(chosen: &Chosen) -> Result<Vec<Language>, ConfigFault> {
    let words = chosen.law_words("languages.list");
    let wrong = |_| ConfigFault::Invalid("languages.list", "languages");
    words
        .iter()
        .map(|word| Language::parse(word).map_err(wrong))
        .collect()
}

pub(crate) fn settings(chosen: &Chosen, house: &House) -> Result<Settings, ConfigFault> {
    let closes = chosen.law_word("calendar.dayClose");
    let closes = closes.as_deref().and_then(minute);
    // A day that closes at midnight ends with its last minute.
    let closes = closes.map(|closes| if closes == 0 { 24 * 60 } else { closes });
    let weekend = (1..=7).filter(|day| house.rests(*day));
    Ok(Settings {
        external_desk: chosen.word("support.mode")? == "external",
        teams: vec![team(chosen, house)?],
        assistant: chosen.word("support.assistant")? == "on",
        assistant_timeout: chosen.span("support.assistantTimeout")?,
        call_number: None,
        call_code_lifetime: chosen.span("support.callCodeLifetime")?,
        confirm_lifetime: chosen.span("support.confirmLifetime")?,
        outgoing_call_lifetime: chosen.span("support.outgoingCallLifetime")?,
        open_conversations: chosen.count("support.openConversations")?,
        conversation_idle: chosen.span("support.conversationIdle")?,
        conversation_reopen: chosen.span("support.conversationReopen")?,
        file_max_bytes: u64::from(chosen.count("support.fileMaxSize")?).saturating_mul(1 << 20),
        voice_max: chosen.span("support.voiceMaxLength")?,
        files_per_case: chosen.count("support.filesPerCase")?,
        scan_timeout: chosen.span("support.scanTimeout")?,
        desk_delay_alert: chosen.span("support.deskDelayAlert")?,
        claim_idle: chosen.span("support.claimIdle")?,
        offline_articles: chosen.count("support.offlineArticles")?,
        wait_sample: chosen.count("support.waitSample")?,
        calendar: Some(Calendar {
            utc_offset: offset(house)?,
            weekend: weekend.map(i8::unsigned_abs).collect(),
            holidays: holidays(house),
            closes: closes.unwrap_or(0),
        }),
        complaint_deadlines: deadlines(chosen)?,
        root_causes: Vec::new(),
        authority: chosen.law_word("complaints.escalationBody"),
        notice_before: chosen.span("support.noticeBefore")?,
        customer_reply_time: chosen.span("support.customerReplyTime")?,
        reopen_window: chosen.span("support.reopenWindow")?,
        reopen_days: chosen.count_at("support.reopenTime", 0).ok(),
        // None is allowed until an institution has said how much.
        compensation_max: chosen
            .minor_at("support.compensationMax", 0, house.currency.decimals())
            .filter(|units| *units > 0)
            .map(|units| Money::new(house.currency, units)),
        case_rate: chosen.count("support.caseRate")?,
        disputes: disputes(chosen, house)?,
    })
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "a test fails loudly")]

    use super::*;

    /// The delivered settings with these instead, in a country that has these values.
    fn chosen(register: &str, own: &[(&str, &str)], law: &[(&str, serde_json::Value)]) -> Chosen {
        let mut register: serde_json::Value = serde_json::from_str(register).unwrap();
        let rows = register
            .get_mut("settings")
            .unwrap()
            .as_array_mut()
            .unwrap();
        rows.retain(|row| {
            let keys = row.get("keys").unwrap().as_array().unwrap();
            !own.iter().any(|(key, _)| keys.contains(&(*key).into()))
        });
        for (key, text) in own {
            rows.push(serde_json::json!({"keys": [key], "default": text}));
        }
        let base = include_str!("../../../../countries/xb/pack.json");
        let pack = include_str!("../../../../countries/xu/pack.json");
        let pack = Chosen::pack_with(pack, law).unwrap();
        Chosen::of_pack(&register.to_string(), &pack, Some(base)).unwrap()
    }

    const REGISTER: &str = include_str!("../../../../registers/settings/support.json");

    // Verifies: CFG-113.
    #[test]
    fn a_complaint_is_answered_earlier_than_the_law_asks_and_never_later() {
        let law = [
            (
                "complaints.deadlines",
                serde_json::json!({"fees": 15, "all": 30}),
            ),
            (
                "complaints.deadlineUnit",
                serde_json::json!("business_days"),
            ),
        ];
        let own = [("support.complaintDeadline", "fees 5 bd, all 60 bd")];
        let found = deadlines(&chosen(REGISTER, &own, &law)).unwrap();
        let found: Vec<_> = found
            .iter()
            .map(|one| (one.category.as_str(), one.days))
            .collect();
        assert_eq!(found, [("all", 30), ("fees", 5)]);
    }

    // Verifies: CFG-113.
    #[test]
    fn a_dispute_has_the_times_of_the_institution_where_they_help_the_customer() {
        let rule = |kind, window_days, longest_days, other: Option<u64>| KindRule {
            kind: code(kind).unwrap(),
            window_days,
            longest_days,
            business_days: true,
            other_side: other.map(|hours| Duration::from_secs(hours * HOUR)),
            provisional_max: None,
        };
        let usual = [
            rule("not_me", 120, 10, None),
            rule("twice", 60, 5, Some(120)),
            rule("refund_missing", 90, 10, Some(120)),
        ];
        let own = [
            ("support.disputeWindow", "not_me 200 d, twice 1 d"),
            ("support.disputeTime", "not_me 3 bd, twice 50 bd"),
            ("support.otherSideTime", "twice 24 h"),
        ];
        let mut found = usual.clone();
        own_times(&chosen(REGISTER, &own, &[]), &mut found).unwrap();
        let of = |kind: &str| {
            let rule = found
                .iter()
                .find(|rule| rule.kind.as_str() == kind)
                .unwrap();
            let hours = rule.other_side.map(|time| time.as_secs().div_euclid(HOUR));
            (rule.window_days, rule.longest_days, hours)
        };
        assert_eq!(of("not_me"), (200, 3, None));
        assert_eq!(of("twice"), (60, 5, Some(24)));
        assert_eq!(of("refund_missing"), (90, 10, Some(120)));
        let wrong = [("support.otherSideTime", "twice soon")];
        let wrong = chosen(REGISTER, &wrong, &[]);
        assert!(own_times(&wrong, &mut usual.clone()).is_err());
    }

    // Verifies: SUP-065, CFG-113.
    #[test]
    fn the_law_shortens_a_refund_and_a_reversal_and_the_institution_sets_the_credit() {
        let days = |own: &str, law: &[(&str, serde_json::Value)]| {
            let own = [("support.executionTime", own)];
            execution_days(&chosen(REGISTER, &own, law)).unwrap()
        };
        let refund = [("complaints.refundDays", serde_json::json!(1))];
        assert_eq!((days("2 bd", &[]), days("2 bd", &refund)), (2, 1));
        let longest = |hours: u32| {
            let law = [("complaints.reversalHours", serde_json::json!(hours))];
            let mut rules = [KindRule {
                kind: code("failed_but_charged").unwrap(),
                window_days: 90,
                longest_days: 3,
                business_days: true,
                other_side: None,
                provisional_max: None,
            }];
            failed_payments(&chosen(REGISTER, &[], &law), &mut rules);
            rules
                .first()
                .map(|rule| (rule.longest_days, rule.business_days))
        };
        assert_eq!(longest(24), Some((1, false)));
        assert_eq!(longest(47), Some((1, false)));
        assert_eq!(longest(240), Some((3, false)));
        let credit = |own: &str, delivered| {
            let own = [("support.provisionalCredit", own)];
            let units = chosen(REGISTER, &own, &[]).count_named(own[0].0, "twice", delivered);
            units.unwrap()
        };
        assert_eq!((credit("§15", 0), credit("twice 50", 0)), (0, 50));
    }

    // Verifies: SUP-086.
    #[test]
    fn the_years_of_complaints_come_from_the_country_pack_alone() {
        let years =
            |law: &[(&str, serde_json::Value)]| super::complaint_years(&chosen(REGISTER, &[], law));
        assert_eq!(years(&[]), Some(2));
        assert_eq!(
            years(&[("retention.complaints", serde_json::json!(7))]),
            Some(7)
        );
    }

    // Verifies: SUP-086.
    #[test]
    fn without_a_period_nothing_ends_and_with_one_it_is_counted_long() {
        let now = super::Instant::parse("2027-01-02T00:00:00.000Z").unwrap();
        assert_eq!(super::ended_before(now, None), None);
        assert_eq!(super::ended_before(now, Some(u32::MAX)), None);
        let two = super::Instant::parse("2024-12-31T00:00:00.000Z").unwrap();
        assert_eq!(super::ended_before(now, Some(2)), Some(two));
    }
}
