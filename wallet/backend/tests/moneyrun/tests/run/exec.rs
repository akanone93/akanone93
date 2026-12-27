// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Carries one step out against the engine and writes down what was asked and answered.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use aws_lc_rs::digest::{SHA256, digest};
use kit_contract::registry::code as registered;
use kit_contract::{
    Admitted, Approved, Assurance, Call, Caller, Channel, Declared, Device, EntityRef, Hash,
    Principal, Session, Strength, UuidText,
};
use kit_db::Cause;
use kit_ids::{ApprovalId, CellId, Clock, Instant, MovementId};
use moneymodel::{Answer, Op, Record, Side, Who};
use movement::{
    DecideApprovalRequest, Engine, Fault, Movement, MovementAmountMode, MovementDecision,
    MovementEndpoint, MovementEndpointKind, MovementQuote, MovementSecondPerson, MovementState,
    MovementWaiting, QuoteRequest, SubmitRequest, op,
};
use pricing_limits::PricingFault;
use wallets::{Restriction, WalletRestrictionSide, WalletRestrictionSource};

use crate::generate::Step;
use crate::world::{CELL, World, code, money, uuid};

#[derive(Clone)]
struct Quoted {
    id: u32,
    from: usize,
    second: bool,
    quote: MovementQuote,
}

#[derive(Clone, Copy)]
struct Sent {
    key: u32,
    quote: u32,
}

#[derive(Default)]
struct Book {
    quotes: Vec<Quoted>,
    sent: Vec<Sent>,
    /// Movements by the key that made them.
    movements: BTreeMap<u32, MovementId>,
    keys: BTreeMap<MovementId, u32>,
    blocked: BTreeMap<usize, UuidText>,
}

pub(crate) struct Exec {
    pub(crate) world: World,
    book: Mutex<Book>,
    tick: AtomicU64,
    /// Changes of the surroundings run alone; everything else runs beside each other.
    around: tokio::sync::RwLock<()>,
    pub(crate) records: Mutex<Vec<Record>>,
}

fn pick<T: Clone>(all: &[T], number: u64) -> Option<T> {
    let len = all.len() as u64;
    if len == 0 {
        return None;
    }
    // Mostly one of the newest, now and then any.
    let back = if number % 8 == 0 {
        (number / 8) % len
    } else {
        (number / 8) % len.min(6)
    };
    Some(all[(len - 1 - back) as usize].clone())
}

fn state(state: MovementState) -> &'static str {
    match state {
        MovementState::Received => "received",
        MovementState::Checking => "checking",
        MovementState::AwaitingApproval => "awaiting_approval",
        MovementState::Held => "held",
        MovementState::Authorised => "authorised",
        MovementState::Dispatched => "dispatched",
        MovementState::Pending => "pending",
        MovementState::Completed => "completed",
        MovementState::Refused => "refused",
        MovementState::Failed => "failed",
        MovementState::Cancelled => "cancelled",
        MovementState::Expired => "expired",
    }
}

fn wallet_refusal(fault: &wallets::Fault) -> Option<Answer> {
    let code = match fault {
        wallets::Fault::Refused(e) => registered(e),
        wallets::Fault::General(e) => registered(e),
        wallets::Fault::Ledger(ledger::Fault::Refused(e)) => registered(e),
        _ => return None,
    };
    Some(Answer::Refused(code.to_string()))
}

fn refusal(fault: &Fault) -> Answer {
    let code = match fault {
        Fault::Refused(e) => registered(e),
        Fault::General(e) => registered(e),
        Fault::Pricing(PricingFault::Refused(e)) => registered(e),
        Fault::Wallet(e) => {
            return wallet_refusal(e).unwrap_or_else(|| Answer::Broken(format!("{fault:?}")));
        }
        _ => return Answer::Broken(format!("{fault:?}")),
    };
    Answer::Refused(code.to_string())
}

impl Exec {
    pub(crate) fn new(world: World) -> Self {
        Self {
            world,
            book: Mutex::default(),
            tick: AtomicU64::new(0),
            around: tokio::sync::RwLock::new(()),
            records: Mutex::default(),
        }
    }

    fn book(&self) -> std::sync::MutexGuard<'_, Book> {
        self.book.lock().unwrap()
    }

    fn tick(&self) -> u64 {
        self.tick.fetch_add(1, Ordering::SeqCst)
    }

    fn record(&self, began: u64, op: Op, answer: Answer) {
        let ended = self.tick();
        self.records.lock().unwrap().push(Record {
            op,
            answer,
            began,
            ended,
        });
    }

    fn admitted<O: Declared>(
        &self,
        person: usize,
        approval: Option<(&Hash, &str)>,
        key: u32,
    ) -> Admitted<O> {
        let who = &self.world.persons[person];
        #[expect(clippy::disallowed_methods, reason = "the test is the request layer")]
        let session = Session::proven(
            who.session,
            who.party,
            Hash::parse(&"ab".repeat(32)).unwrap(),
        );
        let approved = approval.map(|(content, act)| {
            let id = ApprovalId::new(&*self.world.clock, &*self.world.random);
            #[expect(clippy::disallowed_methods, reason = "the test is the request layer")]
            let approved = Approved::proven(id, Strength::Approve, code(act), content.clone());
            approved
        });
        let cell = CellId::parse(CELL).unwrap();
        let principal = Principal::person(cell, Channel::App, Caller::Customer, session, approved)
            .unwrap()
            .on_device(Device {
                id: who.device,
                assurance: Assurance::Al3,
            });
        let deadline = Instant::parse("2030-01-01T00:00:00.000Z").unwrap();
        Admitted::check(&Call::new(principal, deadline).with_key(uuid(key))).unwrap()
    }

    /// The hash and act of the content of a quote, computed here and not by the engine.
    fn seen(quote: &MovementQuote, wrong: bool) -> (Hash, String) {
        let content = quote.content.as_ref().unwrap();
        let mut text = crate::canonical::canonical(quote);
        if wrong {
            text.push(' ');
        }
        let hash = digest(&SHA256, text.as_bytes());
        let hex: String = hash.as_ref().iter().map(|b| format!("{b:02x}")).collect();
        (Hash::parse(&hex).unwrap(), content.act.as_str().to_owned())
    }

    fn moved(&self, movement: &Movement, key: u32) -> Answer {
        let mut book = self.book();
        let key = *book.keys.entry(movement.movement_id).or_insert(key);
        book.movements.insert(key, movement.movement_id);
        Answer::Moved {
            movement: key,
            state: state(movement.state),
            reason: movement.reason.as_ref().map(ToString::to_string),
        }
    }

    pub(crate) async fn run(&self, step: &Step) {
        match *step {
            Step::Rules { .. } | Step::Clock { .. } | Step::Screen { .. } | Step::Block { .. } => {
                let _alone = self.around.write().await;
                self.surroundings(step).await;
            }
            _ => {
                let _beside = self.around.read().await;
                self.money(step).await;
            }
        }
    }

    async fn money(&self, step: &Step) {
        match *step {
            Step::Quote {
                from,
                to,
                units,
                second,
            } => self.quote(from, to, units, second).await,
            Step::Submit {
                quote,
                confirm,
                wrong,
                stop,
            } => {
                let Some(found) = pick(&self.book().quotes, quote) else {
                    return;
                };
                let key = self.world.next();
                self.book().sent.push(Sent {
                    key,
                    quote: found.id,
                });
                self.submit(&found, key, confirm, wrong, stop).await;
            }
            Step::Again { sent, other } => {
                let Some(sent) = pick(&self.book().sent, sent) else {
                    return;
                };
                let quotes = self.book().quotes.clone();
                let Some(first) = quotes.iter().find(|q| q.id == sent.quote) else {
                    return;
                };
                let payer = self.world.purse[first.from].1;
                let mine: Vec<Quoted> = quotes
                    .iter()
                    .filter(|q| self.world.purse[q.from].1 == payer)
                    .cloned()
                    .collect();
                let found = other.and_then(|n| pick(&mine, n));
                let found = found.unwrap_or_else(|| first.clone());
                self.submit(&found, sent.key, true, false, 0).await;
            }
            Step::Decide {
                movement,
                approve,
                who,
            } => self.decide(movement, approve, who).await,
            Step::Expire => {
                let began = self.tick();
                let now = self.world.clock.now().unix_millis();
                let done = self
                    .world
                    .engine
                    .resume(&mut self.world.context(), now + 1, 100);
                let answer = match done.await {
                    Ok(_) => Answer::Done,
                    Err(fault) => Answer::Broken(format!("resume: {fault:?}")),
                };
                self.record(began, Op::Expire, answer);
            }
            Step::Fund { wallet, units } => {
                let began = self.tick();
                let answer = match self.world.fund(wallet, units).await {
                    Ok(()) => Answer::Done,
                    Err(fault) => wallet_refusal(&fault)
                        .unwrap_or_else(|| Answer::Broken(format!("{fault:?}"))),
                };
                self.record(began, Op::Fund { wallet, units }, answer);
            }
            _ => {}
        }
    }

    async fn quote(&self, from: usize, to: usize, units: i64, second: bool) {
        let ((source, payer), (destination, payee)) =
            (self.world.purse[from], self.world.purse[to]);
        let endpoint = |wallet: kit_ids::WalletId| MovementEndpoint {
            kind: MovementEndpointKind::Wallet,
            reference: Some(EntityRef::parse(&wallet.to_string()).unwrap()),
            account_id: None,
            account_code: None,
        };
        let kind = if payer == payee {
            "own_transfer"
        } else {
            "p2p_transfer"
        };
        let request = QuoteRequest {
            movement_type: code(kind),
            source: endpoint(source),
            destination: endpoint(destination),
            amount_mode: MovementAmountMode::Send,
            amount: money(units),
            parts: Vec::new(),
            structured_reference: None,
            second_person: second.then(|| MovementSecondPerson {
                rule: code("guardian"),
                approvers: 1,
                set_by: code("movement"),
            }),
            service_step: false,
            parent_id: None,
            relation: None,
            mandate: None,
        };
        let id = self.world.next();
        let admitted = self.admitted::<op::Quote>(payer, None, id);
        let began = self.tick();
        let asked = self
            .world
            .engine
            .quote(&mut self.world.context(), &admitted, request)
            .await;
        let answer = match asked {
            Ok(response) => {
                let quote = response.quote;
                let sum = |lines: &[_]| lines.len();
                let _ = sum;
                let answer = Answer::Quoted {
                    fee: quote.fee_total(),
                    tax: quote.tax_total(),
                    total: quote.total_units(),
                    duplicate: quote.warns_duplicate(),
                };
                self.book().quotes.push(Quoted {
                    id,
                    from,
                    second,
                    quote,
                });
                answer
            }
            Err(fault) => refusal(&fault),
        };
        let op = Op::Quote {
            id,
            from,
            to,
            units,
            second,
        };
        self.record(began, op, answer);
    }

    async fn submit(&self, found: &Quoted, key: u32, confirm: bool, wrong: bool, stop: u32) {
        let payer = self.world.purse[found.from].1;
        let (hash, act) = Self::seen(&found.quote, wrong);
        let request = SubmitRequest {
            quote_id: found.quote.quote_id,
            proofs: Vec::new(),
            confirm_duplicate: confirm,
            note_ref: None,
        };
        let admitted = || self.admitted::<op::Submit>(payer, Some((&hash, &act)), key);
        let stopping = (stop > 0).then(|| Engine::new(self.world.parts.clone()));
        if let Some(engine) = &stopping {
            engine.stop_at(stop);
        }
        let engine = stopping.as_ref().unwrap_or(&self.world.engine);
        let began = self.tick();
        let mut ctx = self.world.context();
        let mut asked = engine.submit(&mut ctx, &admitted(), request.clone()).await;
        if stopping.is_some() && matches!(asked, Err(Fault::Stopped | Fault::Unsettled(..))) {
            // The program ended there: the job goes on, and the customer asks again.
            let now = self.world.clock.now().unix_millis();
            let mut ctx = self.world.context();
            if let Err(fault) = self.world.engine.resume(&mut ctx, now + 1, 100).await {
                asked = Err(fault);
            } else {
                asked = self
                    .world
                    .engine
                    .submit(&mut ctx, &admitted(), request)
                    .await;
            }
        }
        let answer = match asked {
            Ok(response) => self.moved(&response.movement, key),
            Err(fault) => refusal(&fault),
        };
        let op = Op::Submit {
            quote: found.id,
            key,
            confirm,
            wrong,
        };
        self.record(began, op, answer);
    }

    async fn decide(&self, number: u64, approve: bool, who: Who) {
        let waiting: Vec<(u32, MovementId, Quoted)> = {
            let book = self.book();
            book.sent
                .iter()
                .filter_map(|sent| {
                    let id = *book.movements.get(&sent.key)?;
                    let quote = book.quotes.iter().find(|q| q.id == sent.quote)?;
                    (quote.second && book.keys.get(&id) == Some(&sent.key))
                        .then(|| (sent.key, id, quote.clone()))
                })
                .collect()
        };
        let Some((movement, id, quoted)) = pick(&waiting, number) else {
            return;
        };
        let payer = self.world.purse[quoted.from].1;
        let persons = self.world.persons.len();
        let person = match who {
            Who::Payer => payer,
            Who::Guardian => (payer + 1) % persons,
            Who::Stranger => (payer + 2) % persons,
        };
        let (hash, act) = Self::seen(&quoted.quote, false);
        let request = DecideApprovalRequest {
            waiting: MovementWaiting::MovementId(id),
            decision: if approve {
                MovementDecision::Approve
            } else {
                MovementDecision::Decline
            },
            evidence: Vec::new(),
            wallet_id: None,
        };
        let key = self.world.next();
        let admitted = self.admitted::<op::DecideApproval>(person, Some((&hash, &act)), key);
        let began = self.tick();
        let asked = self
            .world
            .engine
            .decide_approval(&mut self.world.context(), &admitted, request)
            .await;
        let answer = match asked {
            Ok(response) => self.moved(&response.movement.unwrap(), movement),
            Err(fault) => refusal(&fault),
        };
        let op = Op::Decide {
            movement,
            approve,
            who,
        };
        self.record(began, op, answer);
    }

    async fn surroundings(&self, step: &Step) {
        let began = self.tick();
        let (op, answer) = match *step {
            Step::Clock { secs } => {
                let now = self.world.clock.now().unix_millis();
                let later = Instant::from_unix_millis(now + secs * 1000).unwrap();
                self.world.clock.set(later);
                self.world.turn_day(&self.world.day()).await;
                (Op::Clock { secs }, Answer::Done)
            }
            Step::Rules { fee, daily } => {
                self.world.ruled(fee, daily);
                (Op::Rules { fee, daily }, Answer::Done)
            }
            Step::Screen { clear } => {
                self.world
                    .outside
                    .screen
                    .store(u8::from(!clear), Ordering::SeqCst);
                (Op::Screen { clear }, Answer::Done)
            }
            Step::Block { wallet, side } => {
                let answer = self.block(wallet, side).await;
                (Op::Block { wallet, side }, answer)
            }
            _ => return,
        };
        self.record(began, op, answer);
    }

    async fn block(&self, wallet: usize, side: Option<Side>) -> Answer {
        let source = WalletRestrictionSource::Party;
        let old = self.book().blocked.remove(&wallet);
        let new = side.map(|side| Restriction {
            id: uuid(2_000_000 + self.world.next()),
            wallet_id: self.world.purse[wallet].0,
            source,
            side: match side {
                Side::Out => WalletRestrictionSide::Outgoing,
                Side::In => WalletRestrictionSide::Incoming,
                Side::Both => WalletRestrictionSide::Both,
            },
            amount: None,
            reason_code: code("party_state"),
            reason_class: code("party_state"),
            order_ref: None,
            ends_at: None,
            review_on: None,
            set_by: "parties".to_owned(),
        });
        let done = self
            .world
            .context()
            .transaction(Cause::operation("wallet.Test"), async |tx| {
                if let Some(old) = &old {
                    self.world
                        .wallets
                        .lift(tx, old, source, "parties", None)
                        .await?;
                }
                if let Some(new) = &new {
                    self.world.wallets.restrict(tx, new).await?;
                }
                Ok::<_, wallets::Fault>(())
            })
            .await;
        match done {
            Ok(()) => {
                if let Some(new) = new {
                    self.book().blocked.insert(wallet, new.id);
                }
                Answer::Done
            }
            Err(fault) => Answer::Broken(format!("block: {fault:?}")),
        }
    }
}

/// Runs the steps with this many actors: actor `i` takes every step number `i` modulo the
/// number of actors, in order.
pub(crate) async fn drive(exec: Arc<Exec>, steps: Arc<Vec<Step>>, actors: usize) {
    let mut all = tokio::task::JoinSet::new();
    for actor in 0..actors {
        let (exec, steps) = (exec.clone(), steps.clone());
        all.spawn(async move {
            for step in steps.iter().skip(actor).step_by(actors) {
                exec.run(step).await;
            }
        });
    }
    while let Some(done) = all.join_next().await {
        done.unwrap();
    }
}
