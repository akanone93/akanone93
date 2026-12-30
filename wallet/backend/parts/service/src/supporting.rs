// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What the institution and the country pack say about the help of customers: deadlines of
//! complaints, the kinds of disputes (support.md §15) and what the law gives back.

use core::future::{Future, ready};
use core::time::Duration;
use std::sync::Arc;

use kit_contract::Code;
use kit_ids::{CalendarDate, Clock as _, PartyId, SystemClock};
use kit_money::Money;
use kit_program::config::ConfigFault;
use standing::{Chosen, House};
use support::{Calendar, Deadline, DisputeSettings, KindRule, Settings, Team, TrickedRule};

use crate::net::Net;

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
}

impl support::DisputePorts for Settled {
    async fn needs_care(&self, party: PartyId) -> Option<bool> {
        self.net.needs_care(&party.to_string()).await.ok()
    }
}

impl support::Ports for Settled {
    fn settings(&self) -> impl Future<Output = Option<Settings>> + Send {
        ready(Some(self.settings.clone()))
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
        Ok(Deadline {
            category: code(category)?,
            days,
            business_days,
        })
    });
    named.collect()
}

fn disputes(chosen: &Chosen, house: &House) -> Result<DisputeSettings, ConfigFault> {
    let units = i64::from(chosen.count("support.fourEyesAmount")?);
    let whole = 10_i64.checked_pow(u32::from(house.currency.decimals()));
    let four_eyes = whole.and_then(|whole| units.checked_mul(whole));
    let four_eyes = four_eyes.map(|units| Money::new(house.currency, units));
    let mut rules = Vec::new();
    for (kind, window, longest, business_days, other, provisional) in KINDS {
        rules.push(KindRule {
            kind: code(kind)?,
            window_days: *window,
            longest_days: *longest,
            business_days: *business_days,
            other_side: other.map(|hours| Duration::from_secs(hours.saturating_mul(HOUR))),
            provisional_max: four_eyes.filter(|_| *provisional),
        });
    }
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
        execution_days: chosen.count_at("support.executionTime", 0)?,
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
