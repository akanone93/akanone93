// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Events between programs (events.md §2, `ARC-076`, `ARC-106`). A program delivers the events of
//! its module from its outbox; the receiver takes one only from the program that holds the
//! module that defines its type, as the certificate says, and only where the documents name it
//! as a receiver.

use std::net::SocketAddr;
use std::pin::Pin;
use std::sync::Arc;
use std::time::{Duration, Instant as Started};

use kit_contract::Module;
use kit_db::{Context, Database, Digest, Reason, Trace};
use kit_events::{
    Definer, Delivering, Delivery, Dispatcher, Envelope, News, Published, Sender, Settings,
    Subscriber, Undelivered,
};
use kit_ids::{Instant, SystemClock};
use kit_request::{Home, Part, Peer};

use crate::alerts::Alerts;
use crate::client::{self, Answer, CallFault, Request, Target};
use crate::inside::Inside;
use crate::tls::{CertificateSource, Time};

/// The service of a program that takes events, and its one operation.
pub const SERVICE: &str = "wallet.v1.EventService";
/// The path of that operation.
pub(crate) const PATH: &str = "wallet.v1.EventService/Deliver";
/// The path of the operation that says up to which time a receiver has every event.
pub(crate) const UP_TO: &str = "wallet.v1.EventService/DeliveredUpTo";
/// The receivers that have to know it, and how often they hear it: a report says how old its
/// data is (`RPT-005`).
const WAITING: [Module; 1] = [Module::Reporting];
const TELL: Duration = Duration::from_mins(1);
/// The longest that a receiver may take, less than a dispatcher waits.
const TIME: Duration = Duration::from_secs(8);
/// The pause after a look that found nothing; an event arrives within 1 s (`ARC-072`).
const PAUSE: Duration = Duration::from_millis(200);
/// The pause while the database does not answer.
const BROKEN: Duration = Duration::from_secs(2);
/// How often events are removed whose time is over.
const FORGET: Duration = Duration::from_hours(1);

const NOT_TAKEN: Reason = Reason::new("not_taken");
const NOT_REACHED: Reason = Reason::new("not_reached");

/// The work of a receiver on one event; false brings the event again.
pub type Taking<'a> = Pin<Box<dyn Future<Output = bool> + Send + 'a>>;

/// A module that takes events. It notes each in its inbox with [`kit_events::receive`], in the
/// transaction of its own change.
pub trait Inbox: Send + Sync {
    /// Takes the event over. A type that it does not know is taken and passed.
    fn take<'a>(&'a self, ctx: &'a mut Context, news: &'a News) -> Taking<'a>;

    /// Hears that every event of this module up to this time has been delivered.
    fn complete<'a>(&'a self, _: &'a mut Context, _: Module, _: Instant) -> Taking<'a> {
        Box::pin(std::future::ready(true))
    }
}

/// What `DeliveredUpTo` says: the module that sends, and the time.
fn up_to(body: &[u8]) -> Option<(Module, Instant)> {
    let said: serde_json::Value = serde_json::from_slice(body).ok()?;
    let word = |key: &str| said.get(key).and_then(serde_json::Value::as_str);
    let from = Module::named(word("module")?)?;
    Some((from, Instant::parse(word("upTo")?).ok()?))
}

/// What a program needs to take events: the module that takes them, and its database.
pub struct Intake {
    module: Module,
    inbox: Arc<dyn Inbox>,
    database: Database,
}

impl Intake {
    /// The intake of this module.
    #[must_use]
    pub fn new(module: Module, database: Database, inbox: Arc<dyn Inbox>) -> Self {
        Self {
            module,
            inbox,
            database,
        }
    }

    /// What the peer says about its events, if it holds the module and this one believes it.
    pub(crate) fn heard(&self, peer: &Peer, body: &[u8]) -> Option<(Module, Instant)> {
        let (from, at) = up_to(body)?;
        let mut senders = kit_request::senders_to(self.module);
        let known = senders.any(|module| module == from) && peer.part().hosts(from);
        known.then_some((from, at))
    }

    /// Hands it to the module.
    pub(crate) async fn complete(
        &self,
        (from, at): (Module, Instant),
        (trace, hash): (Trace, [u8; 32]),
        time: Duration,
    ) -> bool {
        let Some(mut ctx) = self.context(trace, hash, time) else {
            return false;
        };
        self.inbox.complete(&mut ctx, from, at).await
    }

    fn context(&self, trace: Trace, hash: [u8; 32], time: Duration) -> Option<Context> {
        let request = kit_db::Request {
            trace,
            hash: Digest::new(hash),
            principal: kit_db::Principal::parse(self.module.package()).ok()?,
        };
        let deadline = kit_db::Deadline::after(time.min(TIME));
        Some(Context::new(&self.database, deadline, request))
    }

    /// The event of this body, if the program of the peer may send it to this module.
    pub(crate) fn read(&self, peer: &Peer, body: &[u8]) -> Option<News> {
        let envelope = Envelope::read(body).ok()?;
        let senders = kit_request::senders_to(self.module);
        let modules: Vec<Definer<'_>> = senders
            .filter(|module| peer.part().hosts(*module))
            .map(|module| Definer {
                module: module.name(),
                schema: module.package(),
            })
            .collect();
        Sender::new(peer.cell(), &modules).accept(envelope).ok()
    }

    /// Hands the event to the module, under the trace of the change that it tells.
    pub(crate) async fn take(&self, news: &News, hash: [u8; 32], time: Duration) -> bool {
        let Some(mut ctx) = self.context(news.envelope().trace(), hash, time) else {
            return false;
        };
        self.inbox.take(&mut ctx, news).await
    }
}

/// The way of events to the program of one receiver.
pub(crate) struct Courier {
    pub(crate) source: Arc<dyn CertificateSource>,
    pub(crate) home: Home,
    pub(crate) target: Target,
    pub(crate) time: Time,
    /// The way to a receiver in the same program, which needs no address.
    within: Option<Inside>,
}

impl Courier {
    /// The way to this module; nothing for a module without a program.
    pub(crate) fn new(
        source: Arc<dyn CertificateSource>,
        home: Home,
        (to, address): (Module, SocketAddr),
        (within, time): (Option<Inside>, Time),
    ) -> Option<Self> {
        let target = Target {
            part: Part::home(to)?,
            address,
            service: SERVICE,
            boundaries: kit_flow::Boundaries::default(),
        };
        Some(Self {
            source,
            home,
            target,
            time,
            within,
        })
    }

    async fn send(&self, operation: &str, body: &str) -> Result<Answer, CallFault> {
        let request = Request {
            operation,
            module: None,
            purpose: "",
            body: body.as_bytes(),
            time: TIME,
            headers: &[],
        };
        if let Some(within) = &self.within {
            return client::call_inside(within, &self.target, request).await;
        }
        let (source, time) = (self.source.clone(), self.time.clone());
        client::call(source, self.home, &self.target, request, time).await
    }

    /// Says up to which time everything has arrived. Without an answer it is said again with
    /// the next round; until then the receiver calls its data old.
    async fn tell(&self, from: &str, at: Instant) {
        let said = serde_json::json!({"module": from, "upTo": at.to_string()});
        drop(self.send("DeliveredUpTo", &said.to_string()).await);
    }
}

impl Subscriber for Courier {
    fn deliver<'a>(&'a self, _: &'a mut Context, envelope: &'a Envelope) -> Delivering<'a> {
        Box::pin(async move {
            match self.send("Deliver", &envelope.to_json()).await {
                Ok(answer) if answer.status == 200 => Ok(()),
                Ok(_) => Err(Undelivered(NOT_TAKEN)),
                // An event that arrived all the same is noted there and changes nothing twice.
                Err(_) => Err(Undelivered(NOT_REACHED)),
            }
        })
    }
}

/// The moment from which a span is counted.
#[expect(
    clippy::disallowed_methods,
    reason = "how long something takes, never a time that is kept"
)]
fn passed() -> Started {
    Started::now()
}

/// Delivers the events of one module for as long as the program runs. One that no attempt
/// brought over stands in the list of failed deliveries, and staff is alerted.
pub(crate) async fn deliver<E: Published>(
    database: Database,
    home: Home,
    settings: Settings,
    couriers: Vec<(&'static str, Courier)>,
    alerts: Alerts,
) {
    let subscribers: Vec<(&'static str, &dyn Subscriber)> = couriers
        .iter()
        .map(|(name, courier)| -> (_, &dyn Subscriber) { (*name, courier) })
        .collect();
    let clock = SystemClock;
    let dispatcher = Dispatcher::<E>::new(&database, &clock, home.cell, settings, &subscribers);
    let mut forgotten: Option<Started> = None;
    let mut told: Option<Started> = None;
    let waiting: Vec<_> = couriers
        .iter()
        .filter(|(name, _)| WAITING.iter().any(|module| module.name() == *name))
        .collect();
    let nobody = E::SUBSCRIPTIONS.is_empty();
    loop {
        if forgotten.is_none_or(|last| passed().duration_since(last) >= FORGET) {
            // What is not removed now is removed in an hour.
            drop(dispatcher.forget_past().await);
            forgotten = Some(passed());
        }
        if nobody {
            tokio::time::sleep(FORGET).await;
            continue;
        }
        if told.is_none_or(|last| passed().duration_since(last) >= TELL) {
            for (name, courier) in &waiting {
                if let Ok(at) = dispatcher.delivered_up_to(name).await {
                    courier.tell(E::SOURCE, at).await;
                }
            }
            told = Some(passed());
        }
        match dispatcher.deliver_next().await {
            Ok(Some(Delivery::Done(_) | Delivery::Again { .. } | Delivery::Lost)) => {}
            Ok(Some(Delivery::Failed { .. })) => alerts.raise("events.notDelivered"),
            Ok(None) => tokio::time::sleep(PAUSE).await,
            Err(_) => tokio::time::sleep(BROKEN).await,
        }
    }
}
