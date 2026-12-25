// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Access to data (`MKT-030` to `MKT-038`). A partner gets only the partner customer number and
//! what the customer granted to a mini app, and only while access, version, partner, customer
//! and consent are in order when the answer is given.

use std::collections::BTreeMap;

use kit_contract::{Admitted, Declared, Wire};
use kit_db::{Cause, Context, Tx};
use kit_errors::GeneralError;
use kit_flow::{Boundary, Moment};
use kit_ids::{PartnerId, PartyId};

use crate::module::{is_staff, read_answer, session_party};
use crate::once::Once;
use crate::queries::{
    AccessOfNumber, AddNotice, CodeContent, ConfirmDeletionOf, DataRequests, EndAccess,
    ListAccessOf, LockShared, MakeCode, OverdueDeletions, PeekCode, SharedScopes, UseCode,
};
use crate::server::letters;
use crate::{
    Alert, ConfirmDeletionRequest, ConfirmDeletionResponse, ExchangeCodeRequest,
    ExchangeCodeResponse, Fault, GetProfileRequest, GetProfileResponse, ListAccessRequest,
    ListAccessResponse, ListDataRequestsRequest, ListDataRequestsResponse, MarketAccessRemoved,
    MarketDeletionOverdue, MarketError, MarketEvent, MarketModule, MarketProfile, MarketScope,
    RequestScopesRequest, RequestScopesResponse, op,
};

/// Entries of one page.
const PAGE: usize = 100;

fn words(scopes: &[MarketScope]) -> Vec<&'static str> {
    scopes.iter().map(|s| s.code()).collect()
}

fn scopes_of(words: &[String]) -> Result<Vec<MarketScope>, Fault> {
    let of = |word: &String| MarketScope::of(word).ok_or(Fault::Damaged("scope"));
    words.iter().map(of).collect()
}

/// Only the fields of these scopes, whatever `parties` sent.
fn only(profile: MarketProfile, scopes: &[MarketScope]) -> MarketProfile {
    let has = |scope| scopes.contains(&scope);
    MarketProfile {
        name: profile.name.filter(|_| has(MarketScope::Name)),
        phone: profile.phone.filter(|_| has(MarketScope::Phone)),
        email: profile.email.filter(|_| has(MarketScope::Email)),
        age_over_18: profile.age_over_18.filter(|_| has(MarketScope::AgeOver18)),
        address: profile.address.filter(|_| has(MarketScope::Address)),
        level: profile.level.filter(|_| has(MarketScope::Level)),
    }
}

fn nothing() -> MarketProfile {
    only(
        MarketProfile {
            name: None,
            phone: None,
            email: None,
            age_over_18: None,
            address: None,
            level: None,
        },
        &[],
    )
}

/// What may be given of a person, read and asked outside before the last check in the database.
struct Candidate {
    party: PartyId,
    scopes: Vec<MarketScope>,
    profile: MarketProfile,
}

/// What the last transaction of an exchange found.
enum Taken {
    Given(Box<ExchangeCodeResponse>),
    /// The key has been answered before.
    Repeat(Box<ExchangeCodeResponse>),
    Reused {
        ended: bool,
    },
}

/// The last check: what is still granted while this transaction holds it.
async fn still(
    tx: &mut Tx<'_>,
    partner: &str,
    found: &Candidate,
) -> Result<Vec<MarketScope>, Fault> {
    let party = found.party.to_string();
    let rows = tx.all::<LockShared>((&party, partner)).await?;
    let held = |scope: &&MarketScope| rows.iter().any(|row| row.0 == scope.code());
    let scopes: Vec<_> = found.scopes.iter().filter(held).copied().collect();
    if scopes.is_empty() {
        return Err(Fault::not_found());
    }
    Ok(scopes)
}

/// Publishes that access ended and leaves the notice for the partner.
async fn removed(
    tx: &mut Tx<'_>,
    party: PartyId,
    partner: &str,
    ended: &[(String, String)],
) -> Result<(), Fault> {
    let Some((_, number)) = ended.first() else {
        return Ok(());
    };
    let words: Vec<String> = ended.iter().map(|row| row.0.clone()).collect();
    let event = MarketEvent::AccessRemoved(MarketAccessRemoved {
        party_id: party,
        partner_id: PartnerId::parse(partner).map_err(|_| Fault::Damaged("partner"))?,
        scopes: scopes_of(&words)?,
    });
    kit_events::write(tx, &party.to_string(), &event).await?;
    tx.run::<AddNotice>((partner, "deletion", number, "access_removed"))
        .await?;
    Ok(())
}

impl MarketModule {
    pub(crate) async fn scopes(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::RequestScopes>,
        request: &RequestScopesRequest,
    ) -> Result<RequestScopesResponse, Fault> {
        let person = session_party(admitted)?;
        let scope = admitted.scope().ok_or(Fault::invalid("idempotency_key"))?;
        let content = request.write().to_string();
        let party = person.to_string();
        let earlier = ctx
            .read_boxed(|rx| {
                let (party, key, content) = (&party, &scope.key, &content);
                Box::pin(async move { rx.optional::<CodeContent>((party, key, content)).await })
            })
            .await?;
        if earlier.is_some_and(|row| !row.0) {
            return Err(Fault::General(GeneralError::KeyReused));
        }
        let mut wanted = request.scopes.clone();
        wanted.sort_unstable();
        wanted.dedup();
        if wanted.is_empty() {
            return Err(Fault::invalid("scopes"));
        }
        let partner = self.may_grant(ctx, person, request, &wanted).await?;
        let mut consents = Vec::new();
        for one in &wanted {
            self.boundaries.step_boundary(Boundary::new(
                "market.RequestScopes",
                "record_consent",
                Moment::BeforeSending,
            ));
            let given = self.outside.give(person, partner, *one, &scope.key).await?;
            consents.push(given);
        }
        let number = letters(&*self.random, 26);
        self.boundaries.step_boundary(Boundary::new(
            "market.RequestScopes",
            "make_code",
            Moment::BeforeChange,
        ));
        let app = request.mini_app_id.to_string();
        let version = i64::from(request.version_number);
        let life = i64::from(self.settings.code_seconds);
        ctx.transaction_boxed(Cause::operation("market.RequestScopes"), |tx| {
            let (party, app, key, content) = (&party, &app, &scope.key, &content);
            let (wanted, consents, number) = (words(&wanted), &consents, &number);
            Box::pin(async move {
                let consents: Vec<&str> = consents.iter().map(String::as_str).collect();
                let values = (
                    &**party,
                    &**app,
                    version,
                    &*wanted,
                    &*consents,
                    &*self.secret,
                    &**key,
                    &**content,
                    life,
                    &**number,
                );
                let row = tx.optional::<MakeCode>(values).await?;
                match row.ok_or(Fault::Damaged("code"))? {
                    (outcome, Some(code), Some(expires)) if outcome == "OK" => read_answer(
                        &serde_json::json!({ "code": code, "expiresAt": expires }).to_string(),
                    ),
                    (outcome, ..) if outcome == "KEY_REUSED" => {
                        Err(Fault::General(GeneralError::KeyReused))
                    }
                    (outcome, ..) if outcome == "USED" => Err(MarketError::CodeInvalid.into()),
                    _ => Err(Fault::changed()),
                }
            })
        })
        .await
    }

    /// The partner of the mini app, if this customer may grant these scopes to it now.
    async fn may_grant(
        &self,
        ctx: &mut Context,
        person: PartyId,
        request: &RequestScopesRequest,
        wanted: &[MarketScope],
    ) -> Result<PartnerId, Fault> {
        let app = request.mini_app_id.to_string();
        self.boundaries.step_boundary(Boundary::new(
            "market.RequestScopes",
            "gate",
            Moment::BeforeChange,
        ));
        let offer = ctx
            .transaction_boxed(Cause::operation("market.RequestScopes"), |tx| {
                let app = &app;
                Box::pin(async move { self.offered(tx, app, person).await })
            })
            .await?;
        if u32::try_from(offer.number).ok() != Some(request.version_number) {
            return Err(MarketError::VersionNotApproved.into());
        }
        let approved = |one: &MarketScope| offer.scopes.iter().any(|s| s == one.code());
        if !wanted.iter().all(approved) {
            return Err(MarketError::ScopeNotAllowed.into());
        }
        let limit = u32::try_from(offer.age_limit).map_err(|_| Fault::Damaged("age limit"))?;
        self.boundaries.step_boundary(Boundary::new(
            "market.RequestScopes",
            "customer",
            Moment::BeforeSending,
        ));
        if limit > 0
            && self
                .outside
                .age(person)
                .await?
                .is_none_or(|age| age < limit)
        {
            return Err(MarketError::AgeLimit.into());
        }
        if !self.outside.in_order(person).await? {
            return Err(Fault::not_allowed());
        }
        PartnerId::parse(&offer.partner).map_err(|_| Fault::Damaged("partner"))
    }

    /// The data of these scopes and the consent to each, asked after the data was read: what was
    /// taken back meanwhile is left out.
    async fn candidate(
        &self,
        person: PartyId,
        partner: PartnerId,
        scopes: Vec<MarketScope>,
    ) -> Result<Candidate, Fault> {
        self.boundaries.step_boundary(Boundary::new(
            "market.GetProfile",
            "check_consent",
            Moment::BeforeSending,
        ));
        if !self.outside.in_order(person).await? {
            return Err(Fault::not_found());
        }
        let profile = self.outside.profile(person, &scopes).await?;
        let mut consented = Vec::new();
        for one in scopes {
            if self.outside.consented(person, partner, one).await? {
                consented.push(one);
            }
        }
        if consented.is_empty() {
            return Err(Fault::not_found());
        }
        Ok(Candidate {
            party: person,
            scopes: consented,
            profile,
        })
    }

    /// What the partner has of the person with this number.
    async fn shared(
        &self,
        ctx: &mut Context,
        partner: PartnerId,
        number: &str,
    ) -> Result<Candidate, Fault> {
        let partner_text = partner.to_string();
        let (party, rows) = ctx
            .read_boxed(|rx| {
                let partner = &partner_text;
                Box::pin(async move {
                    let row = rx.optional::<AccessOfNumber>((partner, number)).await?;
                    let (party,) = row.ok_or(Fault::not_found())?;
                    let rows = rx.all::<SharedScopes>((&party, partner)).await?;
                    Ok::<_, Fault>((party, rows))
                })
            })
            .await?;
        let words: Vec<String> = rows.into_iter().map(|row| row.0).collect();
        let party = PartyId::parse(&party).map_err(|_| Fault::Damaged("party"))?;
        self.candidate(party, partner, scopes_of(&words)?).await
    }

    pub(crate) async fn profile(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::GetProfile>,
        request: &GetProfileRequest,
    ) -> Result<GetProfileResponse, Fault> {
        let calling = self.calling(ctx, admitted).await?;
        let partner = calling.id()?;
        let partner_text = calling.serving()?;
        let once = Once::of(admitted, request)?;
        let found = self
            .shared(ctx, partner, request.customer_no.as_str())
            .await;
        self.boundaries.step_boundary(Boundary::new(
            "market.GetProfile",
            "read",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation("market.GetProfile"), |tx| {
            let (once, partner, found) = (&once, &partner_text, &found);
            Box::pin(async move {
                let repeated = once.first::<GetProfileResponse>(tx).await?.is_some();
                let found = found.as_ref().map_err(|_| Fault::not_found())?;
                let scopes = still(tx, partner, found).await?;
                if !repeated {
                    // Only that the call was made is kept, never what it answered.
                    let kept = GetProfileResponse { profile: nothing() };
                    once.keep(tx, &kept).await?;
                }
                let profile = only(found.profile.clone(), &scopes);
                Ok::<_, Fault>(GetProfileResponse { profile })
            })
        })
        .await
    }

    pub(crate) async fn exchange(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::ExchangeCode>,
        request: &ExchangeCodeRequest,
    ) -> Result<ExchangeCodeResponse, Fault> {
        let calling = self.calling(ctx, admitted).await?;
        let partner = calling.id()?;
        let partner_text = calling.serving()?;
        let once = Once::of(admitted, request)?;
        let code = request.code.as_str();
        let found = self.behind_code(ctx, partner, code).await;
        self.boundaries.step_boundary(Boundary::new(
            "market.ExchangeCode",
            "exchange",
            Moment::BeforeChange,
        ));
        let taken = ctx
            .transaction_boxed(Cause::operation("market.ExchangeCode"), |tx| {
                let (once, partner, found) = (&once, &partner_text, &found);
                Box::pin(async move { self.exchange_in(tx, once, partner, code, found).await })
            })
            .await?;
        match taken {
            Taken::Given(answer) => Ok(*answer),
            Taken::Repeat(first) => self.again(ctx, partner, *first).await,
            Taken::Reused { ended } => {
                if ended {
                    self.send_notices(ctx).await?;
                }
                Err(MarketError::CodeInvalid.into())
            }
        }
    }

    /// What an unused code of this partner stands for.
    async fn behind_code(
        &self,
        ctx: &mut Context,
        partner: PartnerId,
        code: &str,
    ) -> Result<Candidate, Fault> {
        let partner_text = partner.to_string();
        let row = ctx
            .read_boxed(|rx| {
                let partner = &partner_text;
                Box::pin(async move { rx.optional::<PeekCode>((code, partner)).await })
            })
            .await?;
        let (party, words) = row.ok_or(MarketError::CodeInvalid)?;
        let party = PartyId::parse(&party).map_err(|_| Fault::Damaged("party"))?;
        self.candidate(party, partner, scopes_of(&words)?).await
    }

    /// A second use of a code is refused and takes the access of that code (`MKT-033`), which
    /// must stay although the request is refused: so it is an outcome, not an error.
    async fn exchange_in(
        &self,
        tx: &mut Tx<'_>,
        once: &Once,
        partner: &str,
        code: &str,
        found: &Result<Candidate, Fault>,
    ) -> Result<Taken, Fault> {
        if let Some(first) = once.first::<ExchangeCodeResponse>(tx).await? {
            return Ok(Taken::Repeat(Box::new(first)));
        }
        let row = tx.optional::<UseCode>((code, partner)).await?;
        let (outcome, party, app, scopes, number) = row.ok_or(Fault::Damaged("code"))?;
        match (&*outcome, found) {
            ("OK", Ok(found)) => {
                let scopes = scopes.ok_or(Fault::Damaged("scope"))?;
                let held = |one: &&MarketScope| scopes.iter().any(|s| s == one.code());
                let given: Vec<_> = found.scopes.iter().filter(held).copied().collect();
                if given.is_empty() {
                    return Err(MarketError::CodeInvalid.into());
                }
                let number = number.ok_or(Fault::Damaged("number"))?;
                let answer = serde_json::json!({ "customerNo": number, "profile": {} });
                let mut answer: ExchangeCodeResponse = read_answer(&answer.to_string())?;
                once.keep(tx, &answer).await?;
                answer.profile = only(found.profile.clone(), &given);
                answer.scopes = given;
                Ok(Taken::Given(Box::new(answer)))
            }
            ("REUSED", _) => {
                let party = party.ok_or(Fault::Damaged("party"))?;
                let person = PartyId::parse(&party).map_err(|_| Fault::Damaged("party"))?;
                let scopes = scopes.ok_or(Fault::Damaged("scope"))?;
                let scopes: Vec<&str> = scopes.iter().map(String::as_str).collect();
                let days = i64::from(self.settings.deletion_days);
                let values = (&*party, partner, app.as_deref(), &*scopes, days);
                let ended = tx.all::<EndAccess>(values).await?;
                removed(tx, person, partner, &ended).await?;
                Ok(Taken::Reused {
                    ended: !ended.is_empty(),
                })
            }
            _ => Err(MarketError::CodeInvalid.into()),
        }
    }

    /// The repeat of an exchange gets what may be given now; nothing was kept of the first.
    async fn again(
        &self,
        ctx: &mut Context,
        partner: PartnerId,
        mut first: ExchangeCodeResponse,
    ) -> Result<ExchangeCodeResponse, Fault> {
        let found = self
            .shared(ctx, partner, first.customer_no.as_str())
            .await?;
        let partner = partner.to_string();
        self.boundaries.step_boundary(Boundary::new(
            "market.ExchangeCode",
            "repeat",
            Moment::BeforeChange,
        ));
        let scopes = ctx
            .transaction_boxed(Cause::operation("market.ExchangeCode"), |tx| {
                let (partner, found) = (&partner, &found);
                Box::pin(async move { still(tx, partner, found).await })
            })
            .await?;
        first.profile = only(found.profile, &scopes);
        first.scopes = scopes;
        Ok(first)
    }

    pub(crate) async fn deleted(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::ConfirmDeletion>,
        request: &ConfirmDeletionRequest,
    ) -> Result<ConfirmDeletionResponse, Fault> {
        let partner = self.calling_in(tx, admitted).await?;
        let once = Once::of(admitted, request)?;
        if let Some(first) = once.first(tx).await? {
            return Ok(first);
        }
        let values = (&*partner, request.customer_no.as_str());
        let row = tx.optional::<ConfirmDeletionOf>(values).await?;
        if row.is_none_or(|row| row.0 != "DONE") {
            return Err(Fault::not_found());
        }
        let answer = ConfirmDeletionResponse {};
        once.keep(tx, &answer).await?;
        Ok(answer)
    }

    pub(crate) async fn accesses<O: Declared>(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<O>,
        request: &ListAccessRequest,
    ) -> Result<ListAccessResponse, Fault> {
        let party = if is_staff(admitted) {
            request.party_id.ok_or(Fault::invalid("party_id"))?
        } else {
            let own = session_party(admitted)?;
            if request.party_id.is_some_and(|asked| asked != own) {
                return Err(Fault::not_found());
            }
            own
        };
        let party = party.to_string();
        let rows = ctx
            .read_boxed(|rx| {
                let party = &party;
                Box::pin(async move { rx.all::<ListAccessOf>((party,)).await })
            })
            .await?;
        let access: Vec<_> = rows.into_iter().map(|row| row.0).collect();
        read_answer(&format!("{{\"access\":[{}]}}", access.join(",")))
    }

    pub(crate) async fn data_requests(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::ListDataRequests>,
        request: &ListDataRequestsRequest,
    ) -> Result<ListDataRequestsResponse, Fault> {
        let partner = request.partner_id.to_string();
        self.may_read(ctx, admitted, &partner).await?;
        let after = request.page_token.as_ref().map(|t| t.as_str().to_owned());
        let limit = i64::try_from(PAGE).map_err(|_| Fault::Damaged("page"))?;
        let rows = ctx
            .read_boxed(|rx| {
                let (partner, after) = (&partner, after.as_deref());
                Box::pin(async move { rx.all::<DataRequests>((partner, after, limit)).await })
            })
            .await?;
        self.page("requests", &rows, PAGE)
    }

    /// Takes `consent.withdrawn` for `partner_share` (`MKT-036`): further use is refused at
    /// once and the partner is told. A repeat changes nothing.
    ///
    /// # Errors
    /// Those of the database.
    pub async fn consent_withdrawn(
        &self,
        ctx: &mut Context,
        person: PartyId,
        partner: PartnerId,
        scopes: &[MarketScope],
    ) -> Result<(), Fault> {
        let (party, partner) = (person.to_string(), partner.to_string());
        let days = i64::from(self.settings.deletion_days);
        self.boundaries.step_boundary(Boundary::new(
            "market.consentWithdrawn",
            "end",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::event("market.consentWithdrawn"), |tx| {
            let (party, partner, scopes) = (&party, &partner, words(scopes));
            Box::pin(async move {
                let values = (&**party, &**partner, None, &*scopes, days);
                let ended = tx.all::<EndAccess>(values).await?;
                removed(tx, person, partner, &ended).await
            })
        })
        .await?;
        self.send_notices(ctx).await?;
        Ok(())
    }

    /// Marks the deletions that were not confirmed in time, at most 100 in one run, alerts
    /// staff, who may suspend the partner, and says how many.
    ///
    /// # Errors
    /// Those of the database.
    pub async fn deletions_due(&self, ctx: &mut Context) -> Result<usize, Fault> {
        self.boundaries.step_boundary(Boundary::new(
            "market.deletionDue",
            "mark",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::job("market.deletionDue"), |tx| {
            Box::pin(async move {
                let rows = tx.all::<OverdueDeletions>((100,)).await?;
                let mut counts = BTreeMap::<String, u64>::new();
                for (partner,) in &rows {
                    let count = counts.entry(partner.clone()).or_default();
                    *count = count.saturating_add(1);
                }
                for (partner, count) in counts {
                    let id = PartnerId::parse(&partner).map_err(|_| Fault::Damaged("partner"))?;
                    let event = MarketEvent::DeletionOverdue(MarketDeletionOverdue {
                        partner_id: id,
                        count,
                    });
                    kit_events::write(tx, &partner, &event).await?;
                    let alert = Alert {
                        reason: "deletion_overdue",
                        subject: partner,
                    };
                    self.company.alert(tx, alert).await?;
                }
                Ok::<_, Fault>(rows.len())
            })
        })
        .await
    }
}
