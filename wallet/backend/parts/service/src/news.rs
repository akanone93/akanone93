// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The events of other modules on their way to the modules of this program (`ARC-106`). An event
//! is news and never an order: it ends or stops, or it makes the module ask the owner. What
//! gives money or a right again is asked of its owner by the module.

use std::pin::Pin;
use std::sync::Arc;

use kit_contract::{Code, EntityRef, Wire as _};
use kit_db::{Cause, Context, DbError, Owner};
use kit_events::News;
use kit_flow::{Boundaries, Boundary, Moment};
use kit_ids::{
    ApplicationId, CalendarDate, CaseId, FraudReportId, Instant, MovementId, PartnerId, PartyId,
    QuoteId, RelationId,
};
use kit_money::Money;
use kit_program::ask::OnWork;
use kit_program::news::{Inbox, Taking};
use payments::MovementNews;
use serde_json::Value;
use standing::Live;

use crate::net::Net;

/// The work on one event; nothing brings it again.
type Work<'a> = Pin<Box<dyn Future<Output = Option<()>> + Send + 'a>>;

/// What an event says.
#[derive(Clone, Copy)]
struct Fact<'a> {
    /// Its type without the version, which is always the first one.
    name: &'a str,
    data: &'a Value,
    news: &'a News,
}

impl<'a> Fact<'a> {
    fn of(news: &'a News) -> Self {
        let (kind, data) = news.content();
        // Another version is another event, which nobody here knows.
        let name = kind.strip_suffix(".v1").unwrap_or("");
        Self { name, data, news }
    }

    /// A word of the event; without it the event comes again and staff is alerted.
    fn word(&self, key: &str) -> Option<&'a str> {
        self.data.get(key)?.as_str()
    }

    fn id<T: std::str::FromStr>(&self, key: &str) -> Option<T> {
        self.word(key)?.parse().ok()
    }

    fn money(&self, key: &str) -> Option<kit_money::Money> {
        let money = self.data.get(key)?;
        let currency = kit_money::Currency::parse(money.get("currencyCode")?.as_str()?).ok()?;
        let units = money.get("minorUnits")?.as_str()?.parse().ok()?;
        Some(kit_money::Money::new(currency, units))
    }

    /// The quote, the movement and the end of a movement; nothing for one without a quote and
    /// for another event.
    fn moved(&self) -> Option<Moved> {
        let end = match self.name {
            "movement.completed" => MovementNews::Completed,
            "movement.failed" => MovementNews::Failed,
            "movement.refused" => MovementNews::Refused,
            "movement.cancelled" => MovementNews::Cancelled,
            "movement.expired" => MovementNews::Expired,
            _ => return None,
        };
        Some((self.id("quoteId")?, self.id("movementId")?, end))
    }

    /// The party whose state has changed, with the new state. A relation changes its state too,
    /// and it is no party.
    fn state(&self) -> Option<(Option<PartyId>, &'a str)> {
        let state = self.word("newState")?;
        Some((self.word("entityId")?.parse().ok(), state))
    }
}

type Moved = (QuoteId, MovementId, MovementNews);

/// Hands each event to a module and notes it in the inbox of its schema. The work is written so
/// that a repeat changes nothing; what comes a second time after a crash is harmless.
struct Taker<S, F> {
    storage: S,
    work: F,
}

/// The event was not noted; it comes again.
struct NotTaken;

impl From<DbError> for NotTaken {
    fn from(_: DbError) -> Self {
        Self
    }
}

impl<S, F> Inbox for Taker<S, F>
where
    S: Owner + Copy + Send + Sync,
    F: for<'a> Fn(&'a mut Context, Fact<'a>) -> Work<'a> + Send + Sync,
{
    fn take<'a>(&'a self, ctx: &'a mut Context, news: &'a News) -> Taking<'a> {
        Box::pin(async move {
            if (self.work)(ctx, Fact::of(news)).await.is_none() {
                return false;
            }
            let cause = Cause::event("service.TakeEvent");
            let noted = kit_events::receive(ctx, self.storage, news, cause, |_| {
                Box::pin(async { Ok::<_, NotTaken>(()) })
            });
            noted.await.is_ok()
        })
    }
}

fn taker<S, F>(storage: S, work: F) -> Arc<dyn Inbox>
where
    S: Owner + Copy + Send + Sync + 'static,
    F: for<'a> Fn(&'a mut Context, Fact<'a>) -> Work<'a> + Send + Sync + 'static,
{
    Arc::new(Taker { storage, work })
}

/// As `taker`, for a module that asks others while it works on an event: an event brings no
/// person, so that the module asks for this purpose of its own, as its jobs do. Without one
/// every question is refused before it is sent.
fn asking<S, F>(storage: S, purpose: &'static str, work: F) -> Arc<dyn Inbox>
where
    S: Owner + Copy + Send + Sync + 'static,
    F: for<'a> Fn(&'a mut Context, Fact<'a>) -> Work<'a> + Send + Sync + 'static,
{
    taker(storage, move |ctx, fact| {
        Box::pin(OnWork::purpose(purpose).during(work(ctx, fact)))
    })
}

/// Links that rest on a relation end with it (`ACC-022`).
pub(crate) fn to_accounts(module: Arc<Live<accounts::AccountModule>>) -> Arc<dyn Inbox> {
    taker(accounts::Storage, move |ctx, fact| {
        let module = module.now();
        Box::pin(async move {
            if fact.name != "party.relationEnded" {
                return Some(());
            }
            let relation = EntityRef::parse(fact.word("relationId")?).ok()?;
            let cause = Cause::event("party.relationEnded");
            Boundaries::default().step_boundary(Boundary::new(
                "accounts.news",
                "relation",
                Moment::BeforeChange,
            ));
            let done = ctx.transaction_boxed(cause, |tx| {
                let (module, relation) = (&module, &relation);
                Box::pin(async move {
                    let done = module.relation_ended(tx, relation).await;
                    done.map_err(|_| NotTaken)
                })
            });
            done.await.ok()
        })
    })
}

/// The end of a registration as an agent (`AGT-001`), and of a cash service or of the way of
/// float, which only the quote names.
pub(crate) fn to_agents<O: agents::Outside + 'static>(
    module: Arc<Live<agents::AgentModule<O>>>,
) -> Arc<dyn Inbox> {
    taker(agents::Storage, move |ctx, fact| {
        let module = module.now();
        Box::pin(async move {
            if let Some((quote, movement, end)) = fact.moved() {
                let completed = end == MovementNews::Completed;
                let done = module.service_ended(ctx, quote, movement, completed);
                return done.await.ok();
            }
            // The assistants of who leaves end; an outlet with something open stays.
            if fact.name == "party.statusChanged" {
                return match fact.state()? {
                    (Some(party), "closed" | "erased") => {
                        module.close_party(ctx, party).await.ok().map(|_| ())
                    }
                    _ => Some(()),
                };
            }
            // A transfer waits for its receiver: whoever sent it has paid (AGT-082).
            if fact.name == "movement.awaitingApproval" {
                if fact.data.get("quoteId").is_none() {
                    return Some(());
                }
                let (quote, movement) = (fact.id("quoteId")?, fact.id("movementId")?);
                return module.service_waits(ctx, quote, movement).await.ok();
            }
            // What was undone gives no commission; a refund by the customer is another service.
            if fact.name == "movement.linked" {
                if fact.word("relation")? != "MOVEMENT_RELATION_REVERSES" {
                    return Some(());
                }
                let done = module.movement_reversed(ctx, fact.id("parentId")?);
                return done.await.ok();
            }
            let Some(completed) = completed(fact) else {
                return Some(());
            };
            let application = fact.id("applicationId")?;
            let done = module.onboarding_ended(ctx, application, completed);
            done.await.ok()
        })
    })
}

/// Whether a movement undoes another one or gives its money back, in whole or in part; not so a
/// fee or an item. One that does not say what it is counts here, and is then not taken over.
fn gives_back(fact: Fact<'_>) -> bool {
    let back = [
        "MOVEMENT_RELATION_RETURNS",
        "MOVEMENT_RELATION_REVERSES",
        "MOVEMENT_RELATION_REFUNDS",
        "MOVEMENT_RELATION_CHARGES_BACK",
    ];
    let relation = fact.word("relation");
    fact.name == "movement.linked" && relation.is_none_or(|word| back.contains(&word))
}

/// What a movement gives back, and of which one.
fn given_back(fact: Fact<'_>) -> Option<marketplace::Linked> {
    fact.word("relation")?;
    Some(marketplace::Linked {
        source: fact.id("parentId")?,
        link: fact.id("movementId")?,
        amount: Money::accept(fact.data.get("amount")?.clone()).ok()?,
    })
}

/// What the receiver of a movement paid for it, in minor units.
fn charged(fact: Fact<'_>) -> Option<i64> {
    let charges = fact.data.get("charges")?.as_array()?;
    let paid = charges
        .iter()
        .filter(|charge| charge.get("payer").and_then(Value::as_str) == Some(RECEIVER));
    paid.map(|charge| {
        Some(
            Money::accept(charge.get("amount")?.clone())
                .ok()?
                .minor_units(),
        )
    })
    .try_fold(0_i64, |sum, one| sum.checked_add(one?))
}

/// The side of a charge that receives the money.
const RECEIVER: &str = "MOVEMENT_PAYER_RECEIVER";

/// Whether a movement has ended, and how; nothing for another event. It may have no quote.
fn ended(fact: Fact<'_>) -> Option<bool> {
    match fact.name {
        "movement.completed" => Some(true),
        "movement.failed" | "movement.refused" | "movement.cancelled" | "movement.expired" => {
            Some(false)
        }
        _ => None,
    }
}

/// Whether an application that has ended was completed; nothing for another event. Which module
/// it is of only that module knows, by the ID.
fn completed(fact: Fact<'_>) -> Option<bool> {
    match fact.name {
        "onboarding.completed" => Some(true),
        "onboarding.refused" | "onboarding.expired" => Some(false),
        _ => None,
    }
}

/// The access of a user ends with the relation to the company (business.md §3.2), and a company
/// whose organisation is restricted orders nothing until it is so no longer (§3.1). A company
/// that has finished its registration gets its account (`BUS-001`).
pub(crate) fn to_business(module: Arc<Live<business::BusinessModule>>) -> Arc<dyn Inbox> {
    asking(
        business::Storage,
        "business.ListAccounts",
        move |ctx, fact| {
            let module = module.now();
            Box::pin(async move {
                match fact.name {
                    "onboarding.completed" => {
                        if fact.word("kind") != Some("ONBOARDING_KIND_BUSINESS") {
                            return Some(());
                        }
                        let application: ApplicationId = fact.id("applicationId")?;
                        let (application, party) = (application.to_string(), fact.id("partyId")?);
                        let done = module.company_onboarded(ctx, &application, party).await;
                        done.ok()
                    }
                    "party.relationEnded" => {
                        let relation: RelationId = fact.id("relationId")?;
                        module.relation_ended(ctx, relation).await.ok()
                    }
                    "party.statusChanged" => {
                        let (Some(party), state) = fact.state()? else {
                            return Some(());
                        };
                        // Only the state `active` ends the restriction; an unknown one begins it.
                        let restricted = state != "active";
                        module.party_restricted(ctx, party, restricted).await.ok()
                    }
                    _ => Some(()),
                }
            })
        },
    )
}

/// The end of the consent or of the person deletes the results (insights.md §3).
pub(crate) fn to_insights(module: Arc<Live<insights::InsightModule>>) -> Arc<dyn Inbox> {
    taker(insights::Storage, move |ctx, fact| {
        let module = module.now();
        Box::pin(async move {
            let (party, record) = match fact.name {
                "consent.withdrawn" | "consent.expired" => {
                    if fact.word("purpose")? != "CONSENT_PURPOSE_INSIGHTS" {
                        return Some(());
                    }
                    (fact.id("partyId")?, Some(fact.id("recordId")?))
                }
                "party.statusChanged" => match fact.state()? {
                    (Some(party), "closed" | "erased") => (party, None),
                    _ => return Some(()),
                },
                "party.erased" => (fact.id("partyId")?, None),
                _ => return Some(()),
            };
            module.consent_ended(ctx, party, record).await.ok()
        })
    })
}

/// A person whose data is erased leaves the reports, and their pseudonym goes with the next
/// extract (`RPT-056`).
pub(crate) fn to_reporting(module: Arc<reporting::ReportModule>) -> Arc<dyn Inbox> {
    taker(reporting::Storage, move |ctx, fact| {
        let module = module.clone();
        Box::pin(async move {
            if fact.name != "consent.dataErased" {
                return Some(());
            }
            module.erased(ctx, fact.id("partyId")?).await.ok()
        })
    })
}

/// The access of a partner ends with the consent (`MKT-036`), and a partner whose organisation is
/// restricted or closed is suspended (`MKT-003`).
pub(crate) fn to_marketplace(module: Arc<Live<marketplace::MarketModule>>) -> Arc<dyn Inbox> {
    asking(
        marketplace::Storage,
        "market.ListAccess",
        move |ctx, fact| {
            let module = module.now();
            Box::pin(async move {
                if let Some(completed) = ended(fact) {
                    let amount = Money::accept(fact.data.get("amount")?.clone()).ok()?;
                    let fee = if completed { charged(fact)? } else { 0 };
                    let fee = Money::new(amount.currency(), fee);
                    let movement = fact.id("movementId")?;
                    let done = module.movement_finished(ctx, movement, completed, fee);
                    return done.await.ok();
                }
                if gives_back(fact) {
                    let linked = given_back(fact)?;
                    return module.movement_linked(ctx, &linked).await.ok();
                }
                match fact.name {
                    "consent.withdrawn" => {
                        if fact.word("purpose")? != "CONSENT_PURPOSE_PARTNER_SHARE" {
                            return Some(());
                        }
                        let partner: PartnerId = fact.id("receiver")?;
                        let person = fact.id("partyId")?;
                        module.consent_ended(ctx, person, partner).await.ok()
                    }
                    "party.statusChanged" => {
                        let standing = match fact.state()? {
                            (Some(party), "restricted") => {
                                (party, marketplace::Standing::Restricted)
                            }
                            (Some(party), "closed" | "erased") => {
                                (party, marketplace::Standing::Closed)
                            }
                            _ => return Some(()),
                        };
                        let done = module.organisation_changed(ctx, standing.0, standing.1);
                        done.await.ok()
                    }
                    _ => Some(()),
                }
            })
        },
    )
}

/// The movements that concern a merchant.
const OF_SHOPS: [&str; 2] = ["merchant_payment", "refund"];

/// The end of a registration as a merchant (`MER-003`), of the work of a person or a device in a
/// shop (`MER-015`), disputes (`MER-080`, `MER-081`) and a party that is restricted (`MER-084`).
pub(crate) fn to_merchants<O: merchants::Outside + 'static>(
    module: Arc<Live<merchants::MerchantModule<O>>>,
) -> Arc<dyn Inbox> {
    asking(merchants::Storage, "merchant.Apply", move |ctx, fact| {
        let module = module.now();
        Box::pin(async move {
            if let Some(completed) = completed(fact) {
                let application = fact.id("applicationId")?;
                let done = module.application_ended(ctx, application, completed);
                return done.await.ok();
            }
            // Amount, shop and state are asked at `movement`, never taken from the event.
            if ended(fact).is_some() {
                let movement = fact.id("movementId")?;
                if !OF_SHOPS.contains(&fact.word("movementType")?) {
                    return Some(());
                }
                return module.movement_ended(ctx, movement).await.ok();
            }
            match fact.name {
                "party.relationEnded" => {
                    if fact.word("kind")? != "PARTY_RELATION_KIND_CASHIER_OF" {
                        return Some(());
                    }
                    let person = fact.id("fromRef")?;
                    let shop = fact.word("toRef")?;
                    module.person_ended(ctx, person, Some(shop)).await.ok()
                }
                "identity.deviceRemoved" => {
                    let device = fact.word("deviceId")?;
                    module.device_removed(ctx, device).await.ok()
                }
                // Back it goes by two members of staff only (`MER-084`).
                "party.statusChanged" => match fact.state()? {
                    // Who leaves works in no shop. Whoever still has a merchant left without
                    // ending it: it takes no more money (`MER-084`).
                    (Some(party), state @ ("closed" | "erased" | "restricted" | "deceased")) => {
                        let left = matches!(state, "closed" | "erased");
                        if left && module.close_party(ctx, party).await.ok()? {
                            return Some(());
                        }
                        let why = Code::parse("party_restricted").ok()?;
                        let state = merchants::MerchantState::Suspended;
                        module.party_restricted(ctx, party, state, &why).await.ok()
                    }
                    _ => Some(()),
                },
                "support.disputeOpened" => {
                    let amount = fact.data.get("amount")?.get("minorUnits")?;
                    let dispute = merchants::Disputed {
                        dispute: fact.word("disputeId")?.to_owned(),
                        movement: fact.id("movementId")?,
                        reason: fact.word("kind")?.to_owned(),
                        amount: amount.as_str()?.parse().ok()?,
                        deadline: None,
                    };
                    module.dispute_opened(ctx, &dispute).await.ok()
                }
                "support.disputeDecided" => {
                    // Money that the institution itself gives is no finding against the shop.
                    let won = match fact.word("result")? {
                        "SUPPORT_RESULT_REFUSED"
                        | "SUPPORT_RESULT_DELIVERED"
                        | "SUPPORT_RESULT_ADJUSTMENT" => true,
                        "SUPPORT_RESULT_REVERSAL"
                        | "SUPPORT_RESULT_REFUND"
                        | "SUPPORT_RESULT_RETURN"
                        | "SUPPORT_RESULT_CHARGEBACK" => false,
                        _ => return None,
                    };
                    let dispute = fact.word("disputeId")?;
                    module.dispute_decided(ctx, dispute, won).await.ok()
                }
                _ => Some(()),
            }
        })
    })
}

/// What a person has done at `identity`, a new rating (`ONB-077`), and the first movement of a
/// person whom an agent has registered (`ONB-056`).
pub(crate) fn to_onboarding<P: onboarding::Ports + 'static>(
    module: Arc<onboarding::OnboardingModule<P>>,
) -> Arc<dyn Inbox> {
    asking(
        onboarding::Storage,
        "onboarding.SubmitStep",
        move |ctx, fact| {
            let module = module.clone();
            Box::pin(async move {
                match fact.name {
                    "identity.pinChanged" => {
                        module.pin_changed(ctx, fact.id("partyId")?).await.ok()
                    }
                    "identity.deviceRegistered" => {
                        let party = fact.id("partyId")?;
                        module.device_registered(ctx, party).await.ok()
                    }
                    "movement.completed" => {
                        // Money from outside has no payer here, and nobody has used anything.
                        let Some(payer) = fact.id("sourcePartyId") else {
                            return Some(());
                        };
                        module.movement_completed(ctx, payer).await.ok()
                    }
                    "risk.partyRatingChanged" => {
                        module.rating_changed(ctx, fact.id("partyId")?).await.ok()
                    }
                    _ => Some(()),
                }
            })
        },
    )
}

/// The end of the movement of a purchase (payments.md §3.2); automatic payments and reminders
/// stop with the state of the person (`PMT-048`). Payments that were paused stay so until the
/// customer or staff resume them.
pub(crate) fn to_payments<O: payments::Outside + 'static>(
    module: Arc<Live<(Arc<payments::PaymentModule<O>>, bool)>>,
) -> Arc<dyn Inbox> {
    taker(payments::Storage, move |ctx, fact| {
        let module = module.now().0.clone();
        Box::pin(async move {
            if let Some((quote_id, movement_id, news)) = fact.moved() {
                let seen = payments::MovementSeen {
                    quote_id,
                    movement_id,
                    movement_type: fact.word("movementType")?.to_owned(),
                    amount: Money::accept(fact.data.get("amount")?.clone()).ok()?,
                    source_party: fact.word("sourcePartyId").map(str::to_owned),
                    news,
                };
                return module.movement_event(ctx, seen).await.ok();
            }
            if fact.name != "party.statusChanged" {
                return Some(());
            }
            let (Some(party), state) = fact.state()? else {
                return Some(());
            };
            let done = module.party_status_changed(ctx, party, state == "active");
            done.await.ok()?;
            // Saved billers, reminders and mandates end with the relationship (`PMT-049`).
            if matches!(state, "closed" | "erased") {
                module.close_party(ctx, party).await.ok()?;
            }
            Some(())
        })
    })
}

/// Every card and token of a person ends with the relationship.
pub(crate) fn to_cards(module: Arc<Live<cards::CardModule>>) -> Arc<dyn Inbox> {
    taker(cards::Storage, move |ctx, fact| {
        let module = module.now();
        Box::pin(async move {
            if fact.name != "party.statusChanged" {
                return Some(());
            }
            match fact.state()? {
                (Some(party), "closed" | "erased") => module.close(ctx, party).await.ok(),
                _ => Some(()),
            }
        })
    })
}

/// A loan is paid back with its movement (`LND-060`), and for a person who has died nothing runs
/// on (`LND-087`). What was paid, and whether the person has died, is asked of the owner.
pub(crate) fn to_lending(module: Arc<Live<crate::lending::Held>>) -> Arc<dyn Inbox> {
    asking(lending::Storage, "lending.RunDayEnd", move |ctx, fact| {
        let module = module.now().0.clone();
        Box::pin(async move {
            match fact.name {
                "party.statusChanged" => match fact.state()? {
                    (Some(party), "deceased") => module.follow_party(ctx, party).await.ok(),
                    _ => Some(()),
                },
                "movement.completed" if fact.word("movementType")? == "loan_repayment" => {
                    let movement = fact.id("movementId")?;
                    module.follow_repayment(ctx, movement).await.ok()
                }
                _ => Some(()),
            }
        })
    })
}

/// The dues of a member who has died end (`SAV-052`), a payment that came back is left out of
/// what is still to be collected, and a disputed line shows it.
pub(crate) fn to_savings<O: savings::Outside + 'static>(
    module: Arc<Live<savings::SavingsModule<O>>>,
    net: Arc<Net>,
) -> Arc<dyn Inbox> {
    asking(savings::Storage, "savings.CreateGoal", move |ctx, fact| {
        let (module, net) = (module.now(), net.clone());
        Box::pin(async move {
            if gives_back(fact) {
                let source = given_back(fact)?.source;
                return module.payment_returned(ctx, source).await.ok();
            }
            match fact.name {
                "party.statusChanged" => match fact.state()? {
                    (Some(party), "deceased") => module.member_deceased(ctx, party).await.ok(),
                    _ => Some(()),
                },
                // `SAV-067`: the child is of age. The event alone gives nobody a right (`ARC-077`):
                // while `parties` still knows a guardian, it comes again.
                "party.relationEnded" => {
                    let guardian = fact.word("kind")? == "PARTY_RELATION_KIND_GUARDIAN_OF";
                    if !guardian || fact.word("reasonCode") != Some("majority") {
                        return Some(());
                    }
                    let child: PartyId = fact.id("toRef")?;
                    if net.guarded(&child.to_string()).await.ok()? {
                        return None;
                    }
                    module.holder_of_age(ctx, child).await.ok()
                }
                // `SAV-054`: a line of a group shows that it is disputed.
                "support.disputeOpened" | "support.disputeDecided" => {
                    if fact.data.get("movementId").is_none_or(Value::is_null) {
                        return Some(());
                    }
                    let open = fact.name == "support.disputeOpened";
                    let movement = fact.id("movementId")?;
                    module.group_line_disputed(ctx, movement, open).await.ok()
                }
                _ => Some(()),
            }
        })
    })
}

/// The decision about a report of fraud (trust.md §3.3).
pub(crate) fn to_trust<P: trust::Ports + 'static>(
    module: Arc<Live<trust::TrustModule<P>>>,
) -> Arc<dyn Inbox> {
    asking(trust::Storage, "trust.ReportFraud", move |ctx, fact| {
        let module = module.now();
        Box::pin(async move {
            // A case of a restricted kind does not say its kind.
            let of_a_report = fact.word("kind") == Some("RISK_CASE_KIND_CUSTOMER_REPORT");
            if fact.name != "risk.caseClosed" || !of_a_report {
                return Some(());
            }
            let result = match fact.word("result")? {
                "RISK_CASE_RESULT_CONFIRMED" => trust::TrustReportResult::Confirmed,
                "RISK_CASE_RESULT_NOT_CONFIRMED" => trust::TrustReportResult::NotConfirmed,
                "RISK_CASE_RESULT_FALSE_REPORT" => trust::TrustReportResult::FalseReport,
                // The person has withdrawn it, here.
                "RISK_CASE_RESULT_WITHDRAWN" => return Some(()),
                _ => return None,
            };
            let (report, case): (FraudReportId, CaseId) =
                (fact.id("subjectId")?, fact.id("caseId")?);
            module.case_closed(ctx, report, case, result).await.ok()
        })
    })
}

/// Movements that carry out what a dispute has decided (`SUP-068`).
pub(crate) fn to_support<P: support::Ports + 'static>(
    module: Arc<Live<support::SupportModule<P>>>,
) -> Arc<dyn Inbox> {
    asking(support::Storage, "support.OpenDispute", move |ctx, fact| {
        let module = module.now();
        Box::pin(async move {
            let movement = match fact.name {
                "movement.completed" | "movement.linked" => fact.id("movementId")?,
                // Whether money left the customer for nothing is asked there (`SUP-071`).
                "movement.failed" => {
                    return module.money_taken(ctx, fact.id("movementId")?).await.ok();
                }
                // No token after the alert age: the biller is asked through a dispute
                // (`SUP-072`).
                "payment.tokenMissing" => {
                    return module.token_missing(ctx, fact.id("movementId")?).await.ok();
                }
                "payment.tokenReady" => {
                    return module.token_ready(ctx, fact.id("movementId")?).await.ok();
                }
                _ => return Some(()),
            };
            // What a receiver no longer had is a case of its own (`MOV-043`).
            if fact.data.get("claim").is_some_and(|claim| !claim.is_null()) {
                let (original, claim) = (fact.id("parentId")?, fact.money("claim")?);
                let kept = module.receiver_owes(ctx, movement, original, claim);
                kept.await.ok()?;
            }
            module.movement_completed(ctx, movement).await.ok()
        })
    })
}

/// The movement of a transfer: it belongs to the check of its payee (`TRF-013`), and one that is
/// completed counts for the payee.
pub(crate) fn to_transfers<O: transfers::Outside + 'static>(
    module: Arc<Live<transfers::TransferModule<O>>>,
) -> Arc<dyn Inbox> {
    taker(transfers::Storage, move |ctx, fact| {
        let module = module.now();
        Box::pin(async move {
            match fact.moved() {
                Some((quote, movement, MovementNews::Completed)) => {
                    module.movement_completed(ctx, quote, movement).await.ok()
                }
                Some((quote, movement, MovementNews::Expired)) => {
                    module.movement_expired(ctx, quote, movement).await.ok()
                }
                // No money moves: what it was to pay is free again.
                Some((quote, movement, _)) => {
                    module.movement_failed(ctx, quote, movement).await.ok()
                }
                None => {
                    let began = [
                        "movement.pending",
                        "movement.held",
                        "movement.awaitingApproval",
                    ];
                    if !began.contains(&fact.name) || fact.data.get("quoteId").is_none() {
                        return Some(());
                    }
                    let (quote, movement) = (fact.id("quoteId")?, fact.id("movementId")?);
                    module.movement_created(ctx, quote, movement).await.ok()
                }
            }
        })
    })
}

/// The date of a moment where the customers of the institution live.
pub(crate) type Day = Arc<dyn Fn(Instant) -> Option<CalendarDate> + Send + Sync>;

/// What persons are told by the rules of the release (`MSG-001`). A text that cannot be made is
/// kept as withheld, and the event stays with its sender as one that failed (`MSG-005`).
pub(crate) fn to_messages(
    module: Arc<messages::MessageModule>,
    day: Day,
    sender: Arc<crate::personal::Parts>,
) -> Arc<dyn Inbox> {
    asking(messages::Storage, "message.Send", move |ctx, fact| {
        let (module, day, sender) = (module.clone(), day.clone(), sender.clone());
        Box::pin(async move {
            if fact.name == "consent.partRequested" {
                let (request, party) = (fact.word("requestId")?, fact.id("partyId")?);
                let kind = fact.word("type")?;
                return sender
                    .requested(ctx, "messages", &*module, kind, request, party)
                    .await;
            }
            if fact.name == "consent.privacyRequestFinished" {
                let (request, party) = (fact.word("requestId")?, fact.id("partyId")?);
                sender.forget(ctx, &*module, request, party).await?;
            }
            // Values and addresses of an erased person go, the proof stays (`MSG-051`).
            if fact.name == "consent.dataErased" {
                return module.erase_party(ctx, fact.id("partyId")?).await.ok();
            }
            let happening = crate::notices::happening(fact.news, &*day)?;
            module.take_event(ctx, &happening).await.ok()?;
            Some(())
        })
    })
}
