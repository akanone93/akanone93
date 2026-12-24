// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The risk rating of a party (`RSK-070` to `RSK-073`, §18).

use kit_contract::{Admitted, Approval, Code};
use kit_db::{Cause, Context, RowId, Tx};
use kit_errors::GeneralError;
use kit_ids::{CalendarDate, CaseId, PartyId};
use kit_money::Ppm;

use crate::cases::{self, Derived, New, conflict, staff};
use crate::fault::Fault;
use crate::once::Once;
use crate::queries::{
    CaseOf, LockSubjects, PutRating, QueueRating, QueueReviews, RatingCases, RatingDone, RatingDue,
    RatingOf,
};
use crate::{
    GetPartyRatingRequest, GetPartyRatingResponse, RatingSettings, RiskEvent, RiskFactor,
    RiskModule, RiskPartyRatingChanged, RiskRating, RiskRatingAction, RiskRatingSetBy,
    RiskRatingState, RiskRatingView, SetRatingRequest, SetRatingResponse, Settings, op,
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

fn rank(rating: &str) -> usize {
    RATINGS.iter().position(|r| *r == rating).unwrap_or(0)
}

/// Whole points of a sum of hundredths, half to even.
fn rounded(hundredths: u32) -> u32 {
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
struct Stored {
    rating: String,
    state: String,
    points: i32,
    factors: String,
    set_by: String,
    review_at: String,
    floor: Option<String>,
    raised_by: Option<String>,
}

async fn stored(tx: &mut Tx<'_>, party: &str) -> Result<Option<Stored>, Fault> {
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
struct Change<'a> {
    set_by: &'a str,
    signers: Option<(&'a str, &'a str)>,
    lift: bool,
}

/// Writes the rating, opens a case where it waits for two persons, and announces a change.
async fn write(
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

async fn announce(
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
fn merged(before: Option<&Stored>, found: &Calculated) -> Stored {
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

impl RiskModule {
    /// Calculates the rating of one party from its classes (`RSK-072`).
    async fn recalculate(
        &self,
        tx: &mut Tx<'_>,
        party: &str,
        profile: &Profile,
    ) -> Result<(), Fault> {
        let settings = self.ports.settings();
        let before = stored(tx, party).await?;
        let days = i32::try_from(settings.rating.behaviour_days).unwrap_or(365);
        let (behaviour, matched) = tx
            .optional::<RatingCases>((party, days))
            .await?
            .ok_or(Fault::Damaged)?;
        let found = calculate(
            &settings.rating,
            &settings.home_country,
            profile,
            &behaviour,
            matched,
        );
        let after = merged(before.as_ref(), &found);
        let change = Change {
            set_by: "calculation",
            signers: None,
            lift: false,
        };
        write(tx, &settings, party, before.as_ref(), &after, change).await
    }

    /// Announces the rating that a confirmed match has just set.
    pub(crate) async fn rating_changed(&self, tx: &mut Tx<'_>, party: &str) -> Result<(), Fault> {
        let now = stored(tx, party).await?.ok_or(Fault::Damaged)?;
        announce(tx, party, &now.rating, &now.state, &now.review_at).await
    }

    /// The ratings that are due: after a change of a factor, a case or on the review date.
    pub(crate) async fn rate_due(&self, ctx: &mut Context) -> Result<(), Fault> {
        let most = i64::from(self.ports.settings().upkeep_batch);
        ctx.transaction_boxed(Cause::operation("risk.RateParty"), |tx| {
            Box::pin(async move {
                tx.run::<QueueReviews>((most,)).await?;
                Ok::<_, Fault>(())
            })
        })
        .await?;
        let due = ctx
            .read_boxed(|rx| Box::pin(async move { rx.all::<RatingDue>((most,)).await }))
            .await?;
        for (party,) in due {
            // Without the classes the rating stays as it is, and stays due.
            let Some(profile) = self.ports.profile(&party).await else {
                continue;
            };
            let (party, profile) = (&*party, &profile);
            ctx.transaction_boxed(Cause::operation("risk.RateParty"), |tx| {
                Box::pin(async move {
                    self.recalculate(tx, party, profile).await?;
                    tx.run::<RatingDone>((party,)).await?;
                    Ok::<_, Fault>(())
                })
            })
            .await?;
        }
        Ok(())
    }

    /// Queues the calculation of a party, in the transaction of what changed.
    pub(crate) async fn queue_rating(tx: &mut Tx<'_>, party: &str) -> Result<(), Fault> {
        tx.run::<QueueRating>((party,)).await?;
        Ok(())
    }

    /// `risk.GetPartyRating`. The factor of behaviour is never shown: it would tell that a
    /// case of money laundering exists (`RSK-084`), and this operation cannot read that right.
    pub(crate) async fn party_rating(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::GetPartyRating>,
        request: GetPartyRatingRequest,
    ) -> Result<GetPartyRatingResponse, Fault> {
        let party = request.party_id.to_string();
        let person = admitted.principal().staff_id().map(|s| s.to_string());
        let (party, person) = (&*party, person.as_deref());
        let found = ctx
            .read_boxed(|rx| {
                Box::pin(async move {
                    if let Some(person) = person {
                        let own = [person.to_owned()];
                        let parties = [party.to_owned()];
                        let found = rx.optional::<crate::queries::Conflict>((&own, &parties));
                        if found.await?.is_none_or(|c| c.0) {
                            return Ok(None);
                        }
                    }
                    let row = rx.optional::<RatingOf>((party,)).await?;
                    Ok::<_, Fault>(row)
                })
            })
            .await?;
        let row = found.ok_or(Fault::General(GeneralError::NotFound))?;
        let shown = view(request.party_id, &row.0, &row.1, &row.3, &row.4, &row.5)?;
        Ok(GetPartyRatingResponse { rating: shown })
    }

    /// `risk.SetRating`: one person raises; two other persons accept, refuse or lower.
    pub(crate) async fn set_party_rating(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::SetRating>,
        request: SetRatingRequest,
    ) -> Result<SetRatingResponse, Fault> {
        let once = Once::of(admitted, &request)?;
        if let Some(first) = once.first(tx).await? {
            return Ok(first);
        }
        let party = request.party_id.to_string();
        let (person, second) = staff(admitted)?;
        let persons: Vec<String> = [Some(person.clone()), second.clone()]
            .into_iter()
            .flatten()
            .collect();
        let (own, related) = conflict(tx, &persons, core::slice::from_ref(&party)).await?;
        if own {
            return Err(Fault::General(GeneralError::NotFound));
        }
        if related {
            return Err(Fault::Own(crate::RiskError::ConflictOfInterest));
        }
        let before = stored(tx, &party).await?;
        let before = before.ok_or(Fault::General(GeneralError::NotFound))?;
        let wanted = request.rating.map(RiskRating::code);
        let mut after = before.clone();
        "staff".clone_into(&mut after.set_by);
        let change = if request.action == RiskRatingAction::Raise {
            raise(&mut after, &before, wanted, &person)?
        } else {
            let second = second.filter(|s| *s != person);
            admitted
                .demand(&[Approval::FourEyes, Approval::Reason])
                .map_err(Fault::General)?;
            let second = second.ok_or(Fault::Own(crate::RiskError::ConflictOfInterest))?;
            let raiser = before.raised_by.as_ref();
            if raiser == Some(&person) || raiser == Some(&second) {
                return Err(Fault::Own(crate::RiskError::ConflictOfInterest));
            }
            let lift = two(&mut after, &before, request.action, wanted)?;
            if before.state == "awaiting_acceptance" {
                accept_case(tx, &party, &person, &second, &after).await?;
            }
            Signed {
                first: person,
                second: Some(second),
                lift,
            }
        };
        let signers = change.second.as_deref().map(|s| (&*change.first, s));
        let settings = self.ports.settings();
        let changed = Change {
            set_by: "staff",
            signers,
            lift: change.lift,
        };
        write(tx, &settings, &party, Some(&before), &after, changed).await?;
        let row = tx.optional::<RatingOf>((&party,)).await?;
        let row = row.ok_or(Fault::Damaged)?;
        let shown = view(request.party_id, &row.0, &row.1, &row.3, &row.4, &row.5)?;
        let response = SetRatingResponse { rating: shown };
        once.keep(tx, &response).await?;
        Ok(response)
    }
}

struct Signed {
    first: String,
    second: Option<String>,
    lift: bool,
}

fn raise(
    after: &mut Stored,
    before: &Stored,
    wanted: Option<&str>,
    person: &str,
) -> Result<Signed, Fault> {
    let wanted = wanted.filter(|w| rank(w) > rank(&before.rating));
    let wanted = wanted.ok_or(Fault::invalid("rating"))?;
    wanted.clone_into(&mut after.rating);
    after.floor = Some(wanted.to_owned());
    after.raised_by = Some(person.to_owned());
    after.state = if wanted == "high" {
        "awaiting_acceptance".to_owned()
    } else {
        "current".to_owned()
    };
    Ok(Signed {
        first: person.to_owned(),
        second: None,
        lift: false,
    })
}

/// What two persons do; returns whether a confirmed match is lifted.
fn two(
    after: &mut Stored,
    before: &Stored,
    action: RiskRatingAction,
    wanted: Option<&str>,
) -> Result<bool, Fault> {
    let waits = before.state == "awaiting_acceptance";
    "current".clone_into(&mut after.state);
    match action {
        RiskRatingAction::Accept if waits => Ok(false),
        RiskRatingAction::Refuse if waits => {
            "prohibited".clone_into(&mut after.rating);
            after.floor = Some("prohibited".to_owned());
            Ok(false)
        }
        RiskRatingAction::Lower if !waits => {
            let wanted = wanted.filter(|w| rank(w) < rank(&before.rating));
            let wanted = wanted.ok_or(Fault::invalid("rating"))?;
            wanted.clone_into(&mut after.rating);
            after.floor = None;
            Ok(before.rating == "prohibited")
        }
        _ => Err(Fault::General(GeneralError::ChangedMeanwhile)),
    }
}

/// Ends the case of a rating that waited.
async fn accept_case(
    tx: &mut Tx<'_>,
    party: &str,
    first: &str,
    second: &str,
    after: &Stored,
) -> Result<(), Fault> {
    let Some((id, _)) = tx.optional::<CaseOf>((party, "rating")).await? else {
        return Ok(());
    };
    let mut case = cases::lock_row(tx, id).await?.ok_or(Fault::Damaged)?;
    let result = if after.rating == "prohibited" {
        "not_accepted"
    } else {
        "accepted"
    };
    "assigned".clone_into(&mut case.state);
    case.assigned_to = Some(first.to_owned());
    cases::save(tx, &mut case, None, "claimed", &[]).await?;
    "decided".clone_into(&mut case.state);
    case.proposed_by = Some(first.to_owned());
    case.result = Some(result.to_owned());
    cases::save(tx, &mut case, Some(second), "rating", &[]).await?;
    let result = crate::RiskCaseResult::of(result);
    cases::closed(tx, id, "rating", party, result).await
}

fn view(
    party: PartyId,
    rating: &str,
    state: &str,
    factors: &str,
    set_by: &str,
    review: &str,
) -> Result<RiskRatingView, Fault> {
    let list: Vec<serde_json::Value> = serde_json::from_str(factors).map_err(|_| Fault::Damaged)?;
    let number = |v: &serde_json::Value, name: &str| {
        let found = v.get(name).and_then(serde_json::Value::as_u64);
        found.and_then(|n| u32::try_from(n).ok()).unwrap_or(0)
    };
    let text = |v: &serde_json::Value, name: &str| {
        let found = v.get(name).and_then(serde_json::Value::as_str);
        Code::parse(found.unwrap_or("unknown")).map_err(|_| Fault::Damaged)
    };
    let mut shown = Vec::new();
    let mut total = 0_u32;
    for part in &list {
        if part.get("factor").and_then(serde_json::Value::as_str) == Some("behaviour") {
            continue;
        }
        let (points, weight) = (number(part, "points"), number(part, "weight"));
        total = total.saturating_add(points.saturating_mul(weight));
        let millionths =
            i32::try_from(weight.saturating_mul(10_000)).map_err(|_| Fault::Damaged)?;
        shown.push(RiskFactor {
            factor: text(part, "factor")?,
            class: text(part, "class")?,
            points,
            weight: Ppm::new(millionths).map_err(|_| Fault::Damaged)?,
        });
    }
    Ok(RiskRatingView {
        party_id: party,
        rating: RiskRating::of(rating).ok_or(Fault::Damaged)?,
        state: RiskRatingState::of(state).ok_or(Fault::Damaged)?,
        review_date: CalendarDate::parse(review).map_err(|_| Fault::Damaged)?,
        set_by: RiskRatingSetBy::of(set_by).ok_or(Fault::Damaged)?,
        points: rounded(total).min(100),
        factors: shown,
    })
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
