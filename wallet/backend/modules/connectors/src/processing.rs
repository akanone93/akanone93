// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The whole file is checked before a line is handed over (`CNX-051`), and lines go in parts
//! with their positions, so that work goes on after a stop (`CNX-054`).

use std::collections::BTreeMap;

use kit_contract::Refusal;
use kit_db::{Cause, Context, RowId, Tx};
use kit_flow::{Boundary, Moment};
use serde_json::{Value, json};

use crate::classify::Passing;
use crate::decode::parsed;
use crate::fault::{Fault, refusal};
use crate::files::Arrived;
use crate::module::{CHECK_TIME, ConnectorModule};
use crate::outside::{FileRead, ReadFile, ReadLine};
use crate::queries::{
    AdvanceFile, EarlierLines, FileJson, FileProcessedRow, FilesIn, FindFile, PlaceFile, StartFiles,
};
use crate::records::uuid;
use crate::registry::read_json;
use crate::tell::tell;
use crate::{
    ConnectorError, ConnectorEvent, ConnectorFile, ConnectorFileProcessed, ConnectorFileRefused,
    ConnectorHandleLinesRequest, ConnectorLine, ConnectorLineFault,
};

/// Line and code of each fault.
pub(crate) type Faults = Vec<(i64, String)>;

/// The most lines of one hand-over.
const PART: usize = 500;
/// The codes of a fault of a file.
const FAULTS: [&str; 11] = [
    "limits", "checksum", "number", "count", "line", "totals", "balance", "format", "amount",
    "currency", "date",
];

/// Whether the line at this position is new or changed. Of equal lines only as many count as
/// old as the earlier file had, so that a further one with the same content takes effect.
fn is_new(hashes: &[String], earlier: &[String], line: i64) -> bool {
    let place = usize::try_from(line).unwrap_or(0);
    let Some(upto) = hashes.get(..place) else {
        return true;
    };
    let Some(hash) = upto.last() else {
        return true;
    };
    let seen = upto.iter().filter(|h| *h == hash).count();
    seen > earlier.iter().filter(|h| *h == hash).count()
}

/// The first 100 faults of a file, and what it states about itself.
fn checked(file: &Arrived<'_>, read: &FileRead, lines: usize) -> (Vec<(i64, String)>, Value) {
    let FileRead::Read(read) = read else {
        let none = json!({"size": file.size, "sha256": file.sha256, "file_number": 0,
            "previous_number": 0, "line_count": 0, "header": {}});
        return (vec![(0, "limits".to_owned())], none);
    };
    let faults = faults_of(file, read, lines);
    // A code of the program is passed on only if it is one of the list, so that no foreign
    // text reaches a record or an event (`CNX-059`).
    let faults: Vec<(i64, String)> = faults
        .into_iter()
        .map(|(line, code)| {
            let code = if FAULTS.contains(&code.as_str()) {
                code
            } else {
                "line".to_owned()
            };
            (line, code)
        })
        .collect();
    let totals = |list: &[(u64, String)]| -> Vec<Value> {
        list.iter()
            .map(|(units, currency)| {
                json!({"currencyCode": currency, "minorUnits": units.to_string()})
            })
            .collect()
    };
    let balances = |list: &[(i64, String)]| -> Option<Value> {
        let map: serde_json::Map<String, Value> =
            list.iter().map(|(u, c)| (c.clone(), json!(u))).collect();
        (!map.is_empty()).then_some(Value::Object(map))
    };
    let mut header = json!({"debit": totals(&read.total_debit),
        "credit": totals(&read.total_credit), "calculated": read.calculated});
    for (name, list) in [("opening", &read.opening), ("closing", &read.closing)] {
        if let (Some(map), Some(header)) = (balances(list), header.as_object_mut()) {
            header.insert(name.to_owned(), map);
        }
    }
    let row = json!({"size": read.size, "sha256": read.sha256, "file_number": read.file_number,
        "previous_number": read.previous_number, "line_count": read.line_count,
        "header": header});
    (faults, row)
}

/// Size, checksum, number and predecessor, count, totals, chain of balances and every line.
fn faults_of(file: &Arrived<'_>, read: &ReadFile, most: usize) -> Vec<(i64, String)> {
    let mut faults = read.faults.clone();
    let mut fault = |line: i64, code: &str| faults.push((line, code.to_owned()));
    if read.size != file.size || file.sha256.is_some_and(|sha| sha != read.sha256) {
        fault(0, "checksum");
    }
    if read.file_number <= 0 || read.previous_number != read.file_number.saturating_sub(1) {
        fault(0, "number");
    }
    if read.lines.len() > most {
        fault(0, "limits");
    }
    if usize::try_from(read.line_count) != Ok(read.lines.len()) {
        fault(0, "count");
    }
    for (place, line) in (1_i64..).zip(&read.lines) {
        if line.line != place || (line.debit.is_some() && line.credit.is_some()) {
            fault(place, "line");
        }
    }
    let debit = sums(read.lines.iter().filter_map(|l| l.debit.as_ref()));
    let credit = sums(read.lines.iter().filter_map(|l| l.credit.as_ref()));
    let stated_debit = sums(read.total_debit.iter());
    let stated_credit = sums(read.total_credit.iter());
    if debit.is_none() || credit.is_none() || debit != stated_debit || credit != stated_credit {
        fault(0, "totals");
    } else if !chained(read, debit.as_ref(), credit.as_ref()) {
        fault(0, "balance");
    }
    faults.truncate(100);
    faults
}

/// The sum per currency in smallest units; `None` if one overflows. Zero sums do not count.
fn sums<'a>(amounts: impl Iterator<Item = &'a (u64, String)>) -> Option<BTreeMap<&'a str, i128>> {
    let mut sums = BTreeMap::new();
    for (units, currency) in amounts {
        let sum: &mut i128 = sums.entry(currency.as_str()).or_default();
        *sum = sum.checked_add(i128::from(*units))?;
    }
    sums.retain(|_, sum| *sum != 0);
    Some(sums)
}

/// Opening plus credits less debits is closing, for every currency that has a balance.
fn chained(
    read: &ReadFile,
    debit: Option<&BTreeMap<&str, i128>>,
    credit: Option<&BTreeMap<&str, i128>>,
) -> bool {
    if read.opening.len() != read.closing.len() {
        return false;
    }
    if read.opening.is_empty() {
        return true;
    }
    let of = |sums: Option<&BTreeMap<&str, i128>>, currency: &str| {
        sums.and_then(|s| s.get(currency)).copied().unwrap_or(0)
    };
    let currencies = debit.into_iter().chain(credit).flat_map(BTreeMap::keys);
    let opened = |currency: &str| read.opening.iter().any(|(_, c)| c == currency);
    currencies.copied().all(opened)
        && read.opening.iter().all(|(opening, currency)| {
            let closing = read.closing.iter().find(|(_, c)| c == currency);
            let moved = of(credit, currency).checked_sub(of(debit, currency));
            let end = moved.and_then(|m| m.checked_add(i128::from(*opening)));
            closing.is_some_and(|(closing, _)| end == Some(i128::from(*closing)))
        })
}

impl ConnectorModule {
    /// What a reading says about a file, as the database takes it, with its faults.
    pub(crate) fn read_row(&self, file: &Arrived<'_>, read: &FileRead) -> (Faults, Value) {
        let most = self.ports().settings().file_lines;
        let (faults, mut row) = checked(file, read, most);
        let listed: Vec<Value> = faults
            .iter()
            .map(|(line, code)| json!({"line": line.to_string(), "code": code}))
            .collect();
        if let Some(row) = row.as_object_mut() {
            row.insert("faults".to_owned(), Value::Array(listed));
        }
        (faults, row)
    }

    /// Places a received file by what its reading says (§3.6), in the transaction that
    /// stored or found it.
    pub(crate) async fn place(
        &self,
        tx: &mut Tx<'_>,
        id: RowId,
        file: &Arrived<'_>,
        read: &FileRead,
    ) -> Result<(), Fault> {
        let (faults, row) = self.read_row(file, read);
        let word = tx.optional::<PlaceFile>((id, &row.to_string())).await?;
        let (item, refused) = match word.ok_or(Fault::Damaged)?.0.as_str() {
            "refused" => ("file_refused", true),
            "changed" => ("file_changed", false),
            "gap" => ("file_gap", false),
            _ => return Ok(()),
        };
        self.open_item(tx, file.connector, item, &uuid(id)).await?;
        if refused {
            let faults = faults
                .iter()
                .map(|(line, code)| {
                    let code = parsed(code)?;
                    Ok(ConnectorLineFault { line: *line, code })
                })
                .collect::<Result<_, Fault>>()?;
            let number = row.get("file_number").and_then(Value::as_i64);
            let event = ConnectorEvent::FileRefused(ConnectorFileRefused {
                connector_id: parsed(file.connector)?,
                kind: parsed(file.kind)?,
                file_number: number.unwrap_or(0),
                faults,
            });
            tell(tx, uuid(id), &event).await?;
        }
        Ok(())
    }

    /// Checks what staff have brought, starts what is next of its sequence, and hands the
    /// lines of each file in processing to its owner.
    ///
    /// # Errors
    /// An unavailable database.
    pub async fn process_files(&self, ctx: &mut Context) -> Result<(), Refusal<ConnectorError>> {
        self.processed(ctx).await.map_err(refusal)
    }

    async fn files_in(&self, ctx: &mut Context, state: &str) -> Result<Vec<RowId>, Fault> {
        let found = ctx.read_boxed(|rx| {
            Box::pin(async move { Ok::<_, Fault>(rx.all::<FilesIn>((state, 100)).await?) })
        });
        Ok(found.await?.into_iter().map(|r| r.0).collect())
    }

    async fn processed(&self, ctx: &mut Context) -> Result<(), Fault> {
        for id in self.files_in(ctx, "received").await? {
            self.check_brought(ctx, id).await?;
        }
        let boundary = Boundary::new("connector.Processed", "store", Moment::BeforeChange);
        self.0.boundaries.step_boundary(boundary);
        let started = ctx.transaction_boxed(Cause::operation("connector.ProcessFiles"), |tx| {
            Box::pin(async move { Ok::<_, Fault>(tx.optional::<StartFiles>(()).await?) })
        });
        started.await?;
        for id in self.files_in(ctx, "processing").await? {
            self.hand_lines(ctx, id).await?;
        }
        Ok(())
    }

    async fn check_brought(&self, ctx: &mut Context, id: RowId) -> Result<(), Fault> {
        let row = self.file_row(ctx, id).await?;
        let (connector, kind, owner, name, sha, sealed, _, _, _, size, _) = row;
        let sealed = sealed.ok_or(Fault::Damaged)?;
        let Some(read) = self.read_sealed(&connector, &kind, sealed.clone()).await else {
            return Ok(());
        };
        let file = Arrived {
            connector: &connector,
            kind: &kind,
            owner: &owner,
            name: &name,
            sha256: sha.as_deref(),
            size: u64::try_from(size).map_err(|_| Fault::Damaged)?,
            sealed: &sealed,
        };
        let (file, read) = (&file, &read);
        let boundary = Boundary::new("connector.CheckBrought", "store", Moment::BeforeChange);
        self.0.boundaries.step_boundary(boundary);
        let done = ctx.transaction_boxed(Cause::operation("connector.ProcessFiles"), |tx| {
            Box::pin(async move { self.place(tx, id, file, read).await })
        });
        done.await
    }

    async fn file_row(&self, ctx: &mut Context, id: RowId) -> Result<FileRow, Fault> {
        let found = ctx.read_boxed(|rx| {
            Box::pin(async move { Ok::<_, Fault>(rx.optional::<FindFile>((id,)).await?) })
        });
        found.await?.ok_or(Fault::Damaged)
    }

    /// Reads the file again and hands over what the owner has not stored yet.
    async fn hand_lines(&self, ctx: &mut Context, id: RowId) -> Result<(), Fault> {
        let row = self.file_row(ctx, id).await?;
        let (connector, kind, owner, _, sha, sealed, mut next, ..) = row;
        let sealed = sealed.ok_or(Fault::Damaged)?;
        let Some(FileRead::Read(read)) = self.read_sealed(&connector, &kind, sealed).await else {
            return Ok(());
        };
        // What was checked and what is handed over are the same bytes.
        if sha.as_deref() != Some(read.sha256.as_str()) {
            return Ok(());
        }
        let Some(receiver) = self.ports().lines(&owner) else {
            return Ok(());
        };
        let done = usize::try_from(next.saturating_sub(1)).map_err(|_| Fault::Damaged)?;
        let earlier = ctx.read_boxed(|rx| {
            Box::pin(async move { Ok::<_, Fault>(rx.optional::<EarlierLines>((id,)).await?) })
        });
        // Of an accepted changed file only the new and changed lines are handed over.
        let (earlier_file, earlier) = match earlier.await? {
            Some((file, hashes)) => (Some(file), hashes.unwrap_or_default()),
            None => (None, Vec::new()),
        };
        let hashes: Vec<String> = read.lines.iter().map(|l| self.line_hash(l)).collect();
        let rest = read.lines.get(done..).unwrap_or_default();
        for part in rest.chunks(PART) {
            let lines = ConnectorHandleLinesRequest {
                file_id: parsed(&uuid(id))?,
                connector_id: parsed(&connector)?,
                kind: parsed(&kind)?,
                lines: part
                    .iter()
                    .filter(|l| is_new(&hashes, &earlier, l.line))
                    .map(|l| {
                        let before = earlier_file.filter(|_| changed(&hashes, &earlier, l.line));
                        line(l, before)
                    })
                    .collect::<Result<_, _>>()?,
            };
            if !lines.lines.is_empty() {
                let stored = tokio::time::timeout(CHECK_TIME, receiver.store(lines)).await;
                if stored != Ok(true) {
                    return Ok(());
                }
            }
            let after = next.saturating_add(i64::try_from(part.len()).unwrap_or(0));
            let boundary = Boundary::new("connector.HandLines", "store", Moment::BeforeChange);
            self.0.boundaries.step_boundary(boundary);
            let moved = ctx.transaction_boxed(Cause::operation("connector.ProcessFiles"), |tx| {
                Box::pin(
                    async move { Ok::<_, Fault>(tx.run::<AdvanceFile>((id, next, after)).await?) },
                )
            });
            // Another instance has moved on; it goes on from there.
            if moved.await? == 0 {
                return Ok(());
            }
            next = after;
        }
        self.finish_file(ctx, id, &hashes).await
    }

    /// The keyed hash of a line, each part with its length in front.
    fn line_hash(&self, line: &ReadLine) -> String {
        let amount = |a: &Option<(u64, String)>| {
            a.as_ref().map_or_else(String::new, |(units, currency)| {
                format!("{units}{currency}")
            })
        };
        let parts = line
            .content
            .iter()
            .map(|p| p.reveal_for(&Passing).as_str().to_owned());
        let sized: Vec<String> = [amount(&line.debit), amount(&line.credit)]
            .into_iter()
            .chain(parts)
            .map(|part| format!("{}:{part}", part.len()))
            .collect();
        self.content_hash(sized.iter().map(String::as_str))
    }

    async fn finish_file(
        &self,
        ctx: &mut Context,
        id: RowId,
        hashes: &[String],
    ) -> Result<(), Fault> {
        let now = self.now();
        let boundary = Boundary::new("connector.FinishFile", "store", Moment::BeforeChange);
        self.0.boundaries.step_boundary(boundary);
        let done = ctx.transaction_boxed(Cause::operation("connector.ProcessFiles"), |tx| {
            Box::pin(async move {
                if tx.run::<FileProcessedRow>((id, now, hashes)).await? == 0 {
                    return Ok::<_, Fault>(());
                }
                let text = tx.optional::<FileJson>((id,)).await?.and_then(|r| r.0);
                let file: ConnectorFile = read_json(&text.ok_or(Fault::Damaged)?)?;
                let event = ConnectorEvent::FileProcessed(ConnectorFileProcessed {
                    file_id: file.id,
                    connector_id: file.connector_id,
                    kind: file.kind,
                    file_number: file.file_number,
                    count: file.line_count,
                    total_debit: file.total_debit,
                    total_credit: file.total_credit,
                });
                tell(tx, uuid(id), &event).await
            })
        });
        done.await
    }
}

type FileRow = (
    String,
    String,
    String,
    String,
    Option<String>,
    Option<Vec<String>>,
    i64,
    String,
    i64,
    i64,
    i64,
);

/// Whether the earlier file had at this position a line that the new one no longer holds, so
/// that this line replaces it.
fn changed(hashes: &[String], earlier: &[String], line: i64) -> bool {
    let place = usize::try_from(line.saturating_sub(1)).ok();
    let Some(before) = place.and_then(|p| earlier.get(p)) else {
        return false;
    };
    let count = |list: &[String]| list.iter().filter(|h| *h == before).count();
    count(hashes) < count(earlier)
}

/// A line with where its earlier value stood; the owner holds that value, the content of the
/// earlier file is gone (`CNX-085`).
fn line(read: &ReadLine, before: Option<RowId>) -> Result<ConnectorLine, Fault> {
    let statement = read.statement.as_deref();
    Ok(ConnectorLine {
        line: read.line,
        content_parts: read.content.clone(),
        statement: statement.map(parsed).transpose()?,
        earlier_file_id: before.map(|file| parsed(&uuid(file))).transpose()?,
        earlier_line: before.map(|_| read.line),
    })
}
