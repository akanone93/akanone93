// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Screening against sanctions lists (`RSK-060` to `RSK-066`). The provider is hostile and
//! may be silent: what is not clearly clear is `unclear`, and the payment waits.

use core::time::Duration;

use aws_lc_rs::hmac;
use kit_contract::Admitted;
use kit_db::{Cause, Context, RowId, Tx};
use kit_ids::CaseId;

use crate::fault::Fault;
use crate::name::{Normal, normal, similarity};
use crate::once::{Once, uuid};
use crate::queries::{AddRescreen, AddScreening, Cleared, ListOf, Lists, SetList};
use crate::{
    ReceiveListUpdateRequest, ReceiveListUpdateResponse, RiskHit, RiskMatchAttribute, RiskModule,
    RiskScreeningCause, RiskScreeningResult, ScreenRequest, ScreenResponse, op,
};

/// What is read of a person to compare names. It is never stored.
#[derive(Clone)]
pub struct Person {
    /// Every name, in any script.
    pub names: Vec<String>,
    /// The year of birth.
    pub birth_year: Option<i32>,
}

/// The answer of the provider for one subject.
#[derive(Clone)]
pub struct ScreenAnswer {
    /// The versions of the lists that were searched.
    pub list_versions: Vec<String>,
    /// What it found.
    pub hits: Vec<RiskHit>,
}

/// The classes of §4.7, from the mildest.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Class {
    Weak,
    Close,
    Exact,
}

/// An answer with what was read to class it.
#[derive(Default)]
pub(crate) struct Material {
    pub(crate) person: Option<Person>,
    pub(crate) list_versions: Vec<String>,
    pub(crate) hits: Vec<(RiskHit, Vec<Normal>)>,
}

/// The result of one subject, ready to be stored.
#[derive(Default)]
pub(crate) struct Judged {
    pub(crate) clear: bool,
    pub(crate) versions: Vec<String>,
    pub(crate) hits: String,
}

fn attribute(hit: &RiskHit, outcome: RiskMatchAttribute, names: &[&str]) -> bool {
    hit.attributes
        .iter()
        .any(|a| a.outcome == outcome && names.contains(&a.attribute.as_str()))
}

fn class(hit: &RiskHit, subject: &[Normal], entry: &[Normal], threshold: i32) -> Class {
    let pairs = || {
        subject
            .iter()
            .flat_map(|a| entry.iter().map(move |b| (a, b)))
    };
    let own = pairs().map(|(a, b)| similarity(a, b)).max().unwrap_or(0);
    let equal = pairs().any(|(a, b)| a == b);
    // A script that cannot be compared here is never taken as different.
    let unreadable = subject.iter().chain(entry).any(|n| n.foreign);
    let proof = ["date_of_birth", "identity_number", "registration_number"];
    if equal && attribute(hit, RiskMatchAttribute::Agrees, &proof) {
        return Class::Exact;
    }
    let contradicts = attribute(
        hit,
        RiskMatchAttribute::Contradicts,
        &["date_of_birth", "country"],
    );
    let alike = own.max(hit.similarity.parts()) >= threshold || unreadable || entry.is_empty();
    if alike && !contradicts {
        Class::Close
    } else {
        Class::Weak
    }
}

fn written(hits: &[(RiskHit, Class)]) -> String {
    let list = hits.iter().map(|(hit, class)| {
        serde_json::json!({
            "list": hit.list.as_str(),
            "entry": hit.entry.as_str(),
            "fingerprint": hit.entry_fingerprint.to_string(),
            "class": format!("{class:?}").to_lowercase(),
            "similarity": hit.similarity.parts(),
        })
    });
    serde_json::Value::from(list.collect::<Vec<_>>()).to_string()
}

impl RiskModule {
    /// The keyed hash of name and date of birth, by which a false match is remembered.
    pub(crate) fn person_fingerprint(&self, person: &Person) -> String {
        let mut names: Vec<String> = person
            .names
            .iter()
            .map(|n| normal(n).parts.join(" "))
            .collect();
        names.sort_unstable();
        let text = format!("{}|{:?}", names.join("|"), person.birth_year);
        let tag = hmac::sign(&self.hash, text.as_bytes());
        tag.as_ref()
            .iter()
            .map(|b| {
                char::from(b'a'.saturating_add(b >> 4)).to_string()
                    + &char::from(b'a'.saturating_add(b & 15)).to_string()
            })
            .collect()
    }

    /// What is needed to class an answer: the person and the names of each entry.
    pub(crate) async fn material(&self, subject: &str, answer: Option<ScreenAnswer>) -> Material {
        let Some(answer) = answer else {
            return Material::default();
        };
        let mut hits = Vec::new();
        for hit in answer.hits {
            let names = self
                .ports
                .entry_names(hit.list.as_str(), hit.entry.as_str())
                .await;
            hits.push((hit, names.iter().map(|n| normal(n)).collect()));
        }
        Material {
            person: self.ports.person(subject).await,
            list_versions: answer.list_versions,
            hits,
        }
    }

    /// Classes every hit and leaves out what two persons have called false (`RSK-061`).
    pub(crate) async fn judged(
        &self,
        tx: &mut Tx<'_>,
        subject: &str,
        material: &Material,
    ) -> Result<Judged, Fault> {
        let settings = self.ports.settings();
        let age = i32::try_from(settings.list_max_age_seconds).unwrap_or(0);
        let lists = tx.all::<Lists>((age,)).await?;
        let Some(person) = &material.person else {
            return Ok(Judged::default());
        };
        // Every list that is known must be fresh and must have been searched as it is now.
        let usable = !lists.is_empty()
            && lists.iter().all(|(list, version, fresh)| {
                *fresh
                    && material
                        .list_versions
                        .contains(&format!("{list}.{version}"))
            });
        let names: Vec<Normal> = person.names.iter().map(|n| normal(n)).collect();
        let fingerprint = self.person_fingerprint(person);
        let lowest = if settings.hold_weak {
            Class::Weak
        } else {
            Class::Close
        };
        let threshold = i32::from(settings.name_similarity_percent).saturating_mul(10_000);
        let hits = || material.hits.iter().map(|(hit, _)| hit);
        let listed: Vec<String> = hits().map(|h| h.list.as_str().to_owned()).collect();
        let entries: Vec<String> = hits().map(|h| h.entry.as_str().to_owned()).collect();
        let prints: Vec<String> = hits().map(|h| h.entry_fingerprint.to_string()).collect();
        // All remembered false matches of the hits, in one statement.
        let params = (subject, &*listed, &*entries, &*prints, &*fingerprint);
        let cleared = tx.all::<Cleared>(params).await?;
        let (mut all, mut holding) = (Vec::new(), false);
        for (place, (hit, entry)) in (1_i64..).zip(&material.hits) {
            let class = class(hit, &names, entry, threshold);
            holding |= class >= lowest && !cleared.iter().any(|c| c.0 == place);
            all.push((hit.clone(), class));
        }
        Ok(Judged {
            clear: usable && !names.is_empty() && !holding,
            versions: material.list_versions.clone(),
            hits: written(&all),
        })
    }

    /// One screening of one subject: asked within `risk.screeningDeadline`, classed and stored.
    pub(crate) async fn one(
        &self,
        ctx: &mut Context,
        subject: &str,
        cause: &str,
        movement: Option<&str>,
    ) -> Result<(String, bool), Fault> {
        let id = RowId::new(CaseId::new(&*self.clock, &*self.random).to_bytes());
        let review = RowId::new(CaseId::new(&*self.clock, &*self.random).to_bytes());
        let name = uuid(id);
        let limit = Duration::from_millis(self.ports.settings().screening_deadline_ms);
        let answer = tokio::time::timeout(limit, self.ports.screen(subject, &name)).await;
        let material = self.material(subject, answer.ok().flatten()).await;
        let (material, kept) = (&material, &*name);
        let settings = self.ports.settings();
        let settings = &*settings;
        let clear = ctx
            .transaction_boxed(Cause::operation("risk.Screen"), |tx| {
                Box::pin(async move {
                    let judged = self.judged(tx, subject, material).await?;
                    let state = if judged.clear { "clear" } else { "unclear" };
                    let params = (
                        id,
                        subject,
                        cause,
                        movement,
                        state,
                        &*judged.versions,
                        &*judged.hits,
                    );
                    tx.run::<AddScreening>(params).await?;
                    if !judged.clear {
                        let party = subject.starts_with("pty_").then_some(subject);
                        let new = crate::cases::New {
                            id: review,
                            kind: "screening",
                            subject: kept,
                            party,
                            parties: &[],
                            seconds: settings.cases.deadline("screening"),
                        };
                        crate::cases::open(tx, settings, new).await?;
                    }
                    Ok::<_, Fault>(judged.clear)
                })
            })
            .await?;
        Ok((name, clear))
    }

    /// `risk.Screen`: a party, or both sides of a payment.
    pub(crate) async fn screen_now(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::Screen>,
        request: ScreenRequest,
    ) -> Result<ScreenResponse, Fault> {
        let once = Once::of(admitted, &request)?;
        let once = &once;
        let first: Option<ScreenResponse> = ctx
            .transaction_boxed(Cause::operation("risk.Screen"), |tx| {
                Box::pin(async move { once.first(tx).await })
            })
            .await?;
        if let Some(first) = first {
            return Ok(first);
        }
        let movement = request.movement_id.map(|m| m.to_string());
        let mut subjects: Vec<String> = request.party_id.iter().map(ToString::to_string).collect();
        let sides = [&request.payer_ref, &request.payee_ref];
        subjects.extend(sides.into_iter().flatten().map(|r| r.as_str().to_owned()));
        let payment = request.cause == RiskScreeningCause::Payment;
        if subjects.is_empty() || (payment && (movement.is_none() || request.payee_ref.is_none())) {
            return Err(Fault::invalid("party_id"));
        }
        let (mut last, mut clear) = (String::new(), true);
        for subject in &subjects {
            let cause = request.cause.code();
            let found = self.one(ctx, subject, cause, movement.as_deref()).await?;
            if !found.1 || clear {
                last = found.0;
            }
            clear &= found.1;
        }
        let response = ScreenResponse {
            screening_id: kit_contract::UuidText::parse(&last).map_err(|_| Fault::Damaged)?,
            result: if clear {
                RiskScreeningResult::Clear
            } else {
                RiskScreeningResult::Unclear
            },
        };
        let kept = &response;
        ctx.transaction_boxed(Cause::operation("risk.Screen"), |tx| {
            Box::pin(async move {
                if once.first::<ScreenResponse>(tx).await?.is_none() {
                    once.keep(tx, kept).await?;
                }
                Ok::<_, Fault>(())
            })
        })
        .await?;
        Ok(response)
    }

    /// `risk.ReceiveListUpdate`: only a newer version that is not too old is taken, and all
    /// parties are screened against it (`RSK-064`).
    pub(crate) async fn list_update(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::ReceiveListUpdate>,
        request: ReceiveListUpdateRequest,
    ) -> Result<ReceiveListUpdateResponse, Fault> {
        let once = Once::of(admitted, &request)?;
        if let Some(first) = once.first(tx).await? {
            return Ok(first);
        }
        let (list, version) = (request.list.as_str(), request.list_version.as_str());
        let published = request.published_at;
        let age = i64::from(self.ports.settings().list_max_age_seconds).saturating_mul(1_000);
        let now = self.clock.now().unix_millis();
        let skew = i64::from(self.ports.settings().clock_skew_seconds).saturating_mul(1_000);
        let stored = tx.optional::<ListOf>((list,)).await?;
        let same = stored
            .as_ref()
            .is_some_and(|(v, at)| v == version && at.0 == published);
        if !same {
            let old = stored.is_some_and(|(_, at)| at.0 >= published);
            let outside = published.unix_millis() < now.saturating_sub(age)
                || published.unix_millis() > now.saturating_add(skew);
            if old || outside {
                return Err(Fault::invalid("published_at"));
            }
            tx.run::<SetList>((list, version, kit_db::At(published)))
                .await?;
            tx.run::<AddRescreen>((list, version)).await?;
        }
        let response = ReceiveListUpdateResponse {};
        once.keep(tx, &response).await?;
        Ok(response)
    }
}
