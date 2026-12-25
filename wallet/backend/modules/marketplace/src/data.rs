// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What a partner server is given (`MKT-032` to `MKT-038`): only the partner customer number
//! and what the customer granted to a mini app, and only while access, version, partner,
//! customer and consent are in order when the answer is given.

use kit_contract::Admitted;
use kit_db::{Cause, Context, Tx};
use kit_flow::{Boundary, Moment};
use kit_ids::{PartnerId, PartyId};

use crate::access::{removed, scopes_of};
use crate::module::read_answer;
use crate::once::Once;
use crate::queries::{AccessOfNumber, EndAccess, LockShared, PeekCode, SharedScopes, UseCode};
use crate::{
    ExchangeCodeRequest, ExchangeCodeResponse, Fault, GetProfileRequest, GetProfileResponse,
    MarketError, MarketModule, MarketProfile, MarketScope, op,
};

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

impl MarketModule {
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
                // The scopes are kept, so that a repeat never gets more than the first answer.
                answer.scopes = given;
                once.keep(tx, &answer).await?;
                answer.profile = only(found.profile.clone(), &answer.scopes);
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
        let scopes: Vec<_> = scopes
            .into_iter()
            .filter(|scope| first.scopes.contains(scope))
            .collect();
        if scopes.is_empty() {
            return Err(Fault::not_found());
        }
        first.profile = only(found.profile, &scopes);
        first.scopes = scopes;
        Ok(first)
    }
}
