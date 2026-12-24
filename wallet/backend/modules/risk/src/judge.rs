// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The order of `risk.md` §4.2: own protection, block entries, rules; the strictest wins.

use kit_contract::{Code, UuidText};
use kit_db::{At, Tx};
use kit_ids::Instant;

use crate::facts::{Act, Gathered, moves_money};
use crate::fault::Fault;
use crate::once::uuid;
use crate::queries::{EntriesInEffect, Protections, Released, Standing, WarningAnswers};
use crate::release::InForce;
use crate::rules::{Rule, RuleSet};
use crate::{
    DecideRequest, RiskChallenge, RiskCustomerClass, RiskDecisionKind, RiskMatch, RiskOutcome,
    RiskRuleMode, RiskStartedBy, Settings,
};

/// The answer and why.
pub(crate) struct Verdict {
    pub(crate) outcome: RiskOutcome,
    pub(crate) reason: String,
    pub(crate) challenge: Option<RiskChallenge>,
    pub(crate) not_before: Option<Instant>,
    pub(crate) class: RiskCustomerClass,
    pub(crate) matches: Vec<RiskMatch>,
    /// What silent runs would have matched, as `content:rule`; without any effect.
    pub(crate) silent: Vec<String>,
    /// The reasons for which this act would be held, before any release.
    pub(crate) held: Vec<String>,
}

/// One reason against the act.
struct Against {
    outcome: RiskOutcome,
    priority: u32,
    reason: String,
    approval: Option<String>,
    warning: Option<String>,
    second_person: bool,
}

/// A fixed reason of the steps 1 to 4, which comes before every rule.
fn fixed(outcome: RiskOutcome, reason: &str) -> Against {
    Against {
        outcome,
        priority: 1_001,
        reason: reason.to_owned(),
        approval: None,
        warning: None,
        second_person: outcome == RiskOutcome::Challenge,
    }
}

const BY_INSTITUTION: &[&str] = &[
    "fee",
    "interest",
    "reversal",
    "adjustment",
    "dormancy_transfer",
];

/// Whether an own stop of the person stops this act (§4.2 step 1).
fn stoppable(request: &DecideRequest) -> bool {
    let kind = request.r#type.as_ref().map_or("", |c| c.as_str());
    let institution =
        request.started_by == Some(RiskStartedBy::Institution) && BY_INSTITUTION.contains(&kind);
    let repayment = request.started_by == Some(RiskStartedBy::Mandate) && kind == "loan_repayment";
    match request.kind {
        RiskDecisionKind::NewPayee
        | RiskDecisionKind::PhoneChange
        | RiskDecisionKind::CardOnline => true,
        RiskDecisionKind::LimitChange => request
            .action
            .as_ref()
            .is_none_or(|a| a.as_str() != "lift_stop"),
        other => moves_money(other) && !institution && !repayment,
    }
}

/// Step 1. Returns whether a stop of the person is active.
async fn protection(
    tx: &mut Tx<'_>,
    settings: &Settings,
    request: &DecideRequest,
    act: &Act,
    found: &Gathered,
    against: &mut Vec<Against>,
    not_before: &mut Option<Instant>,
) -> Result<bool, Fault> {
    let persons = act.subjects();
    let rows = tx.all::<Protections>((&persons,)).await?;
    let stoppable = stoppable(request);
    let mut stopped = false;
    for (party, stop, trusted, above, also, choice, wait) in rows {
        if stop && stoppable {
            stopped = true;
            against.push(fixed(RiskOutcome::Refuse, "OWN_STOP"));
        }
        let protected = [&act.party, &act.owner]
            .iter()
            .any(|p| p.as_deref() == Some(&*party));
        if !protected || !moves_money(request.kind) || !stoppable {
            continue;
        }
        let first = found.first_payment != Some(false) && act.payee.is_some();
        let kind = request.r#type.as_ref().map_or("", |c| c.as_str());
        let abroad = request
            .destination_country
            .as_ref()
            .is_some_and(|c| c.as_str() != settings.home_country);
        let has = |word: &str| also.iter().any(|a| a == word);
        let met = (above.is_none() && also.is_empty())
            || above
                .zip(request.amount)
                .is_some_and(|(a, m)| m.minor_units() > a)
            || (has("first_payment") && first)
            || (has("cash_out") && kind == "cash_out")
            || (has("abroad") && abroad);
        if met && trusted.is_some_and(|t| !act.approvers.contains(&t)) {
            against.push(fixed(RiskOutcome::Challenge, "SECOND_PERSON"));
        }
        if first && choice == "off" {
            against.push(fixed(RiskOutcome::Refuse, "NEW_PAYEES_OFF"));
        } else if first && choice == "wait" {
            let wait = core::time::Duration::from_secs(wait.unsigned_abs());
            let until = At(found.now).later(wait).0;
            *not_before = Some(not_before.map_or(until, |n| n.max(until)));
        }
    }
    Ok(stopped)
}

/// Steps 3 and 4: a prohibited rating or a confirmed match, an unclear screening, and the
/// way chosen for a suspicion (`RSK-062`, `RSK-066`, `RSK-086`).
async fn standing(
    tx: &mut Tx<'_>,
    settings: &Settings,
    request: &DecideRequest,
    act: &Act,
    found: &mut Gathered,
    against: &mut Vec<Against>,
) -> Result<(), Fault> {
    if !moves_money(request.kind) {
        return Ok(());
    }
    let own = act.owner.as_ref().or(act.party.as_ref());
    let sides = [own, act.party.as_ref(), act.payee.as_ref()];
    let parties: Vec<String> = sides.into_iter().flatten().cloned().collect();
    let kind = request.destination_kind.as_ref().map_or("", |c| c.as_str());
    let needed = kind == "external_account"
        || request
            .destination_country
            .as_ref()
            .is_some_and(|c| c.as_str() != settings.home_country);
    let payee = act.payee.as_deref().unwrap_or_default();
    let age = i32::try_from(settings.list_max_age_seconds).unwrap_or(0);
    let movement = request.subject_id.as_str();
    let rows = tx
        .all::<Standing>((&parties, movement, payee, needed, age))
        .await?;
    if needed && act.payee.is_none() {
        against.push(fixed(RiskOutcome::Hold, "SCREENING_UNCLEAR"));
    }
    for (subject, rating, unclear, hold_each) in rows {
        let incoming = Some(&subject) == act.payee.as_ref() && Some(&subject) != own;
        if rating.as_deref() == Some("prohibited") {
            let outcome = if incoming {
                RiskOutcome::Hold
            } else {
                RiskOutcome::Refuse
            };
            against.push(fixed(outcome, "RATING_PROHIBITED"));
        }
        if unclear {
            against.push(fixed(RiskOutcome::Hold, "SCREENING_UNCLEAR"));
        }
        // The neutral answer of every other hold (`RSK-085`).
        if hold_each && !incoming {
            against.push(fixed(RiskOutcome::Hold, "REVIEW"));
        }
        if let (Some(rating), true) = (&rating, Some(&subject) == own) {
            found.facts.text("party_rating", rating);
        }
    }
    Ok(())
}

/// An allow entry that may exempt the act: its ID and what it names.
struct Allow {
    id: String,
    exempts: Vec<String>,
}

/// Step 2: block entries refuse; watch entries set `watched`; allow entries are collected.
async fn lists(
    tx: &mut Tx<'_>,
    settings: &Settings,
    request: &DecideRequest,
    act: &Act,
    found: &mut Gathered,
    against: &mut Vec<Against>,
) -> Result<Vec<Allow>, Fault> {
    let mut asked: Vec<(&str, String)> = Vec::new();
    let parties = [&act.party, &act.owner, &act.payee].into_iter().flatten();
    asked.extend(parties.chain(&act.approvers).map(|p| ("party", p.clone())));
    asked.extend(act.device.iter().map(|d| ("device", d.clone())));
    asked.extend(act.outlet.iter().map(|o| ("outlet", o.clone())));
    asked.extend(act.account.iter().map(|a| ("account", a.clone())));
    let regions = [&request.region, &None];
    asked.extend(
        regions
            .into_iter()
            .flatten()
            .map(|r| ("region", r.as_str().to_owned())),
    );
    let countries = [&request.destination_country, &request.country];
    asked.extend(
        countries
            .into_iter()
            .flatten()
            .map(|c| ("region", c.as_str().to_owned())),
    );
    let (kinds, subjects): (Vec<String>, Vec<String>) =
        asked.into_iter().map(|(k, s)| (k.to_owned(), s)).unzip();
    let rows = tx.all::<EntriesInEffect>((&kinds, &subjects)).await?;
    let mut allows = Vec::new();
    let mut watched = false;
    for (id, list, _, exempts, most, currency) in rows {
        match list.as_str() {
            "block" => against.push(fixed(RiskOutcome::Refuse, "BLOCK_LIST")),
            "watch" => watched = true,
            _ => {
                let within = request.amount.is_none_or(|amount| {
                    currency.as_deref() == Some(&*settings.currency)
                        && most.is_some_and(|m| amount.minor_units() <= m)
                });
                if within {
                    allows.push(Allow {
                        id: uuid(id),
                        exempts,
                    });
                }
            }
        }
    }
    found.facts.flag("watched", watched);
    Ok(allows)
}

fn applies(rule: &Rule, request: &DecideRequest, now: Instant) -> bool {
    let kind = request.r#type.as_ref().map_or("", |c| c.as_str());
    let now = now.unix_millis();
    rule.alert.is_none()
        && rule.kinds.iter().any(|k| k == request.kind.code())
        && (rule.types.is_empty() || rule.types.iter().any(|t| t == kind))
        && rule.from <= now
        && rule.until.is_none_or(|until| now < until)
}

/// Step 5: every rule of the kind is evaluated, also after a match (`RSK-021`).
fn rules(
    set: &RuleSet,
    request: &DecideRequest,
    found: &Gathered,
    allows: &[Allow],
    against: &mut Vec<Against>,
) -> Result<Vec<RiskMatch>, Fault> {
    let mut matches = Vec::new();
    for rule in set.rules.iter().filter(|r| applies(r, request, found.now)) {
        if !rule.when.eval(&found.facts).unwrap_or(rule.unknown_matches) {
            continue;
        }
        let exempted = allows.iter().find(|a| {
            !rule.mandatory && a.exempts.iter().any(|e| *e == rule.id || *e == rule.pack)
        });
        matches.push(RiskMatch {
            rule_id: Code::parse(&rule.id).map_err(|_| Fault::Damaged)?,
            mode: rule.mode,
            outcome: rule.outcome.decision,
            priority: rule.priority,
            exempted_by: exempted
                .map(|a| UuidText::parse(&a.id))
                .transpose()
                .map_err(|_| Fault::Damaged)?,
        });
        // A silent rule is recorded and changes nothing (`RSK-024`).
        if rule.mode == RiskRuleMode::Active && exempted.is_none() {
            against.push(Against {
                outcome: rule.outcome.decision,
                priority: rule.priority,
                reason: rule.reason.clone(),
                approval: rule.outcome.approval.clone(),
                warning: rule.outcome.warning.clone(),
                second_person: false,
            });
        }
    }
    Ok(matches)
}

/// The changed rules of each silent run that would match this act (`RSK-024`, `RSK-031`).
fn silent(set: &InForce, request: &DecideRequest, found: &Gathered) -> Vec<String> {
    let mut hits = Vec::new();
    for (hash, run) in &set.silent {
        for rule in run.rules.iter().filter(|r| applies(r, request, found.now)) {
            let changed = !set.rules.rules.iter().any(|o| o.same(rule));
            if changed && rule.when.eval(&found.facts).unwrap_or(rule.unknown_matches) {
                hits.push(format!("{hash}:{}", rule.id));
            }
        }
    }
    hits
}

/// What a kind cannot offer is replaced by the next stricter answer (§4.1).
fn offered(request: &DecideRequest, outcome: RiskOutcome) -> RiskOutcome {
    let person = match request.started_by {
        Some(started) => started == RiskStartedBy::Person,
        None => !moves_money(request.kind),
    };
    let outcome = match outcome {
        RiskOutcome::Challenge if !person => RiskOutcome::Hold,
        other => other,
    };
    let no_hold = matches!(
        request.kind,
        RiskDecisionKind::SignIn | RiskDecisionKind::NewPayee | RiskDecisionKind::CardOnline
    );
    if no_hold && outcome == RiskOutcome::Hold {
        RiskOutcome::Refuse
    } else {
        outcome
    }
}

const fn level(approval: &str) -> u8 {
    match approval.as_bytes() {
        b"approve" => 1,
        b"approve_plus" => 2,
        _ => 0,
    }
}

/// What is still missing of the challenge; nothing if all of it was done (`RSK-007`).
async fn missing(
    tx: &mut Tx<'_>,
    request: &DecideRequest,
    act: &Act,
    against: &[Against],
) -> Result<Option<RiskChallenge>, Fault> {
    let challenges = || {
        against
            .iter()
            .filter(|a| a.outcome == RiskOutcome::Challenge)
    };
    let approval = challenges()
        .filter_map(|a| a.approval.as_deref())
        .max_by_key(|a| level(a));
    let strongest = challenges()
        .filter(|a| a.warning.is_some())
        .max_by_key(|a| a.priority);
    let warning = strongest.and_then(|a| a.warning.as_deref());
    let second_person = challenges().any(|a| a.second_person);
    let reached = request
        .approval_level
        .as_ref()
        .map_or(0, |c| level(c.as_str()));
    let approval = approval.filter(|a| level(a) > reached);
    let mut unanswered = warning;
    if let (Some(warning), Some(party), Some(quote)) = (warning, &act.party, request.quote_id) {
        let answers = tx
            .all::<WarningAnswers>((party, &quote.to_string()))
            .await?;
        if answers
            .iter()
            .any(|(w, answer)| w == warning && answer == "goes_on")
        {
            unanswered = None;
        }
    }
    // A challenge that asks for nothing that can be seen here is never met.
    let asked_something = challenges().all(|a| a.approval.is_some() || a.warning.is_some());
    if approval.is_none() && unanswered.is_none() && !second_person && asked_something {
        return Ok(None);
    }
    let code = |text: Option<&str>| {
        text.map(Code::parse)
            .transpose()
            .map_err(|_| Fault::Damaged)
    };
    Ok(Some(RiskChallenge {
        approval_level: code(approval)?,
        warning: code(unanswered)?,
        second_person,
    }))
}

/// The reasons that a release of this movement covers: those known when it was held, of the
/// same amount and payee. A screening is never covered; it is decided anew (`RSK-094`).
async fn released(
    tx: &mut Tx<'_>,
    settings: &Settings,
    request: &DecideRequest,
) -> Result<Vec<String>, Fault> {
    let amount = request
        .amount
        .filter(|m| m.currency().code() == settings.currency)
        .map(kit_money::Money::minor_units);
    let payee = request
        .payee_ref
        .as_ref()
        .map(kit_contract::EntityRef::as_str);
    let found = tx
        .optional::<Released>((request.subject_id.as_str(), amount, payee))
        .await?;
    let mut covered = found.map_or_else(Vec::new, |r| r.0);
    covered.retain(|reason| reason != "SCREENING_UNCLEAR");
    Ok(covered)
}

pub(crate) async fn judge(
    tx: &mut Tx<'_>,
    settings: &Settings,
    request: &DecideRequest,
    act: &Act,
    set: &InForce,
    found: &mut Gathered,
) -> Result<Verdict, Fault> {
    let mut against = Vec::new();
    let mut not_before = None;
    let stopped = protection(
        tx,
        settings,
        request,
        act,
        found,
        &mut against,
        &mut not_before,
    )
    .await?;
    let allows = lists(tx, settings, request, act, found, &mut against).await?;
    standing(tx, settings, request, act, found, &mut against).await?;
    let matches = rules(&set.rules, request, found, &allows, &mut against)?;
    let silent = silent(set, request, found);
    let mut held: Vec<String> = against
        .iter()
        .filter(|a| offered(request, a.outcome) == RiskOutcome::Hold)
        .map(|a| a.reason.clone())
        .collect();
    held.sort_unstable();
    held.dedup();
    let covered = released(tx, settings, request).await?;
    against.retain(|a| {
        offered(request, a.outcome) != RiskOutcome::Hold || !covered.contains(&a.reason)
    });
    // The strictest outcome wins, among equal ones the highest priority (`RSK-021`).
    let worst = against
        .iter()
        .max_by_key(|a| (offered(request, a.outcome), a.priority));
    let mut outcome = worst.map_or(RiskOutcome::Allow, |a| offered(request, a.outcome));
    let mut reason = worst.map_or_else(|| "NONE".to_owned(), |a| a.reason.clone());
    // A score alone never refuses an application: a person decides (`RSK-052`).
    let onboarding = request.kind == RiskDecisionKind::Onboarding;
    if onboarding && outcome == RiskOutcome::Refuse && found.facts.0.contains_key("score") {
        let mut without = Vec::new();
        let score = found.facts.0.remove("score");
        rules(&set.rules, request, found, &allows, &mut without)?;
        found.facts.0.extend(score.map(|s| ("score".to_owned(), s)));
        let fixed = against
            .iter()
            .any(|a| a.priority > 1_000 && a.outcome == outcome);
        if !fixed && !without.iter().any(|a| a.outcome == RiskOutcome::Refuse) {
            outcome = RiskOutcome::Hold;
            "SCORE_ONLY".clone_into(&mut reason);
        }
    }
    let mut challenge = None;
    if outcome == RiskOutcome::Challenge {
        challenge = missing(tx, request, act, &against).await?;
        if challenge.is_none() {
            outcome = RiskOutcome::Allow;
        }
    }
    let class = match outcome {
        RiskOutcome::Allow => RiskCustomerClass::None,
        RiskOutcome::Challenge => RiskCustomerClass::Confirm,
        RiskOutcome::Hold => RiskCustomerClass::Review,
        RiskOutcome::Refuse if stopped => RiskCustomerClass::OwnStop,
        RiskOutcome::Refuse => RiskCustomerClass::Stopped,
    };
    Ok(Verdict {
        outcome,
        reason,
        challenge,
        not_before,
        class,
        matches,
        silent,
        held,
    })
}
