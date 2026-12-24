// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The risk rating of a party (`RSK-070` to `RSK-073`, §18).

use kit_db::{RowId, Tx};
use kit_ids::{CalendarDate, CaseId, PartyId};

use crate::cases::{self, Derived, New};
use crate::fault::Fault;
use crate::queries::{LockSubjects, PutRating, RatingOf};
use crate::{
    RatingSettings, RiskEvent, RiskPartyRatingChanged, RiskRating, RiskRatingState, Settings,
};

/// The classes of a party that other modules know. What is not known is not given.
#[derive(Debug, Clone, Default)]
pub struct Profile {
    /// The country of residence.
    pub country: Option<String>,
    /// The class of the occupation, as `onboarding` gives it.
    pub occupation: Option<String>,
    /// The highest class of product in use.
    pub product: Option<String>,
    /// The channel of the registration.
    pub channel: Option<String>,
    /// The answer on a public function.
    pub public_function: Option<String>,
}

#[derive(Debug, Clone)]
pub(crate) struct Part {
    factor: &'static str,
    class: String,
    points: u32,
    weight: u32,
}

#[derive(Debug, Clone)]
pub(crate) struct Calculated {
    pub(crate) rating: &'static str,
    pub(crate) points: u32,
    parts: Vec<Part>,
}

const RATINGS: [&str; 4] = ["low", "medium", "high", "prohibited"];

pub(crate) fn rank(rating: &str) -> usize {
    RATINGS.iter().position(|r| *r == rating).unwrap_or(0)
}

/// Whole points of a sum of hundredths, half to even.
pub(crate) fn rounded(hundredths: u32) -> u32 {
    let (whole, rest) = (hundredths / 100, hundredths % 100);
    let up = rest > 50 || (rest == 50 && whole % 2 == 1);
    whole.saturating_add(u32::from(up))
}

fn sum(parts: &[Part]) -> u32 {
    let each = parts.iter().map(|p| p.points.saturating_mul(p.weight));
    rounded(each.fold(0, u32::saturating_add)).min(100)
}

fn country_class(settings: &RatingSettings, home: &str, country: Option<&str>) -> &'static str {
    let (Some(country), Some(high)) = (country, &settings.high_risk_countries) else {
        return "unknown";
    };
    if high.iter().any(|c| c == country) {
        "high_risk"
    } else if settings.raised_countries.iter().any(|c| c == country) {
        "raised"
    } else if country == home {
        "home"
    } else {
        "other"
    }
}

/// The rating of these classes (`RSK-070`, `RSK-071`): always the same for the same ones.
pub(crate) fn calculate(
    settings: &RatingSettings,
    home: &str,
    profile: &Profile,
    behaviour: &str,
    matched: bool,
) -> Calculated {
    let country = country_class(settings, home, profile.country.as_deref());
    let parts: Vec<Part> = settings
        .factors
        .iter()
        .map(|factor| {
            let given = match factor.name {
                "country" => Some(country),
                "occupation" => profile.occupation.as_deref(),
                "product" => profile.product.as_deref(),
                "channel" => profile.channel.as_deref(),
                "behaviour" => Some(behaviour),
                _ => profile.public_function.as_deref(),
            };
            let found = factor.classes.iter().find(|(c, _)| Some(*c) == given);
            let (class, points) = found.map_or(("unknown", factor.unknown), |f| *f);
            Part {
                factor: factor.name,
                class: class.to_owned(),
                points,
                weight: factor.weight,
            }
        })
        .collect();
    let points = sum(&parts);
    let public = matches!(
        profile.public_function.as_deref(),
        Some("former" | "present_or_related")
    );
    let rating = if matched {
        "prohibited"
    } else if public || country == "high_risk" || points >= settings.high {
        "high"
    } else if points >= settings.medium {
        "medium"
    } else {
        "low"
    };
    Calculated {
        rating,
        points,
        parts,
    }
}

fn written(parts: &[Part]) -> String {
    let list = parts.iter().map(|p| {
        serde_json::json!({"factor": p.factor, "class": p.class, "points": p.points,
            "weight": p.weight})
    });
    serde_json::Value::from(list.collect::<Vec<_>>()).to_string()
}

/// A stored rating.
#[derive(Debug, Clone)]
pub(crate) struct Stored {
    pub(crate) rating: String,
    pub(crate) state: String,
    pub(crate) points: i32,
    pub(crate) factors: String,
    pub(crate) set_by: String,
    pub(crate) review_at: String,
    pub(crate) floor: Option<String>,
    pub(crate) raised_by: Option<String>,
}

pub(crate) async fn stored(tx: &mut Tx<'_>, party: &str) -> Result<Option<Stored>, Fault> {
    // Changes of one rating come one after the other.
    let key = [format!("rating:{party}")];
    tx.optional::<LockSubjects>((&key,)).await?;
    let row = tx.optional::<RatingOf>((party,)).await?;
    Ok(row.map(|r| Stored {
        rating: r.0,
        state: r.1,
        points: r.2,
        factors: r.3,
        set_by: r.4,
        review_at: r.5,
        floor: r.6,
        raised_by: r.7,
    }))
}

fn review_days(settings: &Settings, rating: &str) -> i32 {
    let [low, medium, high] = settings.rating.review_days;
    let days = match rating {
        "low" => low,
        "medium" => medium,
        _ => high,
    };
    i32::try_from(days).unwrap_or(0)
}

/// Who changes a stored rating, with the two persons of a change by staff.
pub(crate) struct Change<'a> {
    pub(crate) set_by: &'a str,
    pub(crate) signers: Option<(&'a str, &'a str)>,
    pub(crate) lift: bool,
}

/// Writes the rating, opens a case where it waits for two persons, and announces a change.
pub(crate) async fn write(
    tx: &mut Tx<'_>,
    settings: &Settings,
    party: &str,
    before: Option<&Stored>,
    after: &Stored,
    change: Change<'_>,
) -> Result<(), Fault> {
    let params = (
        party,
        &*after.rating,
        &*after.state,
        after.points,
        &*after.factors,
        change.set_by,
        review_days(settings, &after.rating),
        after.floor.as_deref(),
        after.raised_by.as_deref(),
        change.signers.map(|s| s.0),
        change.signers.map(|s| s.1),
        change.lift,
    );
    let review = tx.optional::<PutRating>(params).await?;
    let review = review.ok_or(Fault::Damaged)?.0;
    let same = before.is_some_and(|b| b.rating == after.rating && b.state == after.state);
    if same {
        return Ok(());
    }
    if after.state == "awaiting_acceptance" {
        let id = RowId::new(CaseId::derived(party, &review)?.to_bytes());
        let new = New {
            id,
            kind: "rating",
            subject: party,
            party: Some(party),
            parties: &[],
            seconds: settings.cases.deadline("rating"),
        };
        cases::open(tx, settings, new).await?;
    }
    announce(tx, party, &after.rating, &after.state, &review).await
}

pub(crate) async fn announce(
    tx: &mut Tx<'_>,
    party: &str,
    rating: &str,
    state: &str,
    review: &str,
) -> Result<(), Fault> {
    let event = RiskEvent::PartyRatingChanged(RiskPartyRatingChanged {
        party_id: PartyId::parse(party).map_err(|_| Fault::Damaged)?,
        rating: RiskRating::of(rating).ok_or(Fault::Damaged)?,
        state: RiskRatingState::of(state).ok_or(Fault::Damaged)?,
        review_date: CalendarDate::parse(review).map_err(|_| Fault::Damaged)?,
    });
    kit_events::write(tx, party, &event).await?;
    Ok(())
}

/// The rating after a calculation: it never lifts `prohibited`, never passes below what
/// staff set, and never ends the wait for two persons.
pub(crate) fn merged(before: Option<&Stored>, found: &Calculated) -> Stored {
    let mut rating = found.rating;
    let floor = before.and_then(|b| b.floor.clone());
    if let Some(floor) = floor.as_deref() {
        let at = rank(rating).max(rank(floor));
        rating = RATINGS.get(at).copied().unwrap_or("prohibited");
    }
    let waits = before.is_some_and(|b| b.state == "awaiting_acceptance");
    if let Some(before) = before
        && (waits || before.rating == "prohibited")
    {
        let at = rank(rating).max(rank(&before.rating));
        rating = RATINGS.get(at).copied().unwrap_or("prohibited");
    }
    let rises = rating == "high" && before.is_none_or(|b| rank(&b.rating) < rank("high"));
    let awaiting = rating == "high" && (rises || waits);
    let points = i32::try_from(found.points).unwrap_or(100);
    Stored {
        rating: rating.to_owned(),
        state: if awaiting {
            "awaiting_acceptance".to_owned()
        } else {
            "current".to_owned()
        },
        points,
        factors: written(&found.parts),
        set_by: "calculation".to_owned(),
        review_at: String::new(),
        floor,
        raised_by: before.and_then(|b| b.raised_by.clone()),
    }
}

#[cfg(test)]
mod tests {
    use super::{Profile, calculate};
    use crate::RatingSettings;

    fn profile(country: &str, public: &str) -> Profile {
        let word = |w: &str| Some(w.to_owned());
        Profile {
            country: word(country),
            occupation: word("cash_intensive"),
            product: word("cross_border"),
            channel: word("agent_assisted"),
            public_function: word(public),
        }
    }

    // Verifies: RSK-070, RSK-071. Example: RSK-070/a.
    #[test]
    fn the_points_and_what_is_high_whatever_they_are() {
        let settings = RatingSettings {
            high_risk_countries: Some(vec!["XX".to_owned()]),
            ..RatingSettings::default()
        };
        let of = |p: &Profile, matched| calculate(&settings, "CM", p, "raised", matched);
        let found = of(&profile("CM", "none"), false);
        assert_eq!((found.points, found.rating), (46, "medium"));
        assert_eq!(of(&profile("XX", "none"), false).rating, "high");
        assert_eq!(of(&profile("CM", "former"), false).rating, "high");
        assert_eq!(of(&profile("CM", "none"), true).rating, "prohibited");
        // What is not known never lowers: an unreadable list of countries is unknown.
        let unread = RatingSettings::default();
        let blind = calculate(&unread, "CM", &profile("CM", "none"), "raised", false);
        assert_eq!(blind.points, 58);
    }
}
