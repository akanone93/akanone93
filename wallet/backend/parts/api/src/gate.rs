// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What `api` decides about one call: refused, or passed to the part that acts.

use std::sync::{PoisonError, RwLock};
use std::time::Duration;

use kit_contract::{Assurance, Caller, Channel, Operation};
use kit_errors::GeneralError;
use kit_ids::Instant;
use kit_request::{Checker, EdgePart, Part, Received, Reply, WITHOUT_TOKEN};
use proofs::{Env, Word as _};

use crate::arrival::{Arrival, Config, Forward, Outer, Refused};
use crate::assertion::{self, Assertion, Request};
use crate::channel::{KeyService, Ring, TurnFault};
use crate::document::{KeyDocument, PublicEntry, Purpose, known_versions};
use crate::keyset::{KeySet, PublishedKeys};
use crate::pass::Peek;
use crate::protect::{Shown, demand, reachable};
use crate::sealed::{self, AnswerKey, Inner, METHOD};
use crate::shared::{Shared, Used};

/// How long the shared store may take before it counts as unavailable.
const PATIENCE: Duration = Duration::from_millis(500);
/// No refusal that must not be told apart leaves earlier, whatever is configured.
const REFUSAL_FLOOR: Duration = Duration::from_millis(100);
/// How old the last known level of a phone may be on the second address (`PLT-074`).
pub const LEVEL_KNOWN: Duration = Duration::from_hours(24);

/// The decisions of the part `api`.
pub struct Api<K, S> {
    config: Config,
    keys: KeySet<K>,
    outer: Outer<(), S>,
    ring: RwLock<Ring>,
}

/// What is known of a call before the checks of the operation.
struct Seen {
    inner: Inner,
    peek: Peek,
    device: Option<Assertion>,
    assertion: Option<String>,
    channel: Channel,
    second: bool,
    store_down: bool,
}

/// What the checked pass says.
struct Person {
    role: Caller,
    signed_in: bool,
    phone: Option<proofs::Hash>,
}

impl<K: PublishedKeys, S: Shared> Api<K, S> {
    /// An `api` without a channel key; [`Api::turn_keys`] makes the first one.
    pub fn new(config: Config, outer: Outer<K, S>) -> Self {
        let Outer {
            platform_keys,
            shared,
            token_keys,
            registers,
            operations,
            random,
        } = outer;
        Self {
            config,
            keys: KeySet::new(platform_keys),
            outer: Outer {
                platform_keys: (),
                shared,
                token_keys,
                registers,
                operations,
                random,
            },
            ring: RwLock::default(),
        }
    }

    /// Exchanges the channel keys as their times say.
    ///
    /// # Errors
    /// See [`TurnFault`].
    pub fn turn_keys(&self, service: &dyn KeyService, now: Instant) -> Result<(), TurnFault> {
        let mut ring = self.ring.write().unwrap_or_else(PoisonError::into_inner);
        ring.turn(service, now)
    }

    /// The key document to be signed by a root: the current channel key and the other public
    /// keys, under the next number.
    pub fn key_document(
        &self,
        service: &dyn KeyService,
        others: &[PublicEntry],
        now: Instant,
    ) -> Option<KeyDocument> {
        let ring = self.ring.read().unwrap_or_else(PoisonError::into_inner);
        let current = ring.current(now)?;
        let used = i64::try_from(crate::channel::USED.as_millis()).ok()?;
        let id = sealed::key_id(&current.public);
        let channel = PublicEntry {
            purpose: Purpose::Channel,
            id: crate::b64::encode(&id),
            public: current.public.clone(),
            end: current.created.checked_add(used)?,
        };
        let others = others.iter().filter(|k| k.purpose != Purpose::Channel);
        Some(KeyDocument {
            cell: self.config.setup.home.cell.to_string(),
            env: self.environment(),
            number: service.next_number()?,
            versions: known_versions(),
            methods: vec![METHOD.to_owned()],
            keys: core::iter::once(channel).chain(others.cloned()).collect(),
        })
    }

    fn environment(&self) -> Env {
        self.config.setup.home.env
    }

    /// Decides about one call.
    ///
    /// # Errors
    /// The refusal with what goes back.
    pub async fn decide(&self, arrival: Arrival<'_>, now: Instant) -> Result<Forward, Refused> {
        match arrival {
            Arrival::Gateway { assertion, request } => {
                self.sealed(Some((assertion, request)), request.body, now)
                    .await
            }
            Arrival::Second { body } => self.sealed(None, body, now).await,
            Arrival::Ussd { assertion, request } => self
                .direct(assertion, request, now)
                .await
                .map_err(|code| Refused {
                    code,
                    body: Vec::new(),
                }),
        }
    }

    /// The sealed answer to a forwarded call, from the reply of the part that acted.
    #[must_use]
    pub fn answer(&self, key: AnswerKey, reply: &Reply) -> Vec<u8> {
        let status = u8::from(reply.class.is_some());
        let sealed = key.seal(status, &reply.body);
        sealed.unwrap_or_else(|| sealed::refusal(self.outer.random.as_ref()))
    }

    async fn first_use(&self, kind: Used, id: &[u8], until: i64) -> Option<bool> {
        let asked = self.outer.shared.first_use(kind, id, until);
        tokio::time::timeout(PATIENCE, asked).await.ok()?
    }

    /// The assertion, whose ID counts once; and whether the store could not tell.
    async fn device(
        &self,
        token: &str,
        request: Request<'_>,
        now: Instant,
    ) -> Result<(Assertion, bool), GeneralError> {
        let platform = &self.config.platform;
        let found = assertion::check(&self.keys, platform, token, request, now).await?;
        let used = self.first_use(Used::Assertion, found.id.as_bytes(), found.until);
        match used.await {
            Some(false) => Err(GeneralError::NotAuthenticated),
            first => Ok((found, first.is_none())),
        }
    }

    fn open(&self, body: &[u8], now: Instant) -> Option<(Inner, AnswerKey)> {
        if body.len() > self.config.most {
            return None;
        }
        let parts = sealed::split(body)?;
        let ring = self.ring.read().unwrap_or_else(PoisonError::into_inner);
        let cell = self.config.setup.home.cell.to_string();
        let key = ring.find(parts.key_id, now);
        // An unknown or ended key costs the work of a key: the current one is tried in vain.
        if let Some(key) = key {
            return sealed::open(&key.private, parts, &cell);
        }
        if let Some(other) = ring.current(now) {
            drop(sealed::open(&other.private, parts, "no cell"));
        }
        None
    }

    async fn sealed(
        &self,
        gateway: Option<(&str, Request<'_>)>,
        body: &[u8],
        now: Instant,
    ) -> Result<Forward, Refused> {
        let floor = tokio::time::sleep(self.config.refusal_floor.max(REFUSAL_FLOOR));
        match self.opened(gateway, body, now).await {
            Ok((seen, answer)) => match self.admit(seen, now).await {
                Ok(mut forward) => {
                    forward.answer = Some(answer);
                    Ok(forward)
                }
                Err(code) => Err(self.told(answer, code)),
            },
            Err(code) => {
                floor.await;
                Err(Refused {
                    code,
                    body: sealed::refusal(self.outer.random.as_ref()),
                })
            }
        }
    }

    /// A refusal inside the seal.
    fn told(&self, answer: AnswerKey, code: GeneralError) -> Refused {
        use kit_errors::{Failure, Outward};
        let outward = Outward::refusal(&Failure::from(code), "");
        let reply = Reply {
            class: Some(outward.class()),
            body: outward.to_json().to_string().into_bytes(),
        };
        Refused {
            code,
            body: self.answer(answer, &reply),
        }
    }

    /// Everything whose refusal must not be told apart (`PLT-070`): assertion, opening and the
    /// first use of the nonce.
    async fn opened(
        &self,
        gateway: Option<(&str, Request<'_>)>,
        body: &[u8],
        now: Instant,
    ) -> Result<(Seen, AnswerKey), GeneralError> {
        let refused = GeneralError::NotAuthenticated;
        let device = match gateway {
            Some((token, request)) => Some(self.device(token, request, now).await?),
            None => None,
        };
        let (inner, answer) = self.open(body, now).ok_or(refused)?;
        let assertion = gateway.map(|(token, _)| token.to_owned());
        let seen = self
            .noted(inner, device, assertion, Channel::App, now)
            .await?;
        Ok((seen, answer))
    }

    /// Reads the pass and notes its nonce.
    async fn noted(
        &self,
        inner: Inner,
        device: Option<(Assertion, bool)>,
        assertion: Option<String>,
        channel: Channel,
        now: Instant,
    ) -> Result<Seen, GeneralError> {
        let refused = GeneralError::NotAuthenticated;
        let peek = Peek::read(&inner.pass).ok_or(refused)?;
        if !peek.fresh(now, self.config.setup.tolerance) {
            return Err(refused);
        }
        let used = self.first_use(Used::Pass, &peek.nonce, peek.until()).await;
        if used == Some(false) {
            return Err(refused);
        }
        let down = used.is_none() || device.as_ref().is_some_and(|(_, down)| *down);
        // A sealed call that may be a replay is not answered under its key: the second answer
        // would use the same key and nonce.
        if down && channel == Channel::App {
            return Err(GeneralError::DependencyUnavailable { after: PATIENCE });
        }
        Ok(Seen {
            second: device.is_none(),
            device: device.map(|(device, _)| device),
            store_down: down,
            assertion,
            channel,
            inner,
            peek,
        })
    }

    async fn direct(
        &self,
        token: &str,
        request: Request<'_>,
        now: Instant,
    ) -> Result<Forward, GeneralError> {
        if request.body.len() > self.config.most {
            return Err(GeneralError::InvalidRequest { field: "body" });
        }
        let device = self.device(token, request, now).await?;
        let inner = Inner::read(request.body).ok_or(GeneralError::NotAuthenticated)?;
        let assertion = Some(token.to_owned());
        let seen = self
            .noted(inner, Some(device), assertion, Channel::Ussd, now)
            .await?;
        self.admit(seen, now).await
    }

    fn operation(&self, name: &str) -> Result<&'static Operation, GeneralError> {
        let named = |operation: &&&Operation| operation.full_name == name;
        let found = self.outer.operations.iter().find(named);
        let operation = found.copied().ok_or(GeneralError::NotFound)?;
        if reachable(operation) {
            Ok(operation)
        } else {
            Err(GeneralError::NotAllowed)
        }
    }

    /// Checks the pass as the part that acts will check it again.
    fn person(
        &self,
        seen: &Seen,
        operation: &'static Operation,
        now: Instant,
    ) -> Result<Option<Person>, GeneralError> {
        let refused = GeneralError::NotAuthenticated;
        if proofs::Hash::of(&seen.inner.content) != seen.peek.content {
            return Err(refused);
        }
        // Only the block of the own access takes a pass of a phone key without a token.
        if !seen.peek.token && operation.full_name != WITHOUT_TOKEN {
            return Ok(None);
        }
        let mut setup = self.config.setup.clone();
        setup.home.part = Part::Edge(EdgePart::Api);
        let keys = (self.outer.token_keys)().ok_or(refused)?;
        let checker = Checker {
            setup: &setup,
            keys: &keys,
            registers: self.outer.registers.as_ref(),
        };
        let passed = checker.check(
            &Received {
                pass: &seen.inner.pass,
                operation,
                content: &seen.inner.content,
                edge: Some(seen.channel),
                assertion: seen.assertion.as_deref(),
            },
            now,
        )?;
        let principal = passed.person([], now)?;
        let phone = principal.phone_key().or_else(|| principal.blocking_key());
        Ok(Some(Person {
            role: passed.role(),
            signed_in: principal.party().is_some(),
            phone: phone.and_then(phone_hash),
        }))
    }

    /// The level that counts, and for how the call came.
    async fn level(
        &self,
        seen: &Seen,
        phone: Option<&proofs::Hash>,
        now: Instant,
    ) -> Option<Assurance> {
        if let Some(device) = &seen.device {
            return Some(device.level);
        }
        let known = self.outer.shared.last_level(phone?);
        let (level, at) = tokio::time::timeout(PATIENCE, known).await.ok()??;
        let age = now.unix_millis().checked_sub(at)?;
        (u128::try_from(age).ok()? < LEVEL_KNOWN.as_millis()).then_some(level)
    }

    async fn admit(&self, seen: Seen, now: Instant) -> Result<Forward, GeneralError> {
        let operation = self.operation(&seen.peek.operation)?;
        let ussd = seen.channel == Channel::Ussd;
        if ussd && !self.config.ussd.iter().any(|n| n == operation.full_name) {
            return Err(GeneralError::NotAllowed);
        }
        let person = self.person(&seen, operation, now)?;
        let phone = person.as_ref().and_then(|p| p.phone.as_ref());
        // The level is kept as soon as the pass is checked, also when the call is refused: a
        // lower one has to count.
        if let (Some(device), Channel::App, Some(phone)) = (&seen.device, seen.channel, phone) {
            let at = now.unix_millis();
            let kept = self.outer.shared.keep_level(phone, device.level, at);
            drop(tokio::time::timeout(PATIENCE, kept).await);
        }
        // On the second address a phone that nobody knows is refused, signed in or not.
        let level = self.level(&seen, phone, now).await;
        let shown = Shown {
            role: person.as_ref().map(|p| p.role),
            signed_in: person.as_ref().is_some_and(|p| p.signed_in),
            level,
            content: &seen.inner.content,
        };
        demand(operation, &shown, self.config.floor)?;
        let level = level.ok_or(GeneralError::AssuranceTooLow)?;
        if seen.store_down && operation.changes() {
            return Err(GeneralError::DependencyUnavailable { after: PATIENCE });
        }
        let counted = phone.map(|phone| crate::b64::encode(phone.as_bytes()));
        Ok(Forward {
            operation,
            role: shown.role,
            phone: counted,
            signed_in: shown.signed_in,
            inner: seen.inner,
            level,
            device: seen.device.map(|device| device.device),
            channel: seen.channel,
            reduced_caps: seen.second,
            assertion: seen.assertion,
            answer: None,
        })
    }
}

/// The thumbprint of the principal's phone key, as the store is asked with it.
fn phone_hash(hash: &kit_contract::Hash) -> Option<proofs::Hash> {
    let text = hash.as_str();
    let mut bytes = [0_u8; 32];
    for (place, byte) in bytes.iter_mut().enumerate() {
        let start = place.checked_mul(2)?;
        let pair = text.get(start..start.checked_add(2)?)?;
        *byte = u8::from_str_radix(pair, 16).ok()?;
    }
    proofs::Hash::read(&crate::b64::encode(&bytes)).ok()
}
