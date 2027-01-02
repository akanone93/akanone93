// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What the country pack and the settings say about registration. The pack names the papers and
//! checks of a level by its codes; each code stands for steps of a journey. A level with a code
//! that no step proves has no rule, so that nobody can register for it.

use core::time::Duration;

use configuration::terms::{self, Terms, Version};
use kit_ids::{BusinessDate, Instant};
use kit_program::config::ConfigFault;
use kit_program::run::StartFault;
use onboarding::{JourneyRule, Pack, Settings};
use standing::{Chosen, House, Release};

const PARTIES: &str = include_str!("../../../../registers/settings/parties.json");

/// The levels that a pack can define, from the lowest to the highest.
const LEVELS: [&str; 4] = ["level0", "level1", "level2", "level3"];

/// What every new customer does, whatever the pack asks: an activation needs each of them.
const ALWAYS: [&str; 5] = ["phone", "language", "terms", "personal_data", "pin"];

/// The steps that work on the record of the person, which is made of the personal data.
const AFTER_PERSON: [&str; 4] = ["register", "document", "face", "address"];

/// The notice before the institution ends a relationship: what it has chosen, never less than
/// the country asks for. Where the country has no rule it is the chosen one, and without any word
/// the longest (W-0037, Q-20).
fn closure_notice(chosen: &Chosen) -> i64 {
    let longest = millis(LONGEST_NOTICE);
    let own = chosen.span("onboarding.closureNotice").map(millis);
    let Some(days) = chosen.law_number("accounts.closureNotice") else {
        let free = chosen.law_says_none("accounts.closureNotice");
        return own.ok().filter(|_| free).unwrap_or(longest);
    };
    let least = millis(Duration::from_hours(u64::from(days).saturating_mul(24)));
    own.unwrap_or(least).max(least)
}

/// The classes of data of a bank that hold a level, from the highest level down: each class counts
/// for the highest one that names it. Without a word of the country no customer is linked.
fn link_levels(chosen: &Chosen) -> Vec<(String, String)> {
    let mut found: Vec<(String, String)> = Vec::new();
    for level in ["3", "2", "1"] {
        for class in chosen.law_words(&format!("levels.{level}.bankData")) {
            if class != "none" && found.iter().all(|(known, _)| *known != class) {
                found.push((class, format!("level{level}")));
            }
        }
    }
    found
}

/// The longest notice of a closing by the institution (onboarding.md §9). It holds until a
/// shorter one is chosen.
const LONGEST_NOTICE: Duration = Duration::from_hours(180 * 24);
/// `flow.staffAfter` as delivered.
const STAFF_AFTER: Duration = Duration::from_hours(1);
/// The largest picture or recording.
const LARGEST_IMAGE: u64 = 8 * 1024 * 1024;

/// The steps that a code of the pack stands for; nothing for a code that no step proves.
fn steps_of(code: &str) -> Option<&'static [&'static str]> {
    Some(match code {
        "phone_number" | "phone_confirmed" => &["phone"],
        "name" | "official_name" | "payment_name" | "birth_date" => &["personal_data"],
        "live_photo" => &["face"],
        "identity_document_live_photo" => &["document", "face"],
        "register_number" => &["register"],
        "address_region" => &["address"],
        "screening" => &["screening"],
        _ => return None,
    })
}

/// How long the review of an application may take.
#[derive(Clone, Copy)]
enum Within {
    Span(Duration),
    BusinessDays(u16),
}

/// The rules of the country with the settings of the institution.
pub(crate) struct Country {
    languages: Vec<String>,
    texts: Terms,
    registers: Vec<String>,
    levels: Vec<String>,
    levels_used: Vec<String>,
    link_levels: Vec<(String, String)>,
    journeys: Vec<JourneyRule>,
    minimum_age: u16,
    review_fallback_level: String,
    review: Within,
    settings: Settings,
}

fn millis(span: Duration) -> i64 {
    i64::try_from(span.as_millis()).unwrap_or(i64::MAX)
}

/// The codes of a level under this heading; none where the pack states none.
fn codes(chosen: &Chosen, level: &str, what: &str) -> Vec<String> {
    let number = level.trim_start_matches("level");
    let mut found = chosen.law_words(&format!("levels.{number}.{what}"));
    found.retain(|code| code != "none");
    found
}

/// Every step that the pack asks for a level, with those of the levels in it.
fn asked(chosen: &Chosen, level: &'static str) -> Option<Vec<&'static str>> {
    let mut steps = Vec::new();
    let mut all = codes(chosen, level, "documents");
    if all.is_empty() {
        return None;
    }
    all.append(&mut codes(chosen, level, "checks"));
    for code in all {
        match LEVELS.iter().find(|lower| **lower == code) {
            // Only a lower level can be part of a level, so that this ends.
            Some(lower) if *lower < level => steps.extend(asked(chosen, lower)?),
            Some(_) => return None,
            None => steps.extend(steps_of(&code)?),
        }
    }
    Some(steps)
}

/// The rule of a kind of application for a level.
fn rule(kind: &str, level: &str, first: &[&'static str], asked: &[&'static str]) -> JourneyRule {
    let mut mandatory: Vec<String> = Vec::new();
    for step in first.iter().chain(asked) {
        if !mandatory.iter().any(|known| known == step) {
            mandatory.push((*step).to_owned());
        }
    }
    let before = if kind == "new_customer" {
        let person = AFTER_PERSON.map(|step| ("personal_data", step));
        // The terms are accepted in the language that was chosen.
        let all = person.into_iter().chain([("language", "terms")]);
        all.map(|(one, next)| (one.to_owned(), next.to_owned()))
            .collect()
    } else {
        Vec::new()
    };
    JourneyRule {
        kind: kind.to_owned(),
        level: level.to_owned(),
        mandatory,
        before,
        ..JourneyRule::default()
    }
}

fn journeys(chosen: &Chosen, levels: &[&'static str]) -> Vec<JourneyRule> {
    let mut rules = Vec::new();
    for level in levels {
        // Who has proven nothing but a number is no customer yet.
        let Some(asked) = asked(chosen, level).filter(|_| *level != "level0") else {
            continue;
        };
        rules.push(rule("new_customer", level, &ALWAYS, &asked));
        rules.push(rule("upgrade", level, &["phone"], &asked));
    }
    rules
}

/// A span of whole days, a year being 365 of them: a review is never due later than a year.
fn days(chosen: &Chosen, key: &'static str, word: &str) -> Result<i32, ConfigFault> {
    let found = chosen.span_of(key, word)?.as_secs() / 86_400;
    let found = found.saturating_sub(found / 366);
    i32::try_from(found).map_err(|_| ConfigFault::Invalid(key, "a span"))
}

fn settings(chosen: &Chosen) -> Result<Settings, ConfigFault> {
    let span = |key| chosen.span(key).map(millis);
    let count = |key| {
        let found = i32::try_from(chosen.count(key)?);
        found.map_err(|_| ConfigFault::Invalid(key, "a number"))
    };
    let whole_days = |key| {
        let days = i32::try_from(chosen.span(key)?.as_secs() / 86_400);
        days.map_err(|_| ConfigFault::Invalid(key, "a span"))
    };
    let review = "onboarding.reviewInterval";
    Ok(Settings {
        code_length: chosen.count("onboarding.codeLength")?,
        code_lifetime: span("onboarding.codeLifetime")?,
        code_tries: count("onboarding.codeTries")?,
        codes_per_day: count("onboarding.codesPerDay")?,
        max_attempts: count("onboarding.maxAttempts")?,
        application_lifetime: span("onboarding.applicationLifetime")?,
        unfinished_retention: span("onboarding.unfinishedRetention")?,
        enquiry_interval: span("onboarding.enquiryInterval")?,
        staff_after: millis(STAFF_AFTER),
        check_wait: span("onboarding.checkWait")?,
        // Set anew for each moment, because business days have no fixed length.
        review_deadline: 0,
        closure_wait: span("onboarding.closureWait")?,
        closure_notice: closure_notice(chosen),
        former_access: span("onboarding.formerAccess")?,
        review_days_high: days(chosen, review, "high")?,
        review_days_medium: days(chosen, review, "medium")?,
        review_days_low: days(chosen, review, "low")?,
        review_reminder_days: whole_days("onboarding.reviewReminder")?,
        review_grace_days: whole_days("onboarding.reviewGrace")?,
        assisted_per_day: count("onboarding.assistedPerDay")?,
        handover_lifetime: span("onboarding.handoverLifetime")?,
        max_image_bytes: LARGEST_IMAGE,
    })
}

fn review(chosen: &Chosen) -> Result<Within, ConfigFault> {
    let key = "onboarding.reviewDeadline";
    if let Ok(span) = chosen.span(key) {
        return Ok(Within::Span(span));
    }
    let days = chosen.text_at(key, 0).and_then(|t| t.strip_suffix(" bd"));
    let days = days.and_then(|days| days.parse().ok());
    let days = days.ok_or(ConfigFault::Invalid(key, "a span or business days"))?;
    Ok(Within::BusinessDays(days))
}

/// The levels in use, the registers of identity numbers and the lowest age of the country.
fn law(chosen: &Chosen) -> Result<(Vec<String>, Vec<String>, u16), ConfigFault> {
    const AGE: &str = "ages.customerMin";
    let least = chosen
        .law_number(AGE)
        .and_then(|least| least.try_into().ok());
    let least = least.ok_or(ConfigFault::Invalid(AGE, "an age"))?;
    let registers = chosen.law_words("registers.identity");
    Ok((chosen.law_words("levels.used"), registers, least))
}

/// The lowest age of a registration: that of the country, and that of majority unless the
/// country says that a minor may have a product.
fn adults(chosen: &Chosen, least: u16, majority: u32) -> Result<u16, ConfigFault> {
    const KEY: &str = "ages.minorProductsAllowed";
    if chosen.law_flag(KEY) == Some(true) {
        return Ok(least);
    }
    let majority = u16::try_from(majority);
    let majority = majority.map_err(|_| ConfigFault::Invalid("party.majorityAge", "an age"))?;
    Ok(least.max(majority))
}

/// The purposes that a registration asks for, each where the release holds its text. None of
/// them is needed for a wallet (`CNS-005`): without the one for the face an outlet helps.
const OFFERED: [&str; 1] = ["biometric_check"];

impl Country {
    /// Reads the country of a release.
    ///
    /// # Errors
    /// Names the key of a value that cannot be used.
    pub(crate) fn of(chosen: &Chosen, release: &Release) -> Result<Self, StartFault> {
        let defined = LEVELS.into_iter();
        let defined: Vec<_> = defined
            .filter(|level| !codes(chosen, level, "documents").is_empty())
            .collect();
        let (levels_used, registers, least) = law(chosen)?;
        let parties = Chosen::released(PARTIES, release)?;
        let majority = parties.count("party.majorityAge")?;
        let minimum_age = adults(chosen, least, majority)?;
        let texts = Terms::of(release.all());
        Ok(Self {
            languages: rulings::languages(release.all()),
            texts: texts.ok_or(ConfigFault::Invalid(terms::KIND, "texts"))?,
            registers,
            journeys: journeys(chosen, &defined),
            levels: defined.into_iter().map(str::to_owned).collect(),
            levels_used,
            link_levels: link_levels(chosen),
            minimum_age,
            review_fallback_level: chosen.word("onboarding.reviewFallbackLevel")?.to_owned(),
            review: review(chosen)?,
            settings: settings(chosen)?,
        })
    }

    /// The registers of identity numbers of the country.
    pub(crate) fn registers(&self) -> &[String] {
        &self.registers
    }

    /// The terms in force at this moment, if everybody can read them: a text that lacks a
    /// language of the institution is offered to nobody.
    pub(crate) fn terms(&self, house: &House, now: Instant) -> Option<&Version> {
        self.text("terms", house, now)
    }

    /// The text in force for this purpose, on the same condition.
    pub(crate) fn text(&self, purpose: &str, house: &House, now: Instant) -> Option<&Version> {
        let text = self.texts.on(purpose, house.now(now).0)?;
        let read = self.languages.iter().all(|language| text.speaks(language));
        (read && !self.languages.is_empty()).then_some(text)
    }

    /// The rules as they hold at this moment; nothing if the calendar cannot tell the day.
    pub(crate) fn pack(&self, house: &House, now: Instant) -> Option<Pack> {
        let deadline = match self.review {
            Within::Span(span) => millis(span),
            Within::BusinessDays(days) => {
                let end = house.ends(now, days)?.unix_millis();
                end.checked_sub(now.unix_millis())?
            }
        };
        let terms = self.terms(house, now);
        Some(Pack {
            country: house.country.clone(),
            levels: self.levels.clone(),
            levels_used: self.levels_used.clone(),
            journeys: self.journeys.clone(),
            languages: self.languages.clone(),
            // No request can name an empty version, so that without terms the step stays open.
            terms_version: terms.map_or_default(|text| text.version.as_str().to_owned()),
            purposes: OFFERED
                .iter()
                .filter_map(|purpose| {
                    let text = self.text(purpose, house, now)?;
                    Some(((*purpose).to_owned(), text.version.as_str().to_owned()))
                })
                .collect(),
            minimum_age: self.minimum_age,
            // Nobody proves a guardian yet.
            minor: None,
            today: BusinessDate::parse(&house.now(now).0.to_string()).ok()?,
            link_levels: self.link_levels.clone(),
            review_fallback_level: self.review_fallback_level.clone(),
            settings: Settings {
                review_deadline: deadline,
                ..self.settings
            },
        })
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use serde_json::json;

    use super::*;

    const REGISTER: &str = include_str!("../../../../registers/settings/onboarding.json");

    // Verifies: CFG-113.
    #[test]
    fn the_program_reads_every_setting_of_registration() {
        let day = 86_400_000;
        let read = |register: &str| settings(&Chosen::delivered(register).unwrap()).unwrap();
        let delivered = read(REGISTER);
        assert_eq!(delivered.closure_notice, 180 * day);
        assert_eq!(delivered.former_access, 366 * day);
        let shown = |settings: &Settings| format!("{settings:?}");
        // Each other value in force is another value of the module, never the delivered one.
        let changed = [
            ("onboarding.applicationLifetime", "20 d"),
            ("onboarding.unfinishedRetention", "10 d"),
            ("onboarding.maxAttempts", "4"),
            ("onboarding.codeLength", "8"),
            ("onboarding.codeLifetime", "7 min"),
            ("onboarding.codeTries", "3"),
            ("onboarding.codesPerDay", "6"),
            ("onboarding.enquiryInterval", "9 min"),
            ("onboarding.checkWait", "2 h"),
            ("onboarding.assistedPerDay", "31"),
            ("onboarding.handoverLifetime", "2 d"),
            ("onboarding.closureWait", "3 d"),
            ("onboarding.formerAccess", "2 y"),
            (
                "onboarding.reviewInterval",
                "high 180 d, medium 2 y, low 3 y",
            ),
            ("onboarding.reviewReminder", "8 d"),
            ("onboarding.reviewGrace", "0 d"),
        ];
        let with = |key: &str, value: &str| {
            let mut register: serde_json::Value = serde_json::from_str(REGISTER).unwrap();
            let rows = register.get_mut("settings").unwrap();
            for row in rows.as_array_mut().unwrap() {
                let own = row.get("keys").and_then(|keys| keys.get(0));
                if own.and_then(serde_json::Value::as_str) == Some(key) {
                    let row = row.as_object_mut().unwrap();
                    row.insert("default".to_owned(), value.into());
                }
            }
            register.to_string()
        };
        for (key, value) in changed {
            assert_ne!(shown(&read(&with(key, value))), shown(&delivered), "{key}");
        }
        let reviewed = read(&with(
            "onboarding.reviewInterval",
            "high 180 d, medium 2 y, low 3 y",
        ));
        let days = (reviewed.review_days_high, reviewed.review_days_medium);
        assert_eq!((days, reviewed.review_days_low), ((180, 730), 1095));
        let deadline =
            |value| review(&Chosen::delivered(&with("onboarding.reviewDeadline", value)).unwrap());
        assert!(matches!(deadline("3 bd"), Ok(Within::BusinessDays(3))));
        assert!(matches!(deadline("5 h"), Ok(Within::Span(_))));
        assert!(deadline("soon").is_err());
        let level = Chosen::delivered(&with("onboarding.reviewFallbackLevel", "`level0`"));
        let level = level.unwrap();
        assert_eq!(
            level.word("onboarding.reviewFallbackLevel").unwrap(),
            "level0"
        );
    }

    // Verifies: ONB-076, ONB-052, CFG-113.
    #[test]
    fn the_country_says_how_long_a_notice_is_and_which_data_of_a_bank_hold_a_level() {
        let base = include_str!("../../../../countries/xb/pack.json");
        let own = include_str!("../../../../countries/xu/pack.json");
        let of = |register: &str, values: &[(&str, serde_json::Value)]| {
            let pack = Chosen::pack_with(own, values).unwrap();
            Chosen::of_pack(register, &pack, Some(base)).unwrap()
        };
        let days = |days: u64| millis(Duration::from_hours(days * 24));
        let chosen = REGISTER.replace("\"country value\"", "\"60 d\"");
        assert_ne!(chosen, REGISTER);
        let own = of(&chosen, &[]).span("onboarding.closureNotice");
        assert_eq!(own.map(millis).unwrap(), days(60));
        let law = |least: u32| [("accounts.closureNotice", json!(least))];
        // No rule, the country alone, the institution above it and below it.
        let word = |word: &str| [("accounts.closureNotice", json!(word))];
        assert_eq!(closure_notice(&of(REGISTER, &word("none"))), days(180));
        assert_eq!(closure_notice(&of(&chosen, &word("none"))), days(60));
        assert_eq!(closure_notice(&of(REGISTER, &law(30))), days(30));
        assert_eq!(closure_notice(&of(&chosen, &law(30))), days(60));
        assert_eq!(closure_notice(&of(&chosen, &law(90))), days(90));

        assert_eq!(link_levels(&of(REGISTER, &[])), []);
        let values = [
            ("levels.1.bankData", json!(["name_and_date", "document"])),
            ("levels.2.bankData", json!(["document"])),
        ];
        let found = link_levels(&of(REGISTER, &values));
        let found: Vec<_> = found
            .iter()
            .map(|(c, l)| (c.as_str(), l.as_str()))
            .collect();
        assert_eq!(found, [("document", "level2"), ("name_and_date", "level1")]);
    }

    // Verifies: CFG-113, ONB-001.
    #[test]
    fn where_the_country_allows_no_minor_the_age_is_that_of_majority() {
        let own = include_str!("../../../../countries/xu/pack.json");
        let of = |allowed: bool| {
            let values = [("ages.minorProductsAllowed", json!(allowed))];
            let pack = Chosen::pack_with(own, &values).unwrap();
            let base = include_str!("../../../../countries/xb/pack.json");
            let chosen = Chosen::of_pack(REGISTER, &pack, Some(base)).unwrap();
            adults(&chosen, 16, 18).unwrap()
        };
        assert_eq!((of(false), of(true)), (18, 16));
    }

    // Verifies: CFG-113, ONB-001.
    #[test]
    fn levels_registers_and_age_are_those_of_the_country() {
        let base = include_str!("../../../../countries/xb/pack.json");
        let own = include_str!("../../../../countries/xu/pack.json");
        let of = |pack: &str| Chosen::of_pack(REGISTER, pack, Some(base)).unwrap();
        let country = of(own);
        // The age is that of the whole country, not that of one of its parts.
        let (used, registers, least) = law(&country).unwrap();
        assert_eq!(
            (used, least),
            (["level1", "level2"].map(str::to_owned).to_vec(), 18)
        );
        assert_eq!(registers, ["union_register_9"]);
        // The second level names the first, whose documents and checks it includes.
        let (first, second) = (asked(&country, "level1"), asked(&country, "level2"));
        let (first, second) = (first.unwrap(), second.unwrap());
        assert!(first.iter().all(|step| second.contains(step)), "{second:?}");
        assert!(second.len() > first.len());
        let other = Chosen::pack_with(
            own,
            &[
                ("levels.used", json!(["level1"])),
                ("registers.identity", json!(["register_a", "register_b"])),
                ("ages.customerMin", json!(20)),
                ("levels.1.documents", json!(["birth_date"])),
                ("levels.1.checks", json!(["phone_confirmed"])),
            ],
        );
        let other = of(&other.unwrap());
        let (used, registers, least) = law(&other).unwrap();
        assert_eq!((used, least), (vec!["level1".to_owned()], 20));
        assert_eq!(registers, ["register_a", "register_b"]);
        assert_eq!(asked(&other, "level1").unwrap(), ["personal_data", "phone"]);
        assert!(law(&Chosen::delivered(REGISTER).unwrap()).is_err());
    }

    // Verifies: ONB-001, ONB-014.
    #[test]
    fn a_code_stands_for_its_steps_and_an_unknown_one_for_none() {
        assert_eq!(
            steps_of("identity_document_live_photo").unwrap(),
            ["document", "face"]
        );
        for unknown in ["residence_proof", "two_staff", "level9", ""] {
            assert!(steps_of(unknown).is_none(), "{unknown}");
        }
        let new = rule("new_customer", "level1", &ALWAYS, &["phone", "register"]);
        assert_eq!(
            new.mandatory,
            [
                "phone",
                "language",
                "terms",
                "personal_data",
                "pin",
                "register"
            ]
        );
        let first = |one: &str, next: &str| new.before.contains(&(one.into(), next.into()));
        assert!(first("language", "terms") && first("personal_data", "register"));
        let only = onboarding::OnboardingJourneyStep {
            code: kit_contract::Code::parse("phone").unwrap(),
            optional: false,
        };
        let refused = onboarding::check_journey(&new, &[only]).unwrap_err();
        assert_eq!(refused, "mandatory:language");
    }
}
