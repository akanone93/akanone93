// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! One batch: each line becomes a call of its owner module (MIG-030), or has had its effect.

use std::collections::BTreeMap;

use kit_db::{Cause, Context, RowId};
use kit_errors::GeneralError;
use kit_flow::{Boundary, Moment};
use kit_money::{Currency, Money};
use serde_json::{Value, json};

use crate::common::{Run, locked};
use crate::fault::{DAMAGED, Fault};
use crate::module::MigrationModule;
use crate::ports::{Object, Opening, Owners, Person, PortError};
use crate::queries::{Imported, MarkPosted, Openings, ReserveOpenings};
use crate::secrets::hex;
use crate::sheet::key_of;
use crate::templates::{columns, template};

/// A line that waits for its effect.
pub(crate) struct Todo {
    step: i16,
    object_type: &'static str,
    spec: &'static str,
    line: i32,
    key: String,
    content: String,
    values: BTreeMap<String, String>,
    matched: String,
    party: String,
    attributes: String,
}

/// What became of a line.
pub(crate) struct Done {
    pub(crate) step: i16,
    pub(crate) object_type: &'static str,
    pub(crate) line: i32,
    pub(crate) key: String,
    pub(crate) content: String,
    pub(crate) result: &'static str,
    pub(crate) target: Option<String>,
    pub(crate) error: Option<&'static str>,
    pub(crate) update: bool,
    /// A part of the line that the owner refused; the object itself stands.
    pub(crate) note: Option<(&'static str, &'static str)>,
}

impl Done {
    /// A person or organisation that becomes an old record of its party.
    pub(crate) fn new_person(&self) -> bool {
        matches!(self.object_type, "person" | "organisation")
            && self.error.is_none()
            && !self.update
            && self.result != "skipped"
    }
}

impl Todo {
    fn done(&self, result: &'static str, target: &str) -> Done {
        Done {
            step: self.step,
            object_type: self.object_type,
            line: self.line,
            key: self.key.clone(),
            content: self.content.clone(),
            result,
            target: Some(target.to_string()),
            error: None,
            update: false,
            note: None,
        }
    }

    fn rejected(&self, reason: &'static str) -> Done {
        Done {
            target: None,
            error: Some(reason),
            ..self.done("rejected", "")
        }
    }

    fn value(&self, name: &str) -> &str {
        self.values.get(name).map_or("", String::as_str)
    }
}

/// The effects of one batch, to be committed together.
#[derive(Default)]
pub(crate) struct Batch {
    pub(crate) done: Vec<Done>,
    pub(crate) history: Vec<Value>,
    /// Line, hash of the old code, till and merchant.
    pub(crate) codes: Vec<(i32, String, String, String)>,
    /// A module did not answer: the lines that are not in `done` stay to be done.
    pub(crate) unanswered: bool,
}

/// A row of the pending lines, as the query gives it.
pub(crate) type Pending = (
    i16,
    String,
    i32,
    String,
    String,
    Option<Vec<u8>>,
    String,
    String,
    String,
);

/// What was taken over before: target and content, by object type and key.
type Before = BTreeMap<(String, String), (String, String)>;

/// A reason of another module, only as a code.
fn clean(reason: &'static str) -> &'static str {
    let fits = !reason.is_empty()
        && reason.len() <= 40
        && reason
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_');
    if fits { reason } else { "owner_refused" }
}

type Sent = Result<Done, PortError>;

impl MigrationModule {
    pub(crate) fn todo(&self, run: RowId, generation: i32, row: Pending) -> Result<Todo, Fault> {
        let (step, object_type, line, key, content, sealed, matched, party, attributes) = row;
        let (_, object_type, spec) = template(&object_type).ok_or(DAMAGED)?;
        let place = format!("line:{run:?}:{generation}:{step}:{line}");
        let text = self.keys.open(&place, &sealed.ok_or(DAMAGED)?)?;
        let values = serde_json::from_slice(&text).map_err(|_| DAMAGED)?;
        Ok(Todo {
            step,
            object_type,
            spec,
            line,
            key,
            content,
            values,
            matched,
            party,
            attributes,
        })
    }

    fn references(&self, todo: &Todo) -> Vec<(&'static str, Vec<(String, String)>)> {
        columns(todo.spec)
            .filter(|c| c.kind == "ref")
            .map(|column| {
                let source = todo.value(column.name);
                let to = column.to.split('|');
                let to = to
                    .map(|t| (t.to_string(), key_of(&self.keys, t, source)))
                    .collect();
                (column.name, to)
            })
            .collect()
    }

    async fn before(
        &self,
        ctx: &mut Context,
        environment: &str,
        todos: &[Todo],
    ) -> Result<Before, Fault> {
        let mut wanted = Vec::new();
        for todo in todos {
            wanted.push(json!({"t": todo.object_type, "k": todo.key}));
            let refs = self.references(todo).into_iter().flat_map(|(_, to)| to);
            wanted.extend(refs.map(|(t, k)| json!({"t": t, "k": k})));
        }
        let wanted = Value::from(wanted).to_string();
        ctx.read_boxed(|rx| {
            let wanted = &wanted;
            Box::pin(async move {
                let rows = rx.all::<Imported>((environment, wanted)).await?;
                Ok::<_, Fault>(rows.into_iter().map(|r| ((r.0, r.1), (r.2, r.3))).collect())
            })
        })
        .await
    }

    /// The object of a line, with the IDs of what it refers to; nothing if one is missing.
    fn object(&self, run: &Run, todo: &Todo, before: &Before, change: bool) -> Option<Object> {
        let mut fields: BTreeMap<&'static str, String> = columns(todo.spec)
            .filter(|c| todo.values.contains_key(c.name))
            .map(|c| (c.name, todo.value(c.name).to_string()))
            .collect();
        for (column, to) in self.references(todo) {
            let mut named = to.iter().filter_map(|named| before.get(named));
            let (Some(target), None) = (named.next(), named.next()) else {
                return None;
            };
            fields.insert(column, target.0.clone());
        }
        let version = if change { todo.content.as_str() } else { "" };
        let key = hex(&self.keys.mark(
            "effect",
            &[
                run.environment.as_bytes(),
                todo.object_type.as_bytes(),
                todo.key.as_bytes(),
                version.as_bytes(),
                &run.epoch.to_be_bytes(),
            ],
        ));
        // MIG-033: a schedule waits for the switch of its customer.
        let active = todo.object_type != "schedule";
        Some(Object {
            key,
            object_type: todo.object_type,
            fields,
            active,
        })
    }

    /// Calls the owners for the lines of one object type.
    pub(crate) async fn apply(
        &self,
        ctx: &mut Context,
        id: RowId,
        run: &Run,
        todos: Vec<Todo>,
    ) -> Result<Batch, Fault> {
        let owners = self.environments.of(&run.environment);
        let owners = owners
            .ok_or(Fault::General(GeneralError::FeatureDisabled))?
            .clone();
        let before = self.before(ctx, &run.environment, &todos).await?;
        let mut batch = Batch::default();
        let mut openings = Vec::new();
        for todo in todos {
            let own = before.get(&(todo.object_type.to_string(), todo.key.clone()));
            if let Some((target, content)) = own {
                if *content == todo.content {
                    batch.done.push(todo.done("skipped", target));
                    continue;
                }
                // MIG-014: other content changes nothing outside an approved update run.
                // Balances, history and printed codes never change.
                let fixed = ["opening_balance", "history", "code_translation"];
                if !run.updates || fixed.contains(&todo.object_type) {
                    batch.done.push(todo.rejected("source_changed"));
                    continue;
                }
            }
            let Some(object) = self.object(run, &todo, &before, own.is_some()) else {
                batch.done.push(todo.rejected("reference_invalid"));
                continue;
            };
            if todo.object_type == "opening_balance" {
                openings.push((todo, object));
                continue;
            }
            let target = own.map(|o| o.0.as_str());
            let boundary = Boundary::new("migration.Apply", "send", Moment::BeforeSending);
            self.boundaries.step_boundary(boundary);
            match self
                .send(&*owners, &todo, object, target, &mut batch)
                .await?
            {
                Ok(done) => batch.done.push(done),
                Err(PortError::Refused(reason)) => batch.done.push(todo.rejected(clean(reason))),
                Err(PortError::Unknown) => {
                    batch.unanswered = true;
                    break;
                }
            }
        }
        if !openings.is_empty() {
            self.open_balances(ctx, id, run, &*owners, openings, &mut batch)
                .await?;
        }
        Ok(batch)
    }

    async fn send(
        &self,
        owners: &dyn Owners,
        todo: &Todo,
        mut object: Object,
        existing: Option<&str>,
        batch: &mut Batch,
    ) -> Result<Sent, Fault> {
        if let Some(target) = existing {
            return Ok(change(owners, todo, object, target).await);
        }
        match todo.object_type {
            "person" | "organisation" => Ok(person(owners, todo, object).await),
            "history" => {
                // MIG-037: read-only entries of this module; never a journal.
                let wallet = object.fields.get("wallet_key").ok_or(DAMAGED)?.clone();
                let text = serde_json::to_string(&object.fields).map_err(|_| DAMAGED)?;
                let place = format!("history:{}", todo.key);
                let sealed = hex(&self.keys.seal(&place, text.as_bytes())?);
                batch
                    .history
                    .push(json!({"key_hash": todo.key, "wallet": wallet,
                    "sealed": sealed}));
                Ok(Ok(todo.done("created", &wallet)))
            }
            "code_translation" => {
                let merchant = object.fields.get("merchant_key").ok_or(DAMAGED)?.clone();
                let hash = hex(&self
                    .keys
                    .mark("old_code", &[todo.value("old_code").as_bytes()]));
                let till = todo.value("till").to_string();
                batch.codes.push((todo.line, hash, till, merchant.clone()));
                Ok(Ok(todo.done("created", &merchant)))
            }
            kind @ ("payee" | "saved_biller") => {
                let (kind, field) = if kind == "payee" {
                    (todo.value("kind"), "destination")
                } else {
                    ("biller", "reference")
                };
                match owners.destination_passes(kind, todo.value(field)).await {
                    Ok(passes) => object.active = passes,
                    Err(error) => return Ok(Err(error)),
                }
                let made = owners.create(&object).await;
                Ok(made.map(|target| todo.done("created", &target)))
            }
            _ => {
                let made = owners.create(&object).await;
                Ok(made.map(|target| todo.done("created", &target)))
            }
        }
    }

    /// MIG-040, MIG-041: the wallet is reserved first, then posted under one key for it,
    /// then marked. A stop anywhere repeats the same key.
    async fn open_balances(
        &self,
        ctx: &mut Context,
        id: RowId,
        run: &Run,
        owners: &dyn Owners,
        lines: Vec<(Todo, Object)>,
        batch: &mut Batch,
    ) -> Result<(), Fault> {
        let mut wanted = Vec::new();
        for (todo, object) in lines {
            let wallet = object.fields.get("wallet_key").ok_or(DAMAGED)?.clone();
            let currency = Currency::parse(todo.value("currency")).map_err(|_| DAMAGED)?;
            let available: i64 = todo.value("available").parse().map_err(|_| DAMAGED)?;
            let held: i64 = todo.value("held").parse().map_err(|_| DAMAGED)?;
            let balance = available.checked_add(held).ok_or(DAMAGED)?;
            wanted.push((todo, wallet, currency, balance, held));
        }
        let rows: Vec<Value> = wanted
            .iter()
            .map(|(_, wallet, currency, balance, held)| {
                json!({"wallet": wallet, "currency": currency.code(), "amount": balance,
                    "held": held})
            })
            .collect();
        let rows = Value::from(rows).to_string();
        let wallets: Vec<&str> = wanted.iter().map(|w| w.1.as_str()).collect();
        let wallets = wallets.join(",");
        let environment = &*run.environment;
        let boundary = Boundary::new("migration.OpenBalances", "store2", Moment::BeforeChange);
        self.boundaries.step_boundary(boundary);
        let kept = ctx
            .transaction_boxed(Cause::operation("migration.Execute"), |tx| {
                let (rows, wallets) = (&rows, &wallets);
                Box::pin(async move {
                    locked(tx, id).await?.require(&["running"])?;
                    tx.run::<ReserveOpenings>((environment, id, rows)).await?;
                    Ok::<_, Fault>(tx.all::<Openings>((environment, wallets)).await?)
                })
            })
            .await?;
        let (mut post, mut waiting) = (Vec::new(), Vec::new());
        for (todo, wallet, currency, balance, held) in wanted {
            let row = kept.iter().find(|k| k.0 == wallet).ok_or(DAMAGED)?;
            if row.2 != currency.code() || row.3 != balance || row.4 != held || row.6 {
                batch.done.push(todo.rejected("source_changed"));
            } else if row.5 {
                let result = if row.1 == id { "created" } else { "skipped" };
                batch.done.push(todo.done(result, &wallet));
            } else {
                let key = &[environment.as_bytes(), wallet.as_bytes()];
                post.push(Opening {
                    key: hex(&self.keys.mark("opening", key)),
                    wallet: wallet.clone(),
                    balance: Money::new(currency, balance),
                    held: Money::new(currency, held),
                });
                waiting.push((todo, wallet));
            }
        }
        if post.is_empty() {
            return Ok(());
        }
        let results = owners.post_openings(&post).await;
        let Some(results) = results.ok().filter(|r| r.len() == post.len()) else {
            batch.unanswered = true;
            return Ok(());
        };
        let mut posted = Vec::new();
        for ((todo, wallet), result) in waiting.into_iter().zip(results) {
            match result {
                Ok(()) => {
                    batch.done.push(todo.done("created", &wallet));
                    posted.push(wallet);
                }
                Err(reason) => batch.done.push(todo.rejected(clean(reason))),
            }
        }
        let posted = posted.join(",");
        let boundary = Boundary::new("migration.OpenBalances", "store", Moment::BeforeChange);
        self.boundaries.step_boundary(boundary);
        ctx.transaction_boxed(Cause::operation("migration.Execute"), |tx| {
            let posted = &posted;
            Box::pin(async move {
                locked(tx, id).await?.require(&["running"])?;
                tx.run::<MarkPosted>((environment, posted)).await?;
                Ok::<_, Fault>(())
            })
        })
        .await
    }
}

/// MIG-020..025: the decision of the match, then the level with its evidence.
async fn person(owners: &dyn Owners, todo: &Todo, mut object: Object) -> Sent {
    match todo.matched.as_str() {
        "linked" => return Ok(todo.done("matched", &todo.party)),
        "open" => return Ok(todo.rejected("match_open")),
        "rejected" => return Ok(todo.rejected("match_rejected")),
        _ => {}
    }
    // MIG-025: a number that another party holds is not taken.
    if todo.attributes.split(',').any(|a| a == "telephone_held") {
        object.fields.remove("telephone");
    }
    let level = object
        .fields
        .remove("level")
        .and_then(|l| l.parse::<u8>().ok());
    let evidence = object.fields.remove("evidence");
    let party = owners.create(&object).await?;
    raised(
        owners,
        todo.done("created", &party),
        &party,
        level,
        evidence,
    )
    .await
}

/// MIG-024: a level is set only with evidence; without it the party keeps what it has. A
/// level that `onboarding` refuses leaves the party, which is noted, and reports the line.
async fn raised(
    owners: &dyn Owners,
    mut done: Done,
    party: &str,
    level: Option<u8>,
    evidence: Option<String>,
) -> Sent {
    if let (Some(level @ 1..), Some(evidence)) = (level, evidence) {
        match owners.set_level(party, level, &evidence).await {
            Ok(()) => {}
            Err(PortError::Refused(reason)) => done.note = Some(("level", clean(reason))),
            Err(PortError::Unknown) => return Err(PortError::Unknown),
        }
    }
    Ok(done)
}

/// A change of an approved update run. A level still goes only through `onboarding`, and a
/// telephone number that another party holds is not taken (MIG-024, MIG-025).
async fn change(owners: &dyn Owners, todo: &Todo, mut object: Object, target: &str) -> Sent {
    let level = object
        .fields
        .remove("level")
        .and_then(|l| l.parse::<u8>().ok());
    let evidence = object.fields.remove("evidence");
    let person = matches!(todo.object_type, "person" | "organisation");
    if person && let Some(telephone) = object.fields.get("telephone") {
        let wanted = [Person {
            identity_number: String::new(),
            telephone: telephone.trim_start_matches('+').to_string(),
            name: String::new(),
            birth_date: String::new(),
        }];
        let found = owners.candidates(&wanted).await?;
        let held = found
            .iter()
            .flatten()
            .any(|c| c.telephone && c.party.to_string() != target);
        if held {
            object.fields.remove("telephone");
        }
    }
    owners.update(target, &object).await?;
    let done = Done {
        update: true,
        ..todo.done("matched", target)
    };
    if person {
        return raised(owners, done, target, level, evidence).await;
    }
    Ok(done)
}
