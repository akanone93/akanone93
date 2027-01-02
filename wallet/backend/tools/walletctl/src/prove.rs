// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! `ledger prove`: the full proof on any copy of a database, also on a restored backup, with a
//! signed result (LED-064). It needs only the public half of the chain key.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use aws_lc_rs::signature::{ED25519, Ed25519KeyPair, KeyPair as _, UnparsedPublicKey};
use kit_db::{Cause, Context};
use kit_ids::{BusinessDate, BusinessZone, ClosingTime, SystemClock, SystemRandom};
use kit_program::part::hex as bytes_of;
use ledger::{
    ChainKey, ChainSignature, Chart, EventOutbox, Ledger, LedgerProof, LedgerProofKind,
    LedgerProofResult, Pending, Settings, Unavailable,
};
use serde_json::{Value, json};
use zeroize::Zeroizing;

use crate::Fault;
use crate::create::{opened, working};
use crate::keys::hex;
use crate::plan::Plan;

/// The longest time of a proof over a whole ledger.
const LONGEST: Duration = Duration::from_hours(4);

/// What the signature of this kind of result begins with.
const WORDS: &str = "wallet-ledger-proof-v1";

/// The number and the root of the last block of the chain.
type Head = Option<(u64, [u8; 32])>;

/// A finished proof.
#[derive(Clone, Debug)]
pub struct Proven {
    /// Whether it found nothing.
    pub succeeded: bool,
    /// The result with its signature, one line of JSON.
    pub signed: String,
}

/// The public keys of the chain by their names, from the lines of the file `public/chain`. A
/// ledger whose key was renewed has one line for each.
struct Known(BTreeMap<String, Vec<u8>>);

impl Known {
    fn read(file: &Path) -> Option<Self> {
        let text = std::fs::read_to_string(file).ok()?;
        let lines = text.lines().filter(|line| !line.is_empty());
        let mut keys = BTreeMap::new();
        for line in lines {
            let (name, key) = line.split_once(' ')?;
            let key = bytes_of(key).filter(|key| key.len() == 32)?;
            if keys.insert(name.to_owned(), key).is_some() {
                return None;
            }
        }
        (!keys.is_empty()).then_some(Self(keys))
    }
}

impl ChainKey for Known {
    fn sign<'a>(&'a self, _: &'a [u8; 32]) -> Pending<'a, Result<ChainSignature, Unavailable>> {
        Box::pin(std::future::ready(Err(Unavailable)))
    }

    fn verify<'a>(
        &'a self,
        name: &'a str,
        root: &'a [u8; 32],
        signature: &'a [u8],
    ) -> Pending<'a, Result<bool, Unavailable>> {
        let known = self.0.get(name);
        let good = known.is_some_and(|key| {
            let key = UnparsedPublicKey::new(&ED25519, key);
            key.verify(root, signature).is_ok()
        });
        Box::pin(std::future::ready(Ok(good)))
    }
}

/// The key of the person or machine that proves: the file `prove`, `<name> <64 hex>`.
pub(crate) struct Signer {
    name: String,
    pair: Ed25519KeyPair,
}

impl Signer {
    pub(crate) fn read(file: &Path) -> Option<Self> {
        let text = Zeroizing::new(std::fs::read_to_string(file).ok()?);
        let (name, seed) = text.trim_end_matches('\n').split_once(' ')?;
        let seed = Zeroizing::new(bytes_of(seed)?);
        let pair = Ed25519KeyPair::from_seed_unchecked(&seed).ok()?;
        let name = name.to_owned();
        Some(Self { name, pair })
    }

    /// The public half of the key.
    pub(crate) fn public(&self) -> &[u8] {
        self.pair.public_key().as_ref()
    }

    /// One line with a result, and the signature over these words and its canonical form.
    pub(crate) fn line(&self, words: &str, result: &Value) -> String {
        let text = format!("{words}\n{}", configuration::json::canonical(result));
        let signature = hex(self.pair.sign(text.as_bytes()).as_ref());
        let line = json!({ "result": result, "key": self.name, "signature": signature });
        format!("{}\n", configuration::json::canonical(&line))
    }
}

/// What is signed: the words that name this kind of statement and the result as canonical JSON.
#[must_use]
pub fn statement(result: &Value) -> Vec<u8> {
    let text = configuration::json::canonical(result);
    format!("{WORDS}\n{text}").into_bytes()
}

/// Whether the line of a proof carries a signature of this public key over its result.
#[must_use]
pub fn verify(line: &str, public: &[u8]) -> bool {
    let Some(value) = configuration::json::parse(line.trim_end().as_bytes()) else {
        return false;
    };
    let signature = value.get("signature").and_then(Value::as_str);
    let Some((result, signature)) = value.get("result").zip(signature.and_then(bytes_of)) else {
        return false;
    };
    let key = UnparsedPublicKey::new(&ED25519, public);
    key.verify(&statement(result), &signature).is_ok()
}

/// An object without the values that are not there: the strict reader takes no `null`.
pub(crate) fn present(mut value: Value) -> Value {
    if let Some(object) = value.as_object_mut() {
        object.retain(|_, one| !one.is_null());
    }
    value
}

fn told(plan: &Plan, proof: &LedgerProof, head: Head) -> Value {
    let differences: Vec<Value> = proof
        .differences
        .iter()
        .map(|found| {
            present(json!({
                "check": found.check.as_str(),
                "accountId": found.account_id.map(|id| id.to_string()),
                "currency": found.expected.or(found.found).map(|m| m.currency().code().to_owned()),
                "expected": found.expected.map(|m| m.minor_units().to_string()),
                "found": found.found.map(|m| m.minor_units().to_string()),
            }))
        })
        .collect();
    present(json!({
        "cellId": plan.cell,
        "database": plan.database,
        "number": proof.number.to_string(),
        "kind": proof.kind.code(),
        "fromDate": proof.from_date.to_string(),
        "toDate": proof.to_date.to_string(),
        "result": proof.result.code(),
        "differences": differences,
        "lastBlock": head.map(|(number, _)| number.to_string()),
        "root": head.map(|(_, root)| hex(&root)),
        "startedAt": proof.started_at.to_string(),
        "finishedAt": proof.finished_at.map(|at| at.to_string()),
    }))
}

/// Runs the full proof on the database of the plan.
///
/// # Errors
/// A key that is missing, a database that does not answer. Differences are no error here.
pub async fn prove(plan: &Plan) -> Result<Proven, Fault> {
    let signer = Signer::read(&plan.keys.join("prove"));
    let signer = signer.ok_or(Fault::Keys("the key of the proof"))?;
    let (proof, head) = full(plan, None).await?;
    let result = told(plan, &proof, head);
    Ok(Proven {
        succeeded: proof.result == LedgerProofResult::Succeeded,
        signed: signer.line(WORDS, &result),
    })
}

/// The full proof with the last block of the chain; nobody signs it here. A cell that nobody
/// uses has no day yet: `first` opens one.
pub(crate) async fn full(
    plan: &Plan,
    first: Option<BusinessDate>,
) -> Result<(LedgerProof, Head), Fault> {
    let known = Known::read(&plan.keys.join("public/chain"));
    let known = known.ok_or(Fault::Keys("the public keys of the chain"))?;
    let database = opened(plan, "engine", LONGEST)?;
    let mut context: Context = working(&database, LONGEST)?;
    // A proof reads the days that the ledger has stored; it opens none, so that zone and
    // closing time are not asked for.
    let zone = BusinessZone::parse("Etc/UTC").map_err(|_| Fault::Proof("the zone"))?;
    let closing = ClosingTime::parse("00:00").map_err(|_| Fault::Proof("the closing time"))?;
    let settings = Settings::new(Chart::standard(), zone, closing);
    let ledger = Ledger::new(
        Arc::new(SystemClock),
        Arc::new(SystemRandom),
        Arc::new(Arc::new(settings)),
        Arc::new(EventOutbox),
    )
    .with_chain_key(Arc::new(known));
    let stopped = |_| Fault::Proof("the ledger did not answer");
    if let Some(day) = first {
        let cause = Cause::operation("ledger.OpenDay");
        let opened = context.transaction(cause, async |tx| ledger.turn_day(tx, day).await);
        opened.await.map_err(stopped)?;
    }
    let cause = Cause::operation("ledger.StartProof");
    let number = context
        .transaction(cause, async |tx| {
            ledger
                .start_proof(tx, LedgerProofKind::Full, None, None)
                .await
        })
        .await
        .map_err(stopped)?;
    let proof = ledger.check_proof(&mut context, number).await;
    let proof = proof.map_err(stopped)?;
    let head = ledger.chain_head(&mut context).await.map_err(stopped)?;
    Ok((proof, head))
}
