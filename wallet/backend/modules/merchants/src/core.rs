// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What every operation shares. The rules stand in functions of the database, which run in the
//! transaction of the change; this file asks who it is, hands both on and publishes what they say.

use kit_contract::{Admitted, Caller, Declared, Evidence, Wire};
use kit_db::{Cause, Context, Tx};
use kit_errors::GeneralError;
use kit_flow::{Boundary, Moment};
use kit_ids::{
    Clock, MerchantId, MovementId, PartyId, PaymentLinkId, QrCodeId, Random, ShopId, ShortNumber,
    TillId,
};
use serde_json::{Map, Value, json};

use crate::fault::{DAMAGED, Fault, NOT_FOUND};
use crate::once::Once;
use crate::queries::{Change, Facts, Reading, ShopKeys, Told};
use crate::{MerchantEvent, MerchantModule, Outside, Values, codes};

kit_events::published!(MerchantEvent: source = "merchants", module = crate::Storage, subscribers = [
    "messages" => [
        "merchant.registered.v1",
        "merchant.statusChanged.v1",
        "merchant.paymentReceived.v1",
        "merchant.refundMade.v1",
    ],
]);

/// How often a new number is drawn while the first one is taken.
const DRAWS: usize = 8;
/// The digits of a till number.
const NUMBER: usize = 8;

/// Reads an ID that the database holds.
pub(crate) fn read_id<T: core::str::FromStr>(text: &str) -> Result<T, Fault> {
    text.parse().map_err(|_| DAMAGED)
}

/// Reads what the database has written as the interface does.
pub(crate) fn read<A: Wire>(value: Value) -> Result<A, Fault> {
    A::accept(value).map_err(|_| DAMAGED)
}

pub(crate) fn text<'a>(value: &'a Value, name: &str) -> Result<&'a str, Fault> {
    value.get(name).and_then(Value::as_str).ok_or(DAMAGED)
}

pub(crate) fn number(value: &Value, name: &str) -> Result<i64, Fault> {
    value.get(name).and_then(Value::as_i64).ok_or(DAMAGED)
}

pub(crate) fn parse(text: &str) -> Result<Value, Fault> {
    serde_json::from_str(text).map_err(|_| DAMAGED)
}

/// A UUID as the database takes it.
pub(crate) fn row(uuid: &str) -> Result<kit_db::RowId, Fault> {
    let digits: String = uuid.chars().filter(|c| *c != '-').collect();
    let number = u128::from_str_radix(&digits, 16).map_err(|_| DAMAGED)?;
    Ok(kit_db::RowId::new(number.to_be_bytes()))
}

/// Who asks, as the functions of the database know it.
pub(crate) struct Who {
    pub(crate) json: Value,
    pub(crate) person: Option<PartyId>,
}

/// One call of a function of the database.
#[derive(Clone, Copy)]
pub(crate) struct Work<'a> {
    pub(crate) name: &'static str,
    pub(crate) who: &'a Value,
    pub(crate) request: &'a Value,
    pub(crate) given: &'a Value,
}

/// Runs a change and publishes what it says. Nothing: there was nothing to do.
pub(crate) async fn run(tx: &mut Tx<'_>, work: Work<'_>) -> Result<Option<Value>, Fault> {
    let (who, request) = (work.who.to_string(), work.request.to_string());
    let given = work.given.to_string();
    let params = (work.name, &*who, &*request, &*given);
    let (answer, events) = tx.optional::<Change>(params).await?.ok_or(DAMAGED)?;
    let events = events.map_or(Ok(Value::Null), |events| parse(&events))?;
    for event in events.as_array().into_iter().flatten() {
        publish(tx, event).await?;
    }
    answer.map(|answer| parse(&answer)).transpose()
}

async fn publish(tx: &mut Tx<'_>, event: &Value) -> Result<(), Fault> {
    let mut data = event.get("data").cloned().ok_or(DAMAGED)?;
    let told = (
        text(&data, "merchantId")?,
        data.get("tillId").and_then(Value::as_str),
    );
    let told = tx.all::<Told>(told).await?;
    let told: Vec<String> = told.into_iter().map(|(party,)| party).collect();
    data.as_object_mut()
        .ok_or(DAMAGED)?
        .insert("partyIds".to_owned(), json!(told));
    let event = match text(event, "type")? {
        "registered" => MerchantEvent::Registered(read(data)?),
        "statusChanged" => MerchantEvent::StatusChanged(read(data)?),
        "paymentReceived" => MerchantEvent::PaymentReceived(read(data)?),
        "refundMade" => MerchantEvent::RefundMade(read(data)?),
        _ => return Err(DAMAGED),
    };
    let subject = match &event {
        MerchantEvent::Registered(e) => e.merchant_id,
        MerchantEvent::StatusChanged(e) => e.merchant_id,
        MerchantEvent::PaymentReceived(e) => e.merchant_id,
        MerchantEvent::RefundMade(e) => e.merchant_id,
    };
    kit_events::write(tx, &subject.to_string(), &event).await?;
    Ok(())
}

/// The rights of persons that open an operation. One without any is closed to them (MER-016).
fn rights<O: Declared>() -> Result<Vec<&'static str>, Fault> {
    let named = O::OPERATION.permissions.iter();
    let rights: Vec<&str> = named.filter(|n| n.starts_with("shop.")).copied().collect();
    if rights.is_empty() {
        return Err(GeneralError::NotAllowed.into());
    }
    Ok(rights)
}

impl<O: Outside> MerchantModule<O> {
    /// The settings now.
    pub(crate) async fn values(&self) -> Result<Values, Fault> {
        Ok(self.outside.values().await?)
    }

    /// Tests stop the program here: before something is asked of another module that acts on it.
    pub(crate) fn sending(&self, cause: &'static str) {
        self.boundaries
            .step_boundary(Boundary::new(cause, "send", Moment::BeforeSending));
    }

    pub(crate) fn at(&self) -> String {
        self.clock.now().to_string()
    }

    /// The module itself, on news of others and in its own work.
    pub(crate) fn itself(&self) -> Value {
        json!({"at": self.at(), "staff": []})
    }

    /// Who asks. A person holds the right in `parties` and, as the function that follows checks,
    /// here (MER-012); a member of the staff never changes a record of his own.
    pub(crate) async fn who<D: Declared>(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<D>,
        request: &Value,
    ) -> Result<Who, Fault> {
        let principal = admitted.principal();
        let merchant = request.get("merchantId").and_then(Value::as_str);
        if let Evidence::Staff(signed) = principal.evidence() {
            let all: Vec<_> = core::iter::once(signed.staff())
                .chain(signed.second())
                .collect();
            if let (true, Some(merchant)) = (D::OPERATION.changes(), merchant) {
                let party = read_id(text(&self.facts(ctx, merchant).await?, "partyId")?)?;
                for one in &all {
                    if self.outside.own_record(*one, party).await? {
                        return Err(GeneralError::NotAllowed.into());
                    }
                }
            }
            let all: Vec<String> = all.iter().map(ToString::to_string).collect();
            let json = json!({"at": self.at(), "staff": all});
            return Ok(Who { json, person: None });
        }
        let person = principal.party().ok_or(GeneralError::NotAllowed)?;
        let named = rights::<D>()?;
        let place = request.get("shopId").and_then(Value::as_str).or(merchant);
        // Whoever signed in for one merchant does not reach another one.
        let whom = principal.acting_for().map(|acting| acting.whom().as_str());
        let elsewhere = whom.is_some_and(|whom| whom.starts_with("mer_") && merchant != Some(whom));
        if elsewhere && merchant.is_some() {
            return Err(NOT_FOUND);
        }
        if let Some(place) = place {
            let mut held = false;
            for right in &named {
                held = held || self.outside.has_right(person, place, right).await?;
            }
            if !held {
                return Err(NOT_FOUND);
            }
        }
        let named: Vec<_> = named
            .iter()
            .filter_map(|n| n.strip_prefix("shop."))
            .collect();
        let json = json!({"at": self.at(), "person": person.to_string(), "rights": named});
        Ok(Who {
            json,
            person: Some(person),
        })
    }

    /// The shop behind a signed call: the edge has built the caller from `partner_call`.
    pub(crate) async fn shop_of<D: Declared>(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<D>,
    ) -> Result<Value, Fault> {
        let principal = admitted.principal();
        let acting = principal.acting_for().ok_or(GeneralError::NotAllowed)?;
        let shop = acting.whom().as_str();
        if principal.caller() != Caller::Partner || !shop.starts_with("sto_") {
            return Err(GeneralError::NotAllowed.into());
        }
        let keys = ctx
            .read_boxed(|tx| {
                Box::pin(async move { Ok::<_, Fault>(tx.all::<ShopKeys>((shop,)).await?) })
            })
            .await?;
        let mut keys = keys.into_iter().map(|(key,)| key);
        let key = keys.find(|key| acting.holds(&format!("key:{key}")));
        let key = key.ok_or(crate::MerchantError::PartnerRequestRefused)?;
        Ok(json!({"at": self.at(), "shop": shop, "key": key}))
    }

    /// What the module knows of a merchant, by the ID of it or of one of its shops.
    pub(crate) async fn facts(&self, ctx: &mut Context, merchant: &str) -> Result<Value, Fault> {
        let found = ctx
            .read_boxed(|tx| {
                Box::pin(async move { Ok::<_, Fault>(tx.optional::<Facts>((merchant,)).await?) })
            })
            .await?;
        parse(&found.and_then(|(facts,)| facts).ok_or(NOT_FOUND)?)
    }

    /// New IDs for whatever a change creates.
    fn ids(&self) -> Result<Value, Fault> {
        let (clock, random): (&dyn Clock, &dyn Random) = (&*self.clock, &*self.random);
        let number = ShortNumber::new(random, NUMBER).map_err(|_| DAMAGED)?;
        Ok(json!({
            "merchant": MerchantId::new(clock, random).to_string(),
            "shop": ShopId::new(clock, random).to_string(),
            "till": TillId::new(clock, random).to_string(),
            "code": QrCodeId::new(clock, random).to_string(),
            "link": PaymentLinkId::new(clock, random).to_string(),
            "movement": MovementId::new(clock, random).to_string(),
            "number": number.digits(),
        }))
    }

    /// One change of a caller, once for each key.
    pub(crate) async fn change<D, A>(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<D>,
        request: &D::Request,
        change: &'static str,
        given: Value,
    ) -> Result<A, Fault>
    where
        D: Declared,
        A: Wire + Send + Sync,
    {
        let once = Once::of(admitted, request)?;
        if let Some(first) = once.known(ctx).await? {
            return Ok(first);
        }
        let request = request.write();
        let who = self.who(ctx, admitted, &request).await?;
        self.commit::<D, A>(ctx, &once, change, (&who.json, &request, given))
            .await
    }

    /// The transaction of a change: the first answer again, or the work and its answer together.
    pub(crate) async fn commit<D, A>(
        &self,
        ctx: &mut Context,
        once: &Once,
        change: &'static str,
        (who, request, given): (&Value, &Value, Value),
    ) -> Result<A, Fault>
    where
        D: Declared,
        A: Wire + Send + Sync,
    {
        let values = &self.values().await?;
        let mut given = match given {
            Value::Object(given) => given,
            _ => Map::new(),
        };
        for _ in 0..DRAWS {
            given.insert("ids".to_owned(), self.ids()?);
            let given = &Value::Object(given.clone());
            let work = Work {
                name: change,
                who,
                request,
                given,
            };
            let name = D::OPERATION.full_name;
            self.boundaries
                .step_boundary(Boundary::new(name, "store", Moment::BeforeChange));
            let done = ctx
                .transaction_boxed(Cause::operation(name), |tx| {
                    Box::pin(async move {
                        if let Some(first) = once.take(tx).await? {
                            return Ok(first);
                        }
                        let mut answer = run(tx, work).await?.ok_or(DAMAGED)?;
                        codes::fill(tx, values, &mut answer).await?;
                        let answer: A = read(answer)?;
                        once.keep(tx, &answer).await?;
                        Ok(answer)
                    })
                })
                .await;
            match done {
                Err(Fault::Taken) => {}
                done => return done,
            }
        }
        Err(Fault::Taken)
    }

    /// A change without a key of a caller: news, own work, or one step of a longer operation. Each
    /// function that is run here does nothing when it is run again.
    pub(crate) async fn note(
        &self,
        ctx: &mut Context,
        cause: &'static str,
        work: Work<'_>,
    ) -> Result<Option<Value>, Fault> {
        self.boundaries
            .step_boundary(Boundary::new(cause, work.name, Moment::BeforeChange));
        ctx.transaction_boxed(Cause::operation(cause), |tx| Box::pin(run(tx, work)))
            .await
    }

    /// One reading by a caller.
    pub(crate) async fn reading<D: Declared>(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<D>,
        request: &D::Request,
        name: &'static str,
        given: Value,
    ) -> Result<Value, Fault> {
        let request = request.write();
        let who = self.who(ctx, admitted, &request).await?;
        self.read_as(ctx, name, (&who.json, &request, &given)).await
    }

    pub(crate) async fn read_as(
        &self,
        ctx: &mut Context,
        name: &'static str,
        (who, request, given): (&Value, &Value, &Value),
    ) -> Result<Value, Fault> {
        let (who, request, given) = (who.to_string(), request.to_string(), given.to_string());
        let params = (name, &*who, &*request, &*given);
        let found = ctx
            .read_boxed(|tx| {
                Box::pin(async move { Ok::<_, Fault>(tx.optional::<Reading>(params).await?) })
            })
            .await?;
        parse(&found.and_then(|(answer,)| answer).ok_or(DAMAGED)?)
    }
}

/// The one purpose for which this module reads protected text: to store it, or to show the address
/// of a link to the shop that asked for it.
pub(crate) struct Use;

impl kit_class::Purpose for Use {
    fn name(&self) -> &'static str {
        "merchant_link"
    }
}
