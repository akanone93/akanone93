// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The check of a run (§5.2, §5.3): a dry run that writes what execution will work from.
//! No object is created and no other module is changed.

use std::collections::{BTreeMap, BTreeSet};

use kit_contract::Admitted;
use kit_db::{Cause, Context, RowId, Tx};
use kit_errors::GeneralError;
use kit_flow::{Boundary, Moment};
use serde_json::{Value, json};

use crate::common::{Run, locked, row_of, tell, view};
use crate::exceptions::{Item, raise};
use crate::fault::{DAMAGED, Fault};
use crate::matching::{Decision, alone, attributes, decide};
use crate::module::MigrationModule;
use crate::once::Once;
use crate::ports::{Candidate, Person};
use crate::queries::{
    AddFigures, AddLines, AddMatches, AddRejections, Imported, NewGeneration, SetState,
    TargetsTaken, Uploads, WithdrawItems, ZeroFigures,
};
use crate::secrets::{hex, sha256};
use crate::sheet::{
    Line, duplicates, history_reaches, identity, read, references, resolve, telephone,
};
use crate::upload::content;
use crate::{CheckRunRequest, CheckRunResponse, MigrationEvent, MigrationPartyLinked, op};

type Files = BTreeMap<String, Result<Vec<u8>, &'static str>>;
type Uploaded = Vec<(String, i32, bool, String)>;

/// What the check found out before it writes.
struct Found {
    lines: Vec<Line>,
    /// Decision for each person line, by its place in `lines`.
    matches: BTreeMap<usize, (Vec<Candidate>, Decision)>,
    uploads: Uploaded,
    report: String,
}

impl MigrationModule {
    pub(crate) async fn check(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::CheckRun>,
        request: CheckRunRequest,
    ) -> Result<CheckRunResponse, Fault> {
        let once = Once::of(&self.keys, admitted, &request, 0)?;
        let id = row_of(request.run_id);
        let cause = || Cause::operation("migration.CheckRun");
        let boundary = Boundary::new("migration.Check", "store2", Moment::BeforeChange);
        self.boundaries.step_boundary(boundary);
        let loaded = ctx
            .transaction_boxed(cause(), |tx| {
                let once = once.clone();
                Box::pin(async move {
                    if let Some(first) = once.answer::<CheckRunResponse>(tx).await? {
                        return Ok::<_, Fault>(Err(first));
                    }
                    let run = locked(tx, id).await?;
                    run.require(&["prepared", "checked"])?;
                    let (uploads, files) = self.load(tx, id).await?;
                    Ok(Ok((run, uploads, files)))
                })
            })
            .await?;
        let (run, uploads, files) = match loaded {
            Ok(loaded) => loaded,
            Err(first) => return Ok(first),
        };
        let found = self.examine(ctx, &run, uploads, &files).await?;
        let boundary = Boundary::new("migration.Check", "store", Moment::BeforeChange);
        self.boundaries.step_boundary(boundary);
        ctx.transaction_boxed(cause(), |tx| {
            let (once, found) = (once.clone(), &found);
            Box::pin(async move {
                if let Some(first) = once.answer(tx).await? {
                    return Ok(first);
                }
                let run = locked(tx, id).await?;
                run.require(&["prepared", "checked"])?;
                if tx.all::<Uploads>((id,)).await? != found.uploads {
                    return Err(Fault::General(GeneralError::ChangedMeanwhile));
                }
                self.store(tx, id, &run, found).await?;
                let answer = CheckRunResponse {
                    run: view(tx, id).await?,
                };
                once.keep(tx, answer).await
            })
        })
        .await
    }

    /// The newest upload of each object type and its content.
    async fn load(&self, tx: &mut Tx<'_>, id: RowId) -> Result<(Uploaded, Files), Fault> {
        let uploads = tx.all::<Uploads>((id,)).await?;
        let mut files = Files::new();
        for (object_type, number, done, sum) in &uploads {
            let (_, name, _) = crate::templates::template(object_type).ok_or(DAMAGED)?;
            let file = if *done {
                match content(&self.keys, tx, id, name, *number).await? {
                    Some(all) if sha256(&all) == *sum => Ok(all),
                    Some(_) => return Err(DAMAGED),
                    None => Err("card_data"),
                }
            } else {
                Err("cut_off")
            };
            // A file that was refused for card data has no content (MIG-035).
            files.insert(object_type.clone(), file);
        }
        Ok((uploads, files))
    }

    async fn examine(
        &self,
        ctx: &mut Context,
        run: &Run,
        uploads: Uploaded,
        files: &Files,
    ) -> Result<Found, Fault> {
        let mut lines = read(&self.keys, &run.object_types, files);
        duplicates(&mut lines);
        let now = self.clock.now().to_string();
        let today = now.get(..10).ok_or(DAMAGED)?;
        history_reaches(
            &self.keys,
            &mut lines,
            today,
            self.settings.history_months(),
        );
        let wanted = self.wanted_keys(&lines);
        let environment = run.environment.clone();
        let before = ctx
            .read_boxed(|rx| {
                let (environment, wanted) = (&environment, &wanted);
                Box::pin(async move {
                    let rows = rx.all::<Imported>((environment, wanted)).await?;
                    Ok::<_, Fault>(
                        rows.into_iter()
                            .map(|r| (r.0, r.1))
                            .collect::<BTreeSet<_>>(),
                    )
                })
            })
            .await?;
        resolve(&self.keys, &mut lines, &before);
        let matches = self.match_persons(ctx, run, &lines, &before).await?;
        let digest: Vec<String> = uploads
            .iter()
            .map(|u| [u.0.as_str(), u.3.as_str()].join(":"))
            .collect();
        let digest = digest.join(";");
        let fields = report(&lines, today);
        let report = json!({"files": sha256(digest.as_bytes()), "fields": fields}).to_string();
        Ok(Found {
            lines,
            matches,
            uploads,
            report,
        })
    }

    /// Keys of the lines and of what they refer to, to ask what was taken over before.
    fn wanted_keys(&self, lines: &[Line]) -> String {
        let mut all = BTreeSet::new();
        for line in lines.iter().filter(|l| l.valid()) {
            all.insert((line.object_type, line.key.clone()));
            all.extend(references(&self.keys, line).flat_map(|(_, to)| to));
        }
        let all: Vec<Value> = all
            .into_iter()
            .map(|(t, k)| json!({"t": t, "k": k}))
            .collect();
        Value::from(all).to_string()
    }

    async fn match_persons(
        &self,
        ctx: &mut Context,
        run: &Run,
        lines: &[Line],
        before: &BTreeSet<(String, String)>,
    ) -> Result<BTreeMap<usize, (Vec<Candidate>, Decision)>, Fault> {
        let new = |l: &Line| {
            l.valid() && l.person() && !before.contains(&(l.object_type.into(), l.key.clone()))
        };
        let places: Vec<usize> = lines
            .iter()
            .enumerate()
            .filter(|(_, l)| new(l))
            .map(|(at, _)| at)
            .collect();
        if places.is_empty() {
            return Ok(BTreeMap::new());
        }
        let persons: Vec<Person> = places
            .iter()
            .filter_map(|at| lines.get(*at))
            .map(|line| {
                let name = ["name", "given_name", "family_name"]
                    .map(|n| line.value(n))
                    .join(" ");
                Person {
                    identity_number: identity(line),
                    telephone: telephone(line),
                    name: name
                        .split_whitespace()
                        .collect::<Vec<_>>()
                        .join(" ")
                        .to_lowercase(),
                    birth_date: line.value("birth_date").to_string(),
                }
            })
            .collect();
        let owners = self.environments.of(&run.environment);
        let owners = owners.ok_or(Fault::General(GeneralError::FeatureDisabled))?;
        let found = owners
            .candidates(&persons)
            .await
            .map_err(|_| Fault::down())?;
        if found.len() != places.len() {
            return Err(DAMAGED);
        }
        let parties: BTreeSet<String> = found
            .iter()
            .flatten()
            .map(|c| c.party.to_string())
            .collect();
        let parties = parties.into_iter().collect::<Vec<_>>().join(",");
        let environment = &*run.environment;
        let taken: BTreeSet<String> = ctx
            .read_boxed(|rx| {
                let parties = &parties;
                Box::pin(async move {
                    let rows = rx.all::<TargetsTaken>((environment, parties)).await?;
                    Ok::<_, Fault>(rows.into_iter().map(|r| r.0).collect())
                })
            })
            .await?;
        // MIG-022: a party that already has an old record is not given a second one alone.
        let mut decided: Vec<(Vec<Candidate>, Decision)> = found
            .into_iter()
            .map(|c| match decide(&c) {
                Decision::Link(party) if taken.contains(&party.to_string()) => (c, Decision::Open),
                decision => (c, decision),
            })
            .collect();
        alone(&mut decided);
        Ok(places.into_iter().zip(decided).collect())
    }

    /// Writes a new generation: lines, error file, matches, figures and report.
    async fn store(
        &self,
        tx: &mut Tx<'_>,
        id: RowId,
        run: &Run,
        found: &Found,
    ) -> Result<(), Fault> {
        let generation = run.generation.checked_add(1).ok_or(DAMAGED)?;
        let hash = sha256(found.report.as_bytes());
        tx.run::<NewGeneration>((id, &found.report, &hash)).await?;
        let (mut rows, mut wrong) = (Vec::new(), Vec::new());
        let mut sums: BTreeMap<&str, i64> = BTreeMap::new();
        for line in &found.lines {
            wrong.extend(line.wrong.iter().map(|(field, reason)| {
                json!({"step": line.step, "object_type": line.object_type, "line": line.number,
                    "field": field, "reason": reason})
            }));
            if line.number == 0 {
                continue;
            }
            let sealed = if line.valid() {
                let place = format!("line:{id:?}:{generation}:{}:{}", line.step, line.number);
                let text = serde_json::to_string(&line.values).map_err(|_| DAMAGED)?;
                Some(hex(&self.keys.seal(&place, text.as_bytes())?))
            } else {
                None
            };
            if line.valid()
                && line.object_type == "opening_balance"
                && let Some((currency, balance, _)) = line.balance()
            {
                let sum = sums.entry(currency.code()).or_default();
                *sum = sum
                    .checked_add(balance)
                    .ok_or(Fault::invalid("available"))?;
            }
            let content = if line.content.is_empty() {
                &line.key
            } else {
                &line.content
            };
            let error = line.wrong.first().map(|w| w.1);
            let (sum_code, sum_value) = line.control().filter(|_| line.valid()).unzip();
            rows.push(json!({"step": line.step, "object_type": line.object_type,
                "line": line.number, "key_hash": line.key, "content_hash": content,
                "sealed": sealed, "error_code": error, "sum_code": sum_code,
                "sum_value": sum_value}));
        }
        let rows = Value::from(rows).to_string();
        tx.run::<AddLines>((id, generation, &rows)).await?;
        let wrong_rows = Value::from(wrong).to_string();
        tx.run::<AddRejections>((id, generation, &wrong_rows))
            .await?;
        tx.run::<WithdrawItems>((id,)).await?;
        let matches = self.store_matches(tx, id, run, generation, found).await?;
        if run.live() {
            let mut items = self.unbalanced(id, generation, &found.lines);
            items.extend(matches);
            raise(tx, id, generation, items).await?;
        }
        let sums: Vec<Value> = sums
            .into_iter()
            .map(|(c, a)| json!({"currency": c, "amount": a}))
            .collect();
        tx.run::<ZeroFigures>((id, "trial")).await?;
        tx.run::<AddFigures>((id, "trial", &Value::from(sums).to_string()))
            .await?;
        // A file that cannot be read or lacks a column blocks; a refused line does not.
        let blocked = found.lines.iter().any(|l| l.number == 0);
        let state = if blocked { "prepared" } else { "checked" };
        if run.state != state {
            tx.run::<SetState>((id, state, None)).await?;
        }
        Ok(())
    }

    async fn store_matches(
        &self,
        tx: &mut Tx<'_>,
        id: RowId,
        run: &Run,
        generation: i32,
        found: &Found,
    ) -> Result<Vec<Item>, Fault> {
        let mut rows = Vec::new();
        let mut linked = Vec::new();
        let mut items = Vec::new();
        for (at, (candidates, decision)) in &found.matches {
            let line = found.lines.get(*at).ok_or(DAMAGED)?;
            let (state, party) = match decision {
                Decision::Create => continue,
                Decision::Link(party) => ("linked", Some(party.to_string())),
                Decision::Open => ("open", None),
            };
            if let Decision::Link(party) = decision {
                linked.push(*party);
            }
            let mut bytes = [0_u8; 16];
            self.random.fill(&mut bytes);
            let parties: Vec<String> = candidates.iter().map(|c| c.party.to_string()).collect();
            if state == "open" {
                items.push(Item::of_match(RowId::new(bytes), candidates)?);
            }
            rows.push(
                json!({"id": crate::common::uuid_text(RowId::new(bytes))?.as_str(),
                "step": line.step, "line": line.number, "candidates": parties.join(","),
                "attributes": attributes(candidates).join(","), "state": state,
                "party_id": party, "decided_by": party.as_ref().map(|_| "system")}),
            );
        }
        let rows = Value::from(rows).to_string();
        tx.run::<AddMatches>((id, generation, &rows)).await?;
        let run_id = crate::common::run_id(id)?;
        for party_id in linked {
            let event = MigrationPartyLinked { run_id, party_id };
            tell(tx, run, run_id, MigrationEvent::PartyLinked(event)).await?;
        }
        Ok(items)
    }
}

/// The data quality report (MIG-015): counts for each field, with its owner.
fn report(lines: &[Line], today: &str) -> Vec<Value> {
    let mut counts: BTreeMap<(&str, &str), [u32; 3]> = BTreeMap::new();
    let mut count = |object_type, field, kind: usize| {
        let all = counts.entry((object_type, field)).or_default();
        if let Some(one) = all.get_mut(kind) {
            *one = one.saturating_add(1);
        }
    };
    for line in lines {
        for (field, reason) in &line.wrong {
            let missing = matches!(*reason, "missing_field" | "missing_column" | "missing");
            count(line.object_type, field, usize::from(!missing));
        }
        for field in ["next_date", "expiry", "maturity"] {
            let value = line.value(field);
            if !value.is_empty() && value < today {
                count(line.object_type, field, 2);
            }
        }
    }
    counts
        .into_iter()
        .map(
            |((object_type, field), [missing, contradicting, outdated])| {
                let identity = [
                    "identity_type",
                    "identity_number",
                    "birth_date",
                    "proof_reference",
                ];
                let money = ["opening_balance", "float", "loan", "savings", "points"];
                let owner = if identity.contains(&field) || object_type == "consent" {
                    "compliance"
                } else if money.contains(&object_type) {
                    "finance"
                } else {
                    "operations"
                };
                json!({"objectType": object_type, "field": field, "missing": missing,
                "contradicting": contradicting, "outdated": outdated, "owner": owner})
            },
        )
        .collect()
}
