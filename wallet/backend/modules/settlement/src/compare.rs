// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Statements from outside and their comparison with movements and ledger (settlement.md 4.6). The
//! rules stand in the database; here is what comes from other parts, and the order of the steps.

use kit_contract::{Admitted, Caller};
use kit_db::{Context, Tx};
use kit_errors::GeneralError;
use serde_json::{Value, json};

use crate::change::{first, keep, once};
use crate::fault::{Fault, down, not_found};
use crate::module::SettlementModule;
use crate::ports::Outside;
use crate::sides::{Crossing, Day, Entry, Head, Part, Profile, Wanted};
use crate::work::{DAMAGED, change, put, text, wire};
use crate::{
    ImportStatementRequest, ImportStatementResponse, SettlementError, StartReconciliationRequest,
    StartReconciliationResponse, op,
};

/// Lines or movements of one part. A larger one is not what was asked for.
const PART: usize = 1000;

/// Two people who have signed.
pub(crate) type Signers = Option<(String, String)>;

fn head(head: &Head, origin: &str) -> Value {
    json!({"source": head.source, "accountId": head.account_id, "kind": head.kind,
        "number": head.number, "before": head.before, "version": head.version,
        "date": head.business_date, "currency": head.currency, "opening": head.opening,
        "closing": head.closing, "debit": head.total_debit, "credit": head.total_credit,
        "count": head.line_count, "from": head.covers_from.to_string(),
        "to": head.covers_to.to_string(), "calculated": head.calculated, "origin": origin,
        "hash": head.raw_hash})
}

const fn side(debit: bool) -> &'static str {
    if debit { "debit" } else { "credit" }
}

fn line(entry: &Entry) -> Value {
    json!({"position": entry.position, "externalRef": entry.external_ref,
        "requestKey": entry.request_key, "movementReference": entry.movement_reference,
        "structuredReference": entry.structured_reference, "side": side(entry.debit),
        "amount": entry.amount, "fee": entry.fee,
        "namedCurrency": entry.named.as_ref().map(|n| &n.0),
        "namedAmount": entry.named.as_ref().map(|n| n.1),
        "bookedAt": entry.booked_at.to_string(), "valueDate": entry.value_date,
        "entryCode": entry.entry_code, "reversesEntryRef": entry.reverses_entry_ref})
}

fn crossing(c: &Crossing) -> Value {
    let state = c
        .completed
        .map_or("unknown", |done| if done { "completed" } else { "failed" });
    json!({"movementId": c.movement_id, "side": side(c.debit), "accountId": c.account_id,
        "counterparty": c.counterparty, "amount": c.amount, "currency": c.currency,
        "expected": c.expected, "expectedCurrency": c.expected_currency,
        "reference": c.reference, "requestKey": c.request_key, "externalRef": c.external_ref,
        "structuredReference": c.structured_reference, "partOf": c.part_of,
        "businessDate": c.business_date, "sentAt": c.sent_at.to_string(),
        "endsAt": c.ends_at.to_string(), "state": state, "customerPaid": c.customer_paid})
}

impl<O: Outside> SettlementModule<O> {
    /// What every change of the comparison is given.
    pub(crate) fn given(&self, day: &Day) -> Value {
        let profile = match day.profile {
            Profile::Plain => "plain",
            Profile::Mirror => "mirror",
            Profile::Transit => "transit",
        };
        let accounts: Vec<&String> = day.accounts.iter().map(|a| &a.0).collect();
        json!({"at": self.clock.now().to_string(), "due": day.due.to_string(),
            "dueCharged": day.due_charged.to_string(), "rules": day.rules, "shift": day.shift_days,
            "tolerance": day.tolerance, "autoMax": day.auto_match_max, "profile": profile,
            "booked": day.booked, "accounts": accounts, "currency": day.currency,
            "lateAt": day.late_at.to_string()})
    }

    pub(crate) async fn day(&self, source: &str, date: &str) -> Result<Day, Fault> {
        let day = self.outside.day(source, date).await.ok_or_else(down)?;
        let fits = day.tolerance >= 0 && day.auto_match_max >= 0;
        if fits { Ok(day) } else { Err(DAMAGED) }
    }

    /// Takes a statement part by part, each once, however often it arrives (`STL-050`). A stop
    /// leaves whole parts, and the next try goes on behind them.
    async fn pull(
        &self,
        ctx: &mut Context,
        wanted: &Wanted,
        (by_hand, signers): (Option<&str>, &Signers),
    ) -> Result<Value, Fault> {
        let day = self.day(&wanted.source, &wanted.business_date).await?;
        let mut given = self.given(&day);
        let (source, account) = (&wanted.source, &wanted.account_id);
        put(
            &mut given,
            "watched",
            self.outside.watch_receives(source, account).await,
        );
        let mut after = 0;
        loop {
            let part = self
                .outside
                .statement(wanted, after)
                .await
                .map_err(|_| down())?;
            let part = part.ok_or_else(not_found)?;
            fits(&part, wanted, after)?;
            if by_hand.is_some_and(|hash| hash != part.head.raw_hash) {
                return Err(SettlementError::StatementNotSigned.into());
            }
            let origin = match (by_hand, part.head.by_file) {
                (Some(_), _) => "hand",
                (None, true) => "file",
                (None, false) => "call",
            };
            if let Some((one, two)) = signers.as_ref().or(part.head.accepted_by.as_ref()) {
                put(&mut given, "first", one.as_str());
                put(&mut given, "second", two.as_str());
            }
            let lines: Vec<Value> = part.entries.iter().map(line).collect();
            let request =
                json!({"head": head(&part.head, origin), "lines": lines, "last": part.last});
            let work = ("take_statement", &request, &given);
            let answer = self.note(ctx, "settlement.TakeStatement", work).await?;
            let next = part.entries.last().map(|e| e.position);
            if part.last || answer.get("complete") == Some(&Value::Bool(true)) {
                return Ok(answer);
            }
            after = next.ok_or(DAMAGED)?;
        }
    }

    /// `ImportStatement`: fetches a statement, or accepts one that two people have signed
    /// (`STL-051`). A gap is stored as an exception before it is refused (`STL-052`).
    pub(crate) async fn import(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::ImportStatement>,
        request: &ImportStatementRequest,
    ) -> Result<ImportStatementResponse, Fault> {
        let o = &once(admitted, request)?;
        if let Some(known) = self.known(ctx, "ImportStatement", o).await? {
            return Ok(known);
        }
        let staff = admitted.principal().caller() == Caller::Staff;
        let signers = match two(admitted, "wallet.settlement.import") {
            _ if request.by_hand.is_none() || !staff => None,
            Ok(two) => Some(two),
            Err(Fault::General(GeneralError::ApprovalRequired)) => None,
            Err(other) => return Err(other),
        };
        let hash = request
            .by_hand
            .as_ref()
            .map(|hand| hand.raw_hash.to_string());
        if let (Some(hand), Some(hash)) = (&request.by_hand, &hash) {
            let two = signers
                .as_ref()
                .ok_or(SettlementError::StatementNotSigned)?;
            let two = (two.0.as_str(), two.1.as_str());
            if !self
                .outside
                .signed_by_hand(hand.file_ref.as_str(), hash, two)
                .await
            {
                return Err(SettlementError::StatementNotSigned.into());
            }
        }
        let wanted = Wanted {
            source: request.source.to_string(),
            account_id: request.account_id.to_string(),
            kind: request.kind.code().to_owned(),
            business_date: request.business_date.to_string(),
            file_ref: request
                .by_hand
                .as_ref()
                .map(|hand| hand.file_ref.to_string()),
        };
        let taken = self.pull(ctx, &wanted, (hash.as_deref(), &signers)).await?;
        if taken.get("follows") != Some(&Value::Bool(true)) {
            return Err(SettlementError::StatementGap.into());
        }
        let answer = ImportStatementResponse {
            statement: wire(taken.get("statement").cloned().ok_or(DAMAGED)?)?,
        };
        self.kept(ctx, "ImportStatement", o, answer).await
    }

    /// A connector or the part `worker` has a statement: a new one, or a corrected one that two
    /// people have accepted (`STL-054`). It is kept in every level of the platform and compared by
    /// the run of its day.
    ///
    /// # Errors
    /// Why it is not taken; `BatchState` if a part did not answer. The news can come again.
    pub async fn take_statement(
        &self,
        ctx: &mut Context,
        wanted: &Wanted,
    ) -> Result<(), SettlementError> {
        match self.pull(ctx, wanted, (None, &None)).await {
            Ok(_) => Ok(()),
            Err(Fault::Own(error)) => Err(error),
            Err(_) => Err(SettlementError::BatchState),
        }
    }

    /// `StartReconciliation`: one run for each source and day; a repeat continues it (`STL-090`).
    pub(crate) async fn start_run(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::StartReconciliation>,
        request: &StartReconciliationRequest,
    ) -> Result<StartReconciliationResponse, Fault> {
        let o = once(admitted, request)?;
        if let Some(known) = first(tx, "StartReconciliation", &o).await? {
            return Ok(known);
        }
        let ask = json!({"source": request.source.as_str(),
            "businessDate": request.business_date.to_string()});
        let answer = change(tx, "start_run", &ask, &Value::Null).await?;
        let answer = wire(answer)?;
        keep(tx, "StartReconciliation", &o, &answer).await?;
        Ok(answer)
    }

    /// The run of a source and day by the schedule, as far as it can go now.
    ///
    /// # Errors
    /// `BatchState` if a part did not answer; the next try goes on from the last stored step.
    pub async fn compare(
        &self,
        ctx: &mut Context,
        source: &str,
        business_date: &str,
    ) -> Result<(), SettlementError> {
        let request = json!({"source": source, "businessDate": business_date});
        let work = ("start_run", &request, &Value::Null);
        let run = self.note(ctx, "settlement.StartReconciliation", work).await;
        let done = match run
            .as_ref()
            .map(|run| run.pointer("/run/id").and_then(Value::as_str))
        {
            Ok(Some(id)) => self.proceed(ctx, id).await,
            _ => Err(DAMAGED),
        };
        done.map_err(|_| SettlementError::BatchState)
    }

    /// Takes the movements and the statements, then runs step after step.
    pub(crate) async fn proceed(&self, ctx: &mut Context, id: &str) -> Result<(), Fault> {
        let ask = json!({"what": "runs", "run": id});
        let found = self.look_up(ctx, "due", &ask, &Value::Null).await?;
        let Some(run) = found.get(0) else {
            return Ok(());
        };
        let (source, date) = (text(run, "source")?, text(run, "date")?);
        let day = self.day(source, date).await?;
        let mut given = self.given(&day);
        self.take_crossings(ctx, run).await?;
        if text(run, "state")? == "waiting" {
            for (account, kind) in &day.accounts {
                let wanted = Wanted {
                    source: source.to_owned(),
                    account_id: account.clone(),
                    kind: kind.clone(),
                    business_date: date.to_owned(),
                    file_ref: None,
                };
                // One that is not there yet leaves the run `waiting`, and one that is refused is
                // seen as missing (STL-053).
                let _pulled = self.pull(ctx, &wanted, (None, &None)).await;
            }
        }
        let request = json!({"runId": id});
        loop {
            put(&mut given, "at", self.clock.now().to_string());
            let work = ("next_step", &request, &given);
            let answer = self.note(ctx, "settlement.Compare", work).await?;
            let state = answer.pointer("/run/state").and_then(Value::as_str);
            if state != Some("SETTLEMENT_RUN_STATE_RUNNING") {
                return Ok(());
            }
        }
    }

    async fn take_crossings(&self, ctx: &mut Context, run: &Value) -> Result<(), Fault> {
        let (id, source, date) = (text(run, "id")?, text(run, "source")?, text(run, "date")?);
        let mut after = run.get("cursor").and_then(Value::as_str).map(str::to_owned);
        let mut taken = run.get("taken") == Some(&Value::Bool(true));
        while !taken {
            let part = self.outside.crossings(source, date, after.as_deref()).await;
            let part = part.map_err(|_| down())?;
            if part.crossings.len() > PART || part.next.is_some() && part.next == after {
                return Err(DAMAGED);
            }
            let movements: Vec<Value> = part.crossings.iter().map(crossing).collect();
            let request = json!({"runId": id, "after": after, "cursor": part.next,
                "last": part.next.is_none(), "movements": movements});
            let work = ("take_crossings", &request, &Value::Null);
            let answer = self.note(ctx, "settlement.TakeCrossings", work).await?;
            taken = answer.get("taken") == Some(&Value::Bool(true));
            after = answer
                .get("cursor")
                .and_then(Value::as_str)
                .map(str::to_owned);
        }
        Ok(())
    }
}

/// Whether a part is what was asked for: another account, day or place is not taken.
fn fits(part: &Part, wanted: &Wanted, after: u32) -> Result<(), Fault> {
    let head = &part.head;
    let same = head.source == wanted.source
        && head.account_id == wanted.account_id
        && head.kind == wanted.kind
        && head.business_date == wanted.business_date;
    let places = part.entries.iter().map(|e| e.position);
    let next = (1..).filter_map(|n: u32| after.checked_add(n));
    let whole = part.entries.len() <= PART && places.zip(next).all(|(own, n)| own == n);
    if same && whole && (part.last || !part.entries.is_empty()) {
        Ok(())
    } else {
        Err(DAMAGED)
    }
}

/// Both signatures of a call of staff: two different people, a reason, and the rights.
pub(crate) fn two<P: kit_contract::Declared>(
    admitted: &Admitted<P>,
    right: &str,
) -> Result<(String, String), Fault> {
    let signed = admitted.evidence().signed();
    let signed =
        signed.filter(|_| admitted.holds(right) || admitted.holds("wallet.settlement.approve"));
    let signed = signed.ok_or(Fault::General(GeneralError::NotAllowed))?;
    let one = signed.staff().to_string();
    let other = signed.second().map(|s| s.to_string());
    let other = other.filter(|s| *s != one && signed.reason().is_some());
    let other = other.ok_or(Fault::General(GeneralError::ApprovalRequired))?;
    Ok((one, other))
}
