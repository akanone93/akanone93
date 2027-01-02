// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What the institution and the country pack say about persons, consents and incidents.

use std::sync::Arc;

use configuration::retention;
use configuration::terms::{self, Terms};
use consent::{ConsentPurpose, ConsentTermsMode, ConsentTermsRequirement, Due, StepRule, Text};
use kit_contract::Code;
use kit_ids::{CalendarDate, Instant};
use kit_program::config::ConfigFault;
use parties::PartyNameScript;
use standing::{Chosen, Place, Release, Residency};

/// The settings of `parties`, which `consent` follows for the age of majority.
pub(crate) const SIGN_IN: &str = include_str!("../../../../registers/settings/identity.json");
pub(crate) const PARTIES: &str = include_str!("../../../../registers/settings/parties.json");

fn small<T: TryFrom<u32>>(chosen: &Chosen, key: &'static str) -> Result<T, ConfigFault> {
    let found = T::try_from(chosen.count(key)?);
    found.map_err(|_| ConfigFault::Invalid(key, "a smaller number"))
}

/// The codes of a list; an empty list would refuse everybody, so it is a fault.
fn codes(chosen: &Chosen, key: &'static str) -> Result<Vec<Code>, ConfigFault> {
    let words = (0..).map_while(|at| chosen.text_at(key, at));
    let codes: Result<Vec<Code>, _> = words.map(Code::parse).collect();
    let codes = codes.ok().filter(|c| !c.is_empty());
    codes.ok_or(ConfigFault::Invalid(key, "a list of codes"))
}

/// Data keys that may be opened in a minute, of contacts and of protected fields (`PTY-018`).
/// Both are signed values: the program raises neither by itself (W-0037, Q-22). The number of
/// customers counts in whole hundred thousands, the first one always.
pub(crate) fn openings(chosen: &Chosen) -> Result<(u32, u32), ConfigFault> {
    const SHARE: &str = "party.protectedRate";
    let size = chosen
        .count("party.customersSigned")?
        .div_ceil(100_000)
        .max(1);
    let protected = chosen.count(SHARE)?.checked_mul(size);
    let protected = protected.ok_or(ConfigFault::Invalid(SHARE, "a smaller number"))?;
    Ok((chosen.count("party.contactRate")?, protected))
}

/// The waiting time of a change of number: that of the institution, and never below the time
/// for which the country limits a new device.
fn cooling_off(chosen: &Chosen) -> Result<core::time::Duration, ConfigFault> {
    const KEY: &str = "identity.coolingOff";
    let hours =
        |hours: u32| core::time::Duration::from_secs(u64::from(hours).saturating_mul(3_600));
    let law = chosen.law_number("devices.newDeviceHours").map(hours);
    let own = chosen.span(KEY)?.max(law.unwrap_or_default());
    let fits = own <= hours(14 * 24);
    fits.then_some(own)
        .ok_or(ConfigFault::Invalid(KEY, "at most 14 days"))
}

/// Whether a new person is found by phone contacts before a choice (`PTY-051`).
fn findable(chosen: &Chosen) -> Result<bool, ConfigFault> {
    const KEY: &str = "party.findableDefault";
    match chosen.word(KEY)? {
        "on" => Ok(true),
        "off" => Ok(false),
        _ => Err(ConfigFault::Invalid(KEY, "on or off")),
    }
}

/// Where data may go (`CNS-072`): the places of the law, or fewer of them where the
/// institution names its own.
fn places(chosen: &Chosen, law: Vec<String>) -> Result<Vec<String>, ConfigFault> {
    const KEY: &str = "consent.dataLocations";
    if chosen.text_at(KEY, 0) == Some("the country of the institution") {
        return Ok(law);
    }
    let own = chosen.words(KEY);
    let fits = !own.is_empty() && own.iter().all(|one| law.contains(one));
    fits.then_some(own)
        .ok_or(ConfigFault::Invalid(KEY, "places that the law allows"))
}

pub(crate) fn persons(
    chosen: &Chosen,
    sign_in: &Chosen,
    place: &Place,
    institution: &str,
) -> Result<parties::Settings, ConfigFault> {
    let share = chosen.count("party.ownerThreshold")?.checked_mul(10_000);
    let share = share.and_then(|share| i32::try_from(share).ok());
    let script = chosen.law_word("names.paymentScript");
    Ok(parties::Settings {
        cooling_off: cooling_off(sign_in)?,
        data_key_cache: chosen.span("party.dataKeyCache")?,
        key_timeout: chosen.span("party.keyTimeout")?,
        search_max_results: small(chosen, "party.searchMaxResults")?,
        claim_holder_period: chosen.span("party.claimHolderPeriod")?,
        contact_proof_lifetime: chosen.span("party.contactProofLifetime")?,
        claim_check_lifetime: chosen.span("party.claimCheckLifetime")?,
        staff_reveal_daily_max: chosen.count("party.staffRevealDailyMax")?,
        time_zone: Arc::from(place.zone_name.as_str()),
        institution: Arc::from(institution),
        payment_script: match script.as_deref() {
            Some("latin") => Some(PartyNameScript::Latin),
            Some("local") => Some(PartyNameScript::Local),
            _ => None,
        },
        owner_threshold: share.ok_or(ConfigFault::Invalid("party.ownerThreshold", "percent"))?,
        majority_age: small(chosen, "party.majorityAge")?,
        majority_notice_days: small(chosen, "party.majorityNoticeDays")?,
        relation_proposal_lifetime: chosen.span("party.relationProposalLifetime")?,
        helper_max_days: small(chosen, "party.helperMaxDays")?,
        findable_default: findable(chosen)?,
        document_reminder_days: small(chosen, "party.documentReminderDays")?,
        document_grace_days: small(chosen, "party.documentGrace")?,
        contact_match_request_max: small(chosen, "party.contactMatchRequestMax")?,
        contact_match_daily_max: chosen.count("party.contactMatchDailyMax")?,
        text_max_length: small(chosen, "party.textMaxLength")?,
        care_needs: codes(chosen, "party.careNeeds")?,
        care_contacts: codes(chosen, "party.careContacts")?,
        care_max_days: small(chosen, "party.careMaxDays")?,
    })
}

/// What `consent` knows of the institution.
pub(crate) struct Known {
    pub(crate) settings: consent::Settings,
    steps: Vec<(String, StepRule)>,
    place: Option<Place>,
    locations: Vec<String>,
    residency: Residency,
    terms: Terms,
    /// How long each category is kept; nothing without a release, which changes no rule.
    pub(crate) retention: Option<Vec<consent::RetentionRule>>,
    /// `party.majorityAge`; nothing without a release.
    majority: Option<u8>,
}

/// The rules of the document `retention`, each with the minimum of the law.
fn kept(chosen: &Chosen, release: &Release) -> Result<Vec<consent::RetentionRule>, ConfigFault> {
    let wrong = ConfigFault::Invalid(retention::KIND, "periods not below the law");
    let rules = retention::rules(release.all(), |key| chosen.law_number(key)).ok_or(wrong)?;
    let rules = rules.into_iter().map(|rule| {
        Some(consent::RetentionRule {
            action: Some(match &*rule.action {
                "delete" => consent::Action::Delete,
                "anonymise" => consent::Action::Anonymise,
                "erase_party" => consent::Action::EraseParty,
                _ => return None,
            }),
            category: rule.category,
            period_days: Some(rule.period_days),
            start_event: Some(rule.start_event),
            law: rule.law.map(str::to_owned),
            minimum_days: rule.minimum_days,
        })
    });
    let rules: Option<Vec<_>> = rules.collect();
    rules.ok_or(ConfigFault::Invalid(retention::KIND, "an action"))
}

impl Known {
    /// What is known without a release: the values of the document, and nothing of the country.
    pub(crate) fn nothing() -> Self {
        Self {
            settings: consent::Settings::default(),
            steps: Vec::new(),
            place: None,
            locations: Vec::new(),
            residency: Residency::default(),
            terms: Terms::default(),
            retention: None,
            majority: None,
        }
    }

    pub(crate) fn of(
        chosen: &Chosen,
        place: &Place,
        release: &Release,
    ) -> Result<Self, ConfigFault> {
        let point = |at| {
            let found = u8::try_from(chosen.count_at("consent.reminderPoints", at)?);
            found.map_err(|_| ConfigFault::Invalid("consent.reminderPoints", "percent"))
        };
        let steps = chosen.law_words("incidents.steps");
        let steps = steps.iter().map(|line| step(line));
        let steps: Option<Vec<_>> = steps.collect();
        let locations = chosen.law_words("data.location");
        let mut settings = consent::Settings {
            identity_confirm_lifetime: chosen.span("consent.identityConfirmLifetime")?,
            part_timeout: chosen.span("consent.partTimeout")?,
            export_lifetime: chosen.span("consent.exportLifetime")?,
            receiver_notice_retry: chosen.span("consent.receiverNoticeRetry")?,
            lifetime: chosen.span("consent.lifetime")?,
            incident_notice_period: chosen.span("consent.incidentNoticePeriod")?,
            supervisor_hours: chosen.law_number("incidents.supervisorHours"),
            fraud_report_hours: chosen.law_number("incidents.fraudReportHours"),
            majority_grace: chosen.span("consent.majorityGrace")?,
            reminder_points: [point(0)?, point(1)?],
            ..consent::Settings::default()
        };
        let deadline = chosen.spans("consent.requestDeadline").into_iter().min();
        settings.request_deadline =
            deadline.ok_or(ConfigFault::Invalid("consent.requestDeadline", "a span"))?;
        if let Some(law) = chosen.law_number("incidents.dataBreachHours") {
            let law = core::time::Duration::from_secs(u64::from(law).saturating_mul(3_600));
            settings.incident_notice_period = settings.incident_notice_period.min(law);
        }
        Ok(Self {
            settings,
            steps: steps.ok_or(ConfigFault::Invalid("incidents.steps", "steps"))?,
            place: Some(place.clone()),
            majority: Some(small(
                &Chosen::released(PARTIES, release)?,
                "party.majorityAge",
            )?),
            terms: Terms::of(release.all()).ok_or(ConfigFault::Invalid(terms::KIND, "texts"))?,
            retention: Some(kept(chosen, release)?),
            residency: Residency::of(release)?,
            locations: places(
                chosen,
                if locations.is_empty() {
                    vec![place.country.clone()]
                } else {
                    locations
                },
            )?,
        })
    }

    /// The steps of a class, and those of every class that the module does not know: a person
    /// says whether they apply, and no duty of the country is left out in silence.
    pub(crate) fn steps(&self, class: &str) -> Option<Vec<StepRule>> {
        self.place.as_ref()?;
        let applies = |of: &str| of == class || !matches!(of, "I1" | "I2" | "I3" | "I4");
        let all = self.steps.iter().filter(|(of, _)| applies(of));
        Some(all.map(|(_, rule)| rule.clone()).collect())
    }

    pub(crate) fn ends(&self, from: Instant, days: u32) -> Option<Instant> {
        self.place.as_ref()?.ends(from, u16::try_from(days).ok()?)
    }

    /// The text of a purpose that is in force at a moment, if it exists in this language.
    pub(crate) fn text(
        &self,
        purpose: ConsentPurpose,
        language: &str,
        at: Instant,
    ) -> Option<Text> {
        let today = self.place.as_ref()?.now(at).0;
        let version = self.terms.on(purpose.code(), today)?;
        version.speaks(language).then(|| Text {
            id: version.text.as_str().to_owned(),
            version: version.version.as_str().to_owned(),
        })
    }

    /// The version of what is accepted that is in force at a moment, for each of its purposes.
    pub(crate) fn accepted(&self, at: Instant) -> Vec<ConsentTermsRequirement> {
        let Some(place) = self.place.as_ref() else {
            return Vec::new();
        };
        let today = place.now(at).0;
        let both = [ConsentPurpose::Terms, ConsentPurpose::PrivacyNotice].into_iter();
        let both = both.filter_map(|purpose| {
            let version = self.terms.on(purpose.code(), today)?;
            // The last day counts to its end.
            let accept_by = match version.accept_by {
                Some(last) => Some(place.starts(last.plus_days(1)?)?),
                None => None,
            };
            Some(ConsentTermsRequirement {
                text_id: version.text.clone(),
                text_version: version.version.clone(),
                purpose,
                mode: match accept_by {
                    Some(_) => ConsentTermsMode::MustAccept,
                    None => ConsentTermsMode::Notice,
                },
                effective_from: place.starts(version.from)?,
                accept_by,
            })
        });
        both.collect()
    }

    /// The age of majority and the day of the institution.
    pub(crate) fn majority(&self, at: Instant) -> Option<(u8, CalendarDate)> {
        Some((self.majority?, self.place.as_ref()?.now(at).0))
    }

    /// The places of the pack; where the institution has stated its table, only those of them
    /// that the table names on this day.
    pub(crate) fn locations(&self, at: Instant) -> Vec<String> {
        let mut all = self.locations.clone();
        if self.residency.stated() {
            let today = self.place.as_ref().map(|place| place.now(at).0);
            all.retain(|one| today.is_some_and(|today| self.residency.names(one, today)));
        }
        all
    }

    /// The permits that end, each with the moment after its last day.
    pub(crate) fn permits(&self) -> Vec<(String, Instant)> {
        let Some(place) = self.place.as_ref() else {
            return Vec::new();
        };
        let ends = |last: CalendarDate| place.starts(last.plus_days(1)?);
        let all = self.residency.ending();
        all.filter_map(|(name, last)| Some((name, ends(last)?)))
            .collect()
    }
}

/// `<class> <receiver> [<n>_hours|<n>_business_days|<n>_months|without_delay] [<form>]`; a step
/// without a time is due at once.
fn step(line: &str) -> Option<(String, StepRule)> {
    let mut words = line.split(' ').filter(|word| !word.is_empty());
    let (class, receiver) = (words.next()?, words.next()?);
    let mut rest = words.next();
    let due = rest.and_then(time);
    if due.is_some() {
        rest = words.next();
    }
    let rule = StepRule {
        receiver: receiver.to_owned(),
        form: rest.unwrap_or("letter").to_owned(),
        due: due.unwrap_or(Due::WithoutDelay),
    };
    words.next().is_none().then(|| (class.to_owned(), rule))
}

fn time(word: &str) -> Option<Due> {
    if word == "without_delay" {
        return Some(Due::WithoutDelay);
    }
    let (count, unit) = word.split_once('_')?;
    let count = count.parse().ok()?;
    match unit {
        "hours" => Some(Due::Hours(count)),
        "business_days" => Some(Due::BusinessDays(count)),
        "months" => Some(Due::Months(count)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "a test may stop")]

    use consent::Due;

    use super::{
        Chosen, Code, PARTIES, SIGN_IN, codes, cooling_off, findable, openings, places, small, step,
    };

    // Verifies: CFG-113, PTY-051, CNS-072.
    #[test]
    fn a_choice_of_the_institution_is_obeyed_and_none_goes_beyond_the_law() {
        let of = |word: &str| {
            let register = PARTIES.replace("\"off\"", &format!("\"{word}\""));
            findable(&Chosen::delivered(&register).unwrap())
        };
        assert!(!of("off").unwrap());
        assert!(of("on").unwrap());
        let unclear = of("maybe").unwrap_err().to_string();
        assert!(unclear.contains("party.findableDefault"), "{unclear}");
        let consent = include_str!("../../../../registers/settings/consent.json");
        let law = || vec!["XA".to_owned(), "XU".to_owned()];
        let at = |value: &str| {
            let register = consent.replace("the country of the institution", value);
            places(&Chosen::delivered(&register).unwrap(), law())
        };
        assert_eq!(at("the country of the institution").unwrap(), law());
        assert_eq!(at("XU").unwrap(), ["XU"]);
        let beyond = at("XB").unwrap_err().to_string();
        assert!(beyond.contains("consent.dataLocations"), "{beyond}");
    }

    // Verifies: CFG-113, PTY-025.
    #[test]
    fn a_change_of_number_waits_at_least_as_long_as_a_new_device() {
        let base = include_str!("../../../../countries/xb/pack.json");
        let own = include_str!("../../../../countries/xu/pack.json");
        let wait = |hours: i64| {
            let pack = Chosen::pack_with(own, &[("devices.newDeviceHours", hours.into())]);
            let chosen = Chosen::of_pack(SIGN_IN, &pack.unwrap(), Some(base)).unwrap();
            cooling_off(&chosen).map(|time| time.as_secs().div_euclid(3_600))
        };
        assert_eq!(wait(12).unwrap(), 24);
        assert_eq!(wait(48).unwrap(), 48);
        let refused = wait(15 * 24);
        assert!(matches!(
            refused,
            Err(super::ConfigFault::Invalid("identity.coolingOff", _))
        ));
    }

    // Verifies: CFG-113.
    #[test]
    fn a_step_of_the_pack_is_read_and_one_without_a_time_is_due_at_once() {
        let due = |line| step(line).map(|(_, rule)| rule.due);
        assert_eq!(due("I1 supervisor 4_hours"), Some(Due::Hours(4)));
        assert_eq!(
            due("I1 supervisor 3_business_days form"),
            Some(Due::BusinessDays(3))
        );
        assert_eq!(due("I2 supervisor 1_months"), Some(Due::Months(1)));
        assert_eq!(
            due("data_incident persons without_delay"),
            Some(Due::WithoutDelay)
        );
        assert_eq!(due("I1 supervisor"), Some(Due::WithoutDelay));
        assert_eq!(due("I1"), None);
        assert_eq!(due("I1 supervisor 4_hours form more"), None);
        assert_eq!(step("I1 a 4_hours paper").unwrap().1.form, "paper");
    }

    // Verifies: PTY-018, SCR-037.
    #[test]
    fn the_keys_opened_in_a_minute_follow_the_signed_number_of_customers() {
        let of = |customers: &str| {
            let register = PARTIES.replace("\"100 000\"", &format!("\"{customers}\""));
            openings(&Chosen::delivered(&register).unwrap())
        };
        assert_eq!(of("100 000").unwrap(), (60, 60));
        assert_eq!(of("1").unwrap(), (60, 60));
        assert_eq!(of("100 001").unwrap(), (60, 120));
        assert_eq!(of("2 000 000").unwrap(), (60, 1_200));
        assert!(of("many").is_err());
        let delivered = Chosen::delivered(PARTIES).unwrap();
        let counted = [
            "party.contactRate",
            "party.protectedRate",
            "party.customersSigned",
        ]
        .map(|key| delivered.count(key).unwrap());
        assert_eq!(counted, [60, 60, 100_000]);
    }

    #[test]
    fn the_lists_for_more_care_name_help_and_never_come_empty() {
        let chosen = Chosen::delivered(PARTIES).unwrap();
        let needs = codes(&chosen, "party.careNeeds").unwrap();
        let needs: Vec<&str> = needs.iter().map(Code::as_str).collect();
        let help = ["more_time", "clearer_words", "read_aloud", "trusted_person"];
        assert_eq!(needs, help);
        let contacts = codes(&chosen, "party.careContacts").unwrap();
        let contacts: Vec<&str> = contacts.iter().map(Code::as_str).collect();
        assert_eq!(contacts, ["app", "call", "branch"]);
        assert_eq!(small::<u16>(&chosen, "party.careMaxDays").unwrap(), 365);
        // As delivered no adult acts for another one.
        assert_eq!(small::<u16>(&chosen, "party.helperMaxDays").unwrap(), 0);
        let proof = chosen.span("party.contactProofLifetime").unwrap();
        assert_eq!(proof, core::time::Duration::from_hours(24));
        assert!(codes(&chosen, "party.unknown").is_err());
    }
}
