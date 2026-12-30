// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Mini apps and their versions: draft, submission and reading (`MKT-010` to `MKT-014`).

use std::collections::BTreeSet;

use kit_contract::{Admitted, Wire};
use kit_db::{Cause, Context, Tx};
use kit_flow::{Boundary, Moment};
use kit_ids::{MiniAppId, PartyId};

use crate::address::is_origin;
use crate::module::{is_staff, one_row, read_answer};
use crate::once::Once;
use crate::ports::Submitted;
use crate::queries::{
    AppOwner, ArtifactTaken, DraftToSubmit, InsertApp, InsertVersion, LockApp, LockVersion, Newest,
    Submit, Testing, UpdateDraft, Version, Versions,
};
use crate::{
    Fault, GetVersionRequest, GetVersionResponse, ListVersionsRequest, ListVersionsResponse,
    MarketAutomaticCheck, MarketCheckResult, MarketError, MarketForm, MarketMiniAppKind,
    MarketModule, MarketOpeningHours, MarketVersionState, PutMiniAppRequest, PutMiniAppResponse,
    SubmitVersionRequest, SubmitVersionResponse, op,
};

/// The checks that every version passes before the review (`MKT-014`).
const CHECKS: [MarketAutomaticCheck; 6] = [
    MarketAutomaticCheck::Signature,
    MarketAutomaticCheck::AddressList,
    MarketAutomaticCheck::ForbiddenCalls,
    MarketAutomaticCheck::Size,
    MarketAutomaticCheck::Performance,
    MarketAutomaticCheck::Accessibility,
];

fn unique<T: Ord>(items: impl Iterator<Item = T>) -> bool {
    let mut seen = BTreeSet::new();
    let mut items = items;
    items.all(|item| seen.insert(item))
}

/// The opening hours as they are stored.
pub(crate) fn hours(hours: &[MarketOpeningHours]) -> Result<String, Fault> {
    let fits = |h: &MarketOpeningHours| {
        (1..=7).contains(&h.day) && h.opens_minute < h.closes_minute && h.closes_minute <= 1440
    };
    if !hours.iter().all(fits) {
        return Err(Fault::invalid("opening_hours"));
    }
    let all: Vec<serde_json::Value> = hours.iter().map(Wire::write).collect();
    Ok(serde_json::Value::Array(all).to_string())
}

/// A form whose every part has been checked, as the database stores it.
struct Draft {
    artifact: String,
    scopes: Vec<String>,
    capabilities: Vec<String>,
    addresses: Vec<String>,
    age_limit: i32,
    categories: Vec<String>,
    hours: String,
    link: Option<String>,
}

impl MarketModule {
    fn draft(&self, kind: MarketMiniAppKind, form: &MarketForm) -> Result<Draft, Fault> {
        let addresses: Vec<String> = form
            .addresses
            .iter()
            .map(|a| a.as_str().to_owned())
            .collect();
        let web = kind == MarketMiniAppKind::Web;
        let listed = addresses.iter().all(|a| is_origin(a)) && unique(addresses.iter());
        if !listed || web == addresses.is_empty() {
            return Err(Fault::invalid("addresses"));
        }
        let approved = |c: &str| self.settings.capabilities.iter().any(|a| a == c);
        let capabilities: Vec<String> = form
            .capabilities
            .iter()
            .map(|c| c.as_str().to_owned())
            .collect();
        // A web mini app has no device function at all (`MKT-012`).
        let allowed = capabilities.iter().all(|c| !web && approved(c));
        if !allowed || !unique(capabilities.iter()) {
            return Err(Fault::invalid("capabilities"));
        }
        if !unique(form.scopes.iter().map(|s| s.code())) {
            return Err(Fault::invalid("scopes"));
        }
        let age = i32::try_from(form.age_limit).ok().filter(|a| *a <= 120);
        Ok(Draft {
            artifact: form.artifact.to_string(),
            scopes: form.scopes.iter().map(|s| s.code().to_owned()).collect(),
            capabilities,
            addresses,
            age_limit: age.ok_or(Fault::invalid("age_limit"))?,
            categories: form
                .categories
                .iter()
                .map(|c| c.as_str().to_owned())
                .collect(),
            hours: hours(&form.opening_hours)?,
            link: form.link.as_ref().map(|l| l.as_str().to_owned()),
        })
    }

    pub(crate) async fn put_app(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::PutMiniApp>,
        request: &PutMiniAppRequest,
    ) -> Result<PutMiniAppResponse, Fault> {
        let (organisation, _) = self.acting(admitted, "company.partner.create").await?;
        let once = Once::of(admitted, request)?;
        if let Some(first) = once.first(tx).await? {
            return Ok(first);
        }
        let partner = request.partner_id.to_string();
        self.serving_partner(tx, &partner, organisation).await?;
        let draft = self.draft(request.kind, &request.form)?;
        let id = if let Some(id) = request.mini_app_id {
            let row = tx.optional::<LockApp>((&id.to_string(),)).await?;
            let (owner, kind, _) = row.ok_or(Fault::not_found())?;
            if owner != partner {
                return Err(Fault::not_found());
            }
            if kind != request.kind.code() {
                return Err(Fault::invalid("kind"));
            }
            id
        } else {
            let id = MiniAppId::new(&*self.clock, &*self.random);
            let values = (&*id.to_string(), &*partner, request.kind.code());
            tx.run::<InsertApp>(values).await?;
            id
        };
        let answer = self.store_draft(tx, id, &draft).await?;
        once.keep(tx, &answer).await?;
        Ok(answer)
    }

    /// Writes the one draft of a mini app: a new version, or the next revision of it.
    async fn store_draft(
        &self,
        tx: &mut Tx<'_>,
        id: MiniAppId,
        draft: &Draft,
    ) -> Result<PutMiniAppResponse, Fault> {
        let app = id.to_string();
        let newest = tx.optional::<Newest>((&app,)).await?;
        let (number, revision, new) = match newest {
            Some((number, revision, state)) if state == "draft" => {
                (number, revision.checked_add(1), false)
            }
            Some((_, _, state)) if matches!(state.as_str(), "submitted" | "testing") => {
                return Err(Fault::changed());
            }
            Some((number, ..)) => (number.saturating_add(1), Some(1), true),
            None => (1, Some(1), true),
        };
        let revision = revision.ok_or(Fault::Damaged("revision"))?;
        let (scopes, capabilities) = (list(&draft.scopes), list(&draft.capabilities));
        let (addresses, categories) = (list(&draft.addresses), list(&draft.categories));
        let values = (
            &*app,
            number,
            revision,
            &*draft.artifact,
            &scopes[..],
            &capabilities[..],
            &addresses[..],
            draft.age_limit,
            &categories[..],
            &*draft.hours,
            draft.link.as_deref(),
        );
        if new {
            tx.run::<InsertVersion>(values).await?;
        } else {
            tx.run::<UpdateDraft>(values).await?;
        }
        Ok(PutMiniAppResponse {
            mini_app_id: id,
            version_number: u32::try_from(number).map_err(|_| Fault::Damaged("number"))?,
            revision: u32::try_from(revision).map_err(|_| Fault::Damaged("revision"))?,
        })
    }

    /// The partner of this organisation, locked; only an active one makes and ships versions.
    pub(crate) async fn serving_partner(
        &self,
        tx: &mut Tx<'_>,
        partner: &str,
        organisation: PartyId,
    ) -> Result<(), Fault> {
        match self.own_partner(tx, partner, organisation).await?.as_str() {
            "active" => Ok(()),
            "suspended" => Err(MarketError::ServiceStopped.into()),
            _ => Err(Fault::changed()),
        }
    }

    /// The partner of a mini app of this organisation; of anything else nothing is said.
    pub(crate) async fn own_app(
        &self,
        ctx: &mut Context,
        mini_app: &str,
        organisation: PartyId,
    ) -> Result<String, Fault> {
        let row = ctx
            .read_boxed(|rx| Box::pin(async move { rx.optional::<AppOwner>((mini_app,)).await }))
            .await?;
        match row {
            Some((partner, party, _)) if party == organisation.to_string() => Ok(partner),
            _ => Err(Fault::not_found()),
        }
    }

    pub(crate) async fn submit(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::SubmitVersion>,
        request: &SubmitVersionRequest,
    ) -> Result<SubmitVersionResponse, Fault> {
        let (organisation, person) = self.acting(admitted, "company.partner.create").await?;
        let app = request.mini_app_id.to_string();
        // Judged after the key: a repeat with other content must be told so.
        let owner = self.own_app(ctx, &app, organisation).await.ok();
        let number = i32::try_from(request.version_number).map_err(|_| Fault::changed())?;
        let submitted = match &owner {
            Some(_) => self.submitted(ctx, request, number).await?,
            None => None,
        };
        self.boundaries.step_boundary(Boundary::new(
            "market.SubmitVersion",
            "check",
            Moment::BeforeSending,
        ));
        let checks = match &submitted {
            Some(version) => self.outside.check(version).await?,
            None => Vec::new(),
        };
        let once = Once::of(admitted, request)?;
        self.boundaries.step_boundary(Boundary::new(
            "market.SubmitVersion",
            "submit",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation("market.SubmitVersion"), |tx| {
            let (once, checks, app, owner) = (&once, &checks, &app, &owner);
            Box::pin(async move {
                if let Some(first) = once.first(tx).await? {
                    return Ok(first);
                }
                let partner = owner.as_deref().ok_or(Fault::not_found())?;
                self.serving_partner(tx, partner, organisation).await?;
                let row = tx.optional::<LockVersion>((app, number)).await?;
                let (state, revision, artifact, _) = row.ok_or(Fault::changed())?;
                if state != "draft" || u32::try_from(revision).ok() != Some(request.revision) {
                    return Err(Fault::changed());
                }
                let answer = send_in(tx, app, number, &artifact, person, checks).await?;
                once.keep(tx, &answer).await?;
                Ok::<_, Fault>(answer)
            })
        })
        .await
    }

    /// What the checks of the platform are given; nothing where the draft has changed.
    async fn submitted(
        &self,
        ctx: &mut Context,
        request: &SubmitVersionRequest,
        number: i32,
    ) -> Result<Option<Submitted>, Fault> {
        let app = &request.mini_app_id.to_string();
        let row = ctx
            .read_boxed(|rx| {
                Box::pin(async move { rx.optional::<DraftToSubmit>((app, number)).await })
            })
            .await?;
        Ok(row.and_then(|row| {
            let (revision, state, artifact, _, capabilities, addresses, _) = row;
            let current = u32::try_from(revision).ok() == Some(request.revision);
            (current && state == "draft").then_some(Submitted {
                mini_app: request.mini_app_id,
                version: request.version_number,
                artifact,
                addresses,
                capabilities,
            })
        }))
    }

    pub(crate) async fn versions(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::ListVersions>,
        request: &ListVersionsRequest,
    ) -> Result<ListVersionsResponse, Fault> {
        let app = request.mini_app_id.to_string();
        if !is_staff(admitted) {
            let (organisation, _) = self.acting(admitted, "company.partner.view").await?;
            self.own_app(ctx, &app, organisation).await?;
        }
        let app = &app;
        let rows = ctx
            .read_boxed(|rx| Box::pin(async move { rx.all::<Versions>((app,)).await }))
            .await?;
        if rows.is_empty() {
            return Err(MarketError::PartnerNotFound.into());
        }
        let versions: Vec<String> = rows.into_iter().map(|row| row.0).collect();
        read_answer(&format!("{{\"versions\":[{}]}}", versions.join(",")))
    }

    pub(crate) async fn version(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::GetVersion>,
        request: &GetVersionRequest,
    ) -> Result<GetVersionResponse, Fault> {
        let app = request.mini_app_id.to_string();
        if !is_staff(admitted) {
            let (organisation, _) = self.acting(admitted, "company.partner.view").await?;
            self.own_app(ctx, &app, organisation).await?;
        }
        let number = i32::try_from(request.version_number).map_err(|_| Fault::changed())?;
        let app = &app;
        let rows = ctx
            .read_boxed(|rx| Box::pin(async move { rx.all::<Version>((app, number)).await }))
            .await?;
        let json = one_row(rows).ok_or(MarketError::PartnerNotFound)?;
        read_answer(&format!("{{\"version\":{json}}}"))
    }
}

fn list(items: &[String]) -> Vec<&str> {
    items.iter().map(String::as_str).collect()
}

/// Sends a locked draft into the test area if every check has passed; otherwise it stays a
/// draft and the answer says what failed.
async fn send_in(
    tx: &mut Tx<'_>,
    app: &str,
    number: i32,
    artifact: &str,
    person: PartyId,
    checks: &[(MarketAutomaticCheck, bool)],
) -> Result<SubmitVersionResponse, Fault> {
    let taken = tx
        .optional::<ArtifactTaken>((artifact, app, number))
        .await?;
    if taken.is_none_or(|row| row.0) {
        return Err(Fault::invalid("artifact"));
    }
    // A check that was not run, or that failed once, has not passed.
    let passed = |check: &MarketAutomaticCheck| {
        let mut own = checks.iter().filter(|(c, _)| c == check).peekable();
        own.peek().is_some() && own.all(|(_, passed)| *passed)
    };
    let results: Vec<MarketCheckResult> = CHECKS
        .iter()
        .map(|check| MarketCheckResult {
            check: *check,
            passed: passed(check),
        })
        .collect();
    let mut state = MarketVersionState::Draft;
    if results.iter().all(|result| result.passed) {
        let names: Vec<&str> = CHECKS.iter().map(|check| check.code()).collect();
        let values = (app, number, &*person.to_string(), &names[..]);
        tx.run::<Submit>(values).await?;
        tx.run::<Testing>((app, number)).await?;
        state = MarketVersionState::Testing;
    }
    Ok(SubmitVersionResponse {
        state,
        checks: results,
    })
}
