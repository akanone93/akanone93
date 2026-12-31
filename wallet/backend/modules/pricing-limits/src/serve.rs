// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What each operation does.

use core::time::Duration;

use kit_contract::{Admitted, Decimal, Declared, Refusal, UuidText};
use kit_db::{Cause, Context, DbError, RowId, Tx};
use kit_errors::GeneralError;
use kit_flow::{Boundary, Moment};
use kit_ids::{Instant, PartyId};
use kit_money::{Currency, Money, Ppm};

use crate::interface::{
    CancelLimitRaiseRequest, CancelLimitRaiseResponse, ConfirmRateRequest, ConfirmRateResponse,
    EnterRateRequest, EnterRateResponse, GetFeeListResponse, GetRatesResponse,
    GetRemainingLimitsRequest, GetRemainingLimitsResponse, GrantTemporaryLimitRequest,
    GrantTemporaryLimitResponse, ListRatesRequest, ListRatesResponse, PricingEvent,
    PricingOwnLimitChanged, PricingPublicRate, PricingRemaining, PricingStoredRate,
    SetOwnLimitRequest, SetOwnLimitResponse, op,
};
use crate::module::PricingModule;
use crate::once::Once;
use crate::{
    CheckedFees, CheckedMargins, Code, Customer, LimitRequest, LimitRules, LimitSide, NewRate,
    OwnChange, OwnLimitChange, Period, PricingError, PricingFault, PricingRefusal, Scope,
    TemporaryGrant, TwoPeople, document,
};

/// Why an operation did not end well.
pub(crate) enum Fault {
    General(GeneralError),
    Refused(PricingError),
    /// Nothing is known about the reason, and nothing was made final.
    Unknown,
}

impl Fault {
    pub(crate) const DAMAGED: Self = Self::Unknown;

    pub(crate) const fn invalid(field: &'static str) -> Self {
        Self::General(GeneralError::InvalidRequest { field })
    }
}

impl From<GeneralError> for Fault {
    fn from(error: GeneralError) -> Self {
        Self::General(error)
    }
}

impl From<DbError> for Fault {
    fn from(_: DbError) -> Self {
        Self::Unknown
    }
}

impl From<PricingFault> for Fault {
    fn from(fault: PricingFault) -> Self {
        match fault {
            PricingFault::Refused(PricingRefusal::RateNotAvailable) => {
                Self::Refused(PricingError::RateNotAvailable)
            }
            PricingFault::Refused(PricingRefusal::RuleSetInvalid(_)) => {
                Self::Refused(PricingError::RuleSetInvalid)
            }
            PricingFault::Refused(_) | PricingFault::Db(_) => Self::Unknown,
            PricingFault::Request { field } => Self::invalid(field),
            PricingFault::NotFound => Self::General(GeneralError::NotFound),
            PricingFault::ChangedMeanwhile => Self::General(GeneralError::ChangedMeanwhile),
            PricingFault::Money(_) => Self::invalid("amount"),
        }
    }
}

impl From<Fault> for Refusal<PricingError> {
    fn from(fault: Fault) -> Self {
        match fault {
            Fault::General(error) => error.into(),
            Fault::Refused(error) => error.into(),
            Fault::Unknown => GeneralError::DependencyUnavailable {
                after: Duration::from_secs(1),
            }
            .into(),
        }
    }
}

/// What the cell does not know is refused.
fn known<T>(value: Option<T>) -> Result<T, Fault> {
    value.ok_or(Fault::Unknown)
}

fn code(text: &str, field: &'static str) -> Result<Code, Fault> {
    Code::parse(text).map_err(|_| Fault::invalid(field))
}

fn word(text: &str) -> Result<kit_contract::Code, Fault> {
    kit_contract::Code::parse(text).map_err(|_| Fault::Unknown)
}

fn uuid(id: RowId) -> String {
    let n = u128::from_be_bytes(*id.as_bytes());
    let hex = format!("{n:032x}");
    let part = |from: usize, to: usize| hex.get(from..to).unwrap_or_default();
    [
        part(0, 8),
        part(8, 12),
        part(12, 16),
        part(16, 20),
        part(20, 32),
    ]
    .join("-")
}

/// The party of the person who asks for his own.
fn own<O: Declared>(admitted: &Admitted<O>) -> Result<PartyId, Fault> {
    let session = admitted.principal().evidence().session();
    Ok(session.ok_or(GeneralError::NotFound)?.party())
}

/// The two members of staff who have signed.
fn two<O: Declared>(admitted: &Admitted<O>) -> Result<(String, String, Option<String>), Fault> {
    let signed = admitted.principal().evidence().signed();
    let signed = signed.ok_or(Fault::invalid("approval"))?;
    let second = signed.second().ok_or(Fault::invalid("approval"))?;
    let reason = signed.reason().map(|_| String::new());
    Ok((signed.staff().to_string(), second.to_string(), reason))
}

/// The active documents of one kind.
fn active<'a>(
    documents: &'a crate::Documents,
    kind: &'a str,
) -> impl Iterator<Item = &'a serde_json::Value> {
    let of = move |entry: &(&(String, String), _)| entry.0.0 == kind;
    documents.iter().filter(of).map(|(_, value)| value)
}

impl PricingModule {
    fn limit_rules(&self) -> Result<LimitRules, Fault> {
        let documents = known(self.cell.documents())?;
        let value = known(active(&documents, "limits").next())?;
        let set = document::limits(value).map_err(|_| Fault::Unknown)?;
        let allowed = known(self.cell.allowed(&documents))?;
        let packs = known(self.cell.packs(&documents))?;
        let calendar = known(self.cell.calendar(&documents))?;
        Ok(LimitRules::check(set, &allowed, packs, calendar)?)
    }

    pub(crate) async fn remaining(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::GetRemainingLimits>,
        request: &GetRemainingLimitsRequest,
    ) -> Result<GetRemainingLimitsResponse, Fault> {
        let asked = request.party_id;
        let party = match admitted.principal().evidence().session() {
            // A person sees his own and nobody else's.
            Some(session) if asked.is_some_and(|other| other != session.party()) => {
                return Err(GeneralError::NotFound.into());
            }
            Some(session) => session.party(),
            None => asked.ok_or(Fault::invalid("partyId"))?,
        };
        let rules = self.limit_rules()?;
        self.boundaries.step_boundary(Boundary::new(
            "pricing.GetRemainingLimits",
            "learn",
            Moment::BeforeSending,
        ));
        self.cell.learn(party, "pricing.GetRemainingLimits").await;
        let Customer { facts, places, .. } = known(self.cell.customer(party))?;
        let currency = rules.set().own_currency;
        let one = Money::new(currency, 1)
            .require_positive()
            .map_err(|_| Fault::Unknown)?;
        let name = code(&party.to_string(), "partyId")?;
        let asked = LimitRequest {
            movement_type: code(request.movement_type.as_str(), "movementType")?,
            at: self.clock.now(),
            sent: one,
            received: one,
            source: Some(LimitSide {
                facts,
                places,
                keys: [(Scope::Party, name)].into(),
            }),
            receiver: None,
            receiver_approves: false,
            counterparty: None,
            fulfilled: std::collections::BTreeSet::new(),
            free: None,
        };
        let rates = known(self.cell.history())?.rates;
        let as_of = asked.at;
        let (pricing, rules, rates, asked) = (&self.pricing, &rules, &rates, &asked);
        self.boundaries.step_boundary(Boundary::new(
            "pricing.GetRemainingLimits",
            "read_limits",
            Moment::BeforeChange,
        ));
        let limits = ctx
            .transaction_boxed(Cause::operation("pricing.GetRemainingLimits"), |tx| {
                Box::pin(async move {
                    pricing
                        .remaining_limits(tx, rules, rates, asked, None)
                        .await
                        .map_err(Fault::from)
                })
            })
            .await?;
        let line = |l: crate::Remaining| {
            Ok(PricingRemaining {
                limit: word(l.limit.as_str())?,
                scope: word(l.scope.as_str())?,
                measure: word(l.measure.as_str())?,
                period: word(l.period.as_str())?,
                currency: l.currency,
                maximum: l.maximum,
                left: l.left,
                free_at: l.free_at,
            })
        };
        Ok(GetRemainingLimitsResponse {
            limits: limits.into_iter().map(line).collect::<Result<_, Fault>>()?,
            as_of,
        })
    }

    pub(crate) async fn own_limit(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::SetOwnLimit>,
        request: &SetOwnLimitRequest,
    ) -> Result<SetOwnLimitResponse, Fault> {
        let (once, first) = Once::take(tx, admitted, request).await?;
        if let Some(first) = first {
            return Ok(first);
        }
        let party = own(admitted)?;
        let period = match request.period.as_str() {
            "movement" => Period::Movement,
            "day" => Period::Day,
            _ => return Err(Fault::invalid("period")),
        };
        let change = OwnLimitChange {
            party: code(&party.to_string(), "partyId")?,
            group: code(request.group.as_str(), "group")?,
            period,
            maximum: request.maximum,
            raise_delay: known(self.cell.raise_delay(party))?,
        };
        let rules = self.limit_rules()?;
        let starts_at = match self.pricing.set_own_limit(tx, &rules, &change).await? {
            OwnChange::Now => None,
            OwnChange::Waits { starts_at } => Some(starts_at),
        };
        let event = PricingEvent::OwnLimitChanged(PricingOwnLimitChanged {
            party_id: party,
            group: request.group.clone(),
            start_time: starts_at.unwrap_or_else(|| self.clock.now()),
        });
        self.outbox.write(tx, party.to_string(), event).await?;
        let answer = SetOwnLimitResponse { starts_at };
        once.keep(tx, &answer).await?;
        Ok(answer)
    }

    pub(crate) async fn cancel_raise(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::CancelLimitRaise>,
        request: &CancelLimitRaiseRequest,
    ) -> Result<CancelLimitRaiseResponse, Fault> {
        let (once, first) = Once::take(tx, admitted, request).await?;
        if let Some(first) = first {
            return Ok(first);
        }
        // Cancelling is the stricter direction, so every waiting raise goes.
        let party = code(&own(admitted)?.to_string(), "partyId")?;
        let dropped = self.pricing.cancel_waiting_raises(tx, &party).await?;
        let cancelled = u32::try_from(dropped).map_err(|_| Fault::Unknown)?;
        let answer = CancelLimitRaiseResponse { cancelled };
        once.keep(tx, &answer).await?;
        Ok(answer)
    }

    pub(crate) async fn grant(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::GrantTemporaryLimit>,
        request: &GrantTemporaryLimitRequest,
    ) -> Result<GrantTemporaryLimitResponse, Fault> {
        let (once, first) = Once::take(tx, admitted, request).await?;
        if let Some(first) = first {
            return Ok(first);
        }
        let (requested_by, confirmed_by, _) = two(admitted)?;
        let customer = known(self.cell.customer(request.party_id))?;
        let grant = TemporaryGrant {
            party: code(&request.party_id.to_string(), "partyId")?,
            limit: code(request.limit.as_str(), "limit")?,
            maximum: request.maximum,
            until: request.until,
            reason: request.reason.as_str(),
            requested_by: &requested_by,
            confirmed_by: &confirmed_by,
            facts: &customer.facts,
            place: &customer.home,
        };
        let rules = self.limit_rules()?;
        self.pricing
            .grant_temporary_limit(tx, &rules, &grant)
            .await?;
        let answer = GrantTemporaryLimitResponse { done: true };
        once.keep(tx, &answer).await?;
        Ok(answer)
    }

    pub(crate) async fn confirm(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::ConfirmRate>,
        request: &ConfirmRateRequest,
    ) -> Result<ConfirmRateResponse, Fault> {
        let (once, first) = Once::take(tx, admitted, request).await?;
        if let Some(first) = first {
            return Ok(first);
        }
        let (requested_by, confirmed_by, _) = two(admitted)?;
        let people = TwoPeople {
            requested_by: &requested_by,
            confirmed_by: &confirmed_by,
        };
        let digits: String = request
            .rate_id
            .as_str()
            .chars()
            .filter(|c| *c != '-')
            .collect();
        let id = u128::from_str_radix(&digits, 16).map_err(|_| Fault::invalid("rateId"))?;
        let id = RowId::new(id.to_be_bytes());
        self.pricing.confirm_rate(tx, id, people).await?;
        let answer = ConfirmRateResponse { done: true };
        once.keep(tx, &answer).await?;
        Ok(answer)
    }

    pub(crate) async fn enter(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::EnterRate>,
        request: &EnterRateRequest,
    ) -> Result<EnterRateResponse, Fault> {
        let (once, first) = Once::take(tx, admitted, request).await?;
        if let Some(first) = first {
            return Ok(first);
        }
        let (requested_by, confirmed_by, _) = two(admitted)?;
        let (_, jump) = known(self.cell.rate_rules())?;
        let mid = crate::MidRate::parse(request.base, request.quote, request.mid.as_str())?;
        let rate = NewRate {
            mid,
            source: "staff",
            read_at: self.clock.now(),
            ends_at: request.ends_at,
            max_jump: i32::try_from(jump)
                .ok()
                .and_then(|jump| Ppm::new(jump).ok())
                .ok_or(Fault::Unknown)?,
            entered_by: Some(TwoPeople {
                requested_by: &requested_by,
                confirmed_by: &confirmed_by,
            }),
        };
        let waiting = self.pricing.add_rate(tx, &rate).await?;
        let answer = EnterRateResponse { waiting };
        once.keep(tx, &answer).await?;
        Ok(answer)
    }

    pub(crate) async fn stored_rates(
        &self,
        ctx: &mut Context,
        request: &ListRatesRequest,
    ) -> Result<ListRatesResponse, Fault> {
        let (base, quote) = (request.base, request.quote);
        let pricing = &self.pricing;
        self.boundaries.step_boundary(Boundary::new(
            "pricing.ListRates",
            "read_rates",
            Moment::BeforeChange,
        ));
        let (rates, positions) = ctx
            .transaction_boxed(Cause::operation("pricing.ListRates"), |tx| {
                Box::pin(async move {
                    let rates = pricing.list_rates(tx, base, quote).await?;
                    Ok::<_, Fault>((rates, pricing.positions(tx).await?))
                })
            })
            .await?;
        let line = |r: crate::StoredRate| {
            Ok(PricingStoredRate {
                rate_id: UuidText::parse(&uuid(r.id)).map_err(|_| Fault::Unknown)?,
                mid: Decimal::parse(&r.mid).map_err(|_| Fault::Unknown)?,
                source: word(&r.source)?,
                waiting: r.waiting,
                read_at: r.read_at,
                ends_at: r.ends_at,
            })
        };
        Ok(ListRatesResponse {
            rates: rates.into_iter().map(line).collect::<Result<_, Fault>>()?,
            positions,
            as_of: self.clock.now(),
        })
    }

    /// The pairs of the active margins, and each with a usable rate. Nothing about who asks.
    pub(crate) async fn public_rates(&self, ctx: &mut Context) -> Result<GetRatesResponse, Fault> {
        let documents = known(self.cell.documents())?;
        let allowed = known(self.cell.allowed(&documents))?;
        let now = self.clock.now();
        let mut pairs = Vec::<(Currency, Currency)>::new();
        for value in active(&documents, "rates") {
            let set = document::rates(value).map_err(|_| Fault::Unknown)?;
            let set = CheckedMargins::check(set, &allowed)?;
            if set.set().effective_from <= now {
                for rule in &set.set().rules {
                    if !pairs.contains(&(rule.from, rule.to)) {
                        pairs.push((rule.from, rule.to));
                    }
                }
            }
        }
        let (age, _) = known(self.cell.rate_rules())?;
        let (pricing, pairs) = (&self.pricing, &pairs);
        self.boundaries.step_boundary(Boundary::new(
            "pricing.GetRates",
            "read_public_rates",
            Moment::BeforeChange,
        ));
        let found = ctx
            .transaction_boxed(Cause::operation("pricing.GetRates"), |tx| {
                Box::pin(async move {
                    let mut found = Vec::new();
                    for &(from, to) in pairs {
                        match pricing.usable_rate(tx, from, to, age).await {
                            Ok(rate) => found.push((from, to, rate)),
                            Err(PricingFault::Refused(PricingRefusal::RateNotAvailable)) => {}
                            Err(other) => return Err(Fault::from(other)),
                        }
                    }
                    Ok(found)
                })
            })
            .await?;
        let line = |(base, quote, rate): (Currency, Currency, crate::UsableRate)| {
            Ok(PricingPublicRate {
                base,
                quote,
                mid: Decimal::parse(&rate.mid.value_text()).map_err(|_| Fault::Unknown)?,
                valid_until: rate.ends_at,
            })
        };
        Ok(GetRatesResponse {
            rates: found.into_iter().map(line).collect::<Result<_, Fault>>()?,
            as_of: now,
        })
    }

    /// The fees of the schedules that hold now.
    pub(crate) fn fee_lists(&self) -> Result<GetFeeListResponse, Fault> {
        let documents = known(self.cell.documents())?;
        let allowed = known(self.cell.allowed(&documents))?;
        let packs = known(self.cell.packs(&documents))?;
        let languages = known(self.cell.languages())?;
        let languages: std::collections::BTreeSet<Code> = languages
            .iter()
            .map(|l| code(l, "languages.list"))
            .collect::<Result<_, _>>()?;
        let now = self.clock.now();
        let mut schedules = Vec::new();
        let mut as_of: Option<Instant> = None;
        for value in active(&documents, "fees") {
            let schedule = document::fees(value).map_err(|_| Fault::Unknown)?;
            let fees = CheckedFees::check(schedule, &allowed, &packs)?;
            // A price is shown from its start and never before.
            if fees.schedule().effective_from > now {
                continue;
            }
            let list = crate::fee_list(&fees, &packs, languages.clone())?;
            as_of = as_of.max(Some(list.effective_from));
            schedules.push(crate::shown::list(list)?);
        }
        Ok(GetFeeListResponse {
            schedules,
            as_of: known(as_of)?,
        })
    }
}
