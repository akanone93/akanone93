// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The extract for the warehouse (RPT-055 to RPT-058): one file for each data set and day
//! that the night has done, with pseudonyms only, and the deletion list. A record that arrives
//! or changes after its day goes with the next one, marked with its own day: what was counted
//! is taken back with a negative amount and counted anew (RPT-060). The files are kept
//! and leave in their order; a receiver that is unreachable holds back the later ones.

use std::collections::BTreeMap;

use kit_db::{Cause, Context};
use kit_flow::{Boundary, Moment};
use kit_ids::PartyId;
use serde_json::{Value, json};

use crate::model::{date, hex, sha256};
use crate::queries as q;
use crate::{Alert, DATA_SETS, Fault, ReportModule, Sent, WarehouseMode};

/// The version of the schema and its columns. A column is only ever added at the end; any
/// other change is a new version.
pub const EXTRACT_SCHEMA: i32 = 1;
/// The columns of the extract in their order (RPT-057).
pub const EXTRACT_COLUMNS: &str = "record,person,business_date,category,currency,amount,entry";
const DELETIONS: &str = "deletion_list";

/// The lines and their number for one data set.
type File = (String, i64);
/// The files, the last line that they hold and how many.
type Taken = (Vec<Value>, i64, u64);

fn batch(data_set: &str, day: &str, columns: &str, (lines, rows): &File) -> Value {
    let head = format!("plux.warehouse.v1|{data_set}|{day}|{EXTRACT_SCHEMA}|{rows}\n{columns}\n");
    json!({
        "data_set": data_set,
        "schema_version": EXTRACT_SCHEMA,
        "content": format!("{head}{lines}"),
        "row_count": rows,
    })
}

impl ReportModule {
    /// Records that a person was erased (`consent.dataErased`): they leave the read models
    /// and the files still held, and their pseudonym goes with the next extract (RPT-056).
    ///
    /// # Errors
    /// A database error or a store that does not answer. Saying it again is safe.
    pub async fn erased(&self, context: &mut Context, party: PartyId) -> Result<(), Fault> {
        let party = party.to_string();
        let pseudonym = self.outside.pseudonyms.of("person", &party);
        let digest = sha256(party.as_bytes());
        let now = self.now();
        context
            .transaction_boxed::<_, Fault, _>(Cause::operation("report.Erase"), |tx| {
                let (party, pseudonym, digest) = (party.clone(), pseudonym.clone(), digest.clone());
                Box::pin(async move {
                    let params = (&*party, &digest, &*pseudonym, now);
                    tx.optional::<q::Erase>(params).await?;
                    Ok(())
                })
            })
            .await?;
        self.expire(context).await?;
        Ok(())
    }

    /// Makes the files of each new day and sends what is waiting, in order.
    pub(crate) async fn warehouse(&self, context: &mut Context) -> Result<(), Fault> {
        match self.settings().warehouse_mode {
            WarehouseMode::Off => return Ok(()),
            // There is no stream; saying nothing would look like an extract.
            WarehouseMode::Stream => {
                return Err(kit_errors::GeneralError::FeatureDisabled.into());
            }
            WarehouseMode::DailyFiles => {}
        }
        let days = context
            .read_boxed::<_, Fault, _>(|rx| {
                Box::pin(async move { Ok(rx.all::<q::WarehouseDays>(()).await?) })
            })
            .await?;
        for (day,) in days {
            self.extract(context, day).await?;
        }
        while self.send_batches(context).await? {}
        Ok(())
    }

    /// Takes what no extract holds yet, up to this day.
    async fn take_late(&self, context: &mut Context, day: &str) -> Result<(), Fault> {
        loop {
            let taken = context
                .transaction_boxed::<_, Fault, _>(Cause::operation("report.TakeExtract"), |tx| {
                    let day = day.to_owned();
                    Box::pin(async move {
                        let taken = tx.optional::<q::TakeExtract>((&day,)).await?;
                        Ok(taken.map_or(0, |row| row.0))
                    })
                })
                .await?;
            if taken == 0 {
                return Ok(());
            }
        }
    }

    /// The files of each data set with what was taken, and the last line and number of lines.
    async fn files(&self, context: &mut Context, day: &str) -> Result<Taken, Fault> {
        let mut files = BTreeMap::<String, File>::new();
        for set in DATA_SETS {
            if set.code != "tax_residence" {
                files.insert(set.code.to_owned(), File::default());
            }
        }
        let (mut last, mut lines) = (0, 0_u64);
        loop {
            let rows = context
                .read_boxed::<_, Fault, _>(|rx| {
                    Box::pin(async move { Ok(rx.all::<q::ExtractLines>((last,)).await?) })
                })
                .await?;
            let more = rows.len() == 1000;
            for (n, data_set, key, party, on, category, currency, amount, entry) in rows {
                let pseudonyms = &self.outside.pseudonyms;
                let record = pseudonyms.of("record", &format!("{data_set}/{key}"));
                let person = party.map(|party| pseudonyms.of("person", &party));
                let line = format!(
                    "{record},{},{on},{category},{},{},{entry}\n",
                    person.unwrap_or_default(),
                    currency.unwrap_or_default(),
                    amount.map_or_else(String::new, |a| a.to_string()),
                );
                let file = files.entry(data_set).or_default();
                file.0.push_str(&line);
                file.1 = file.1.saturating_add(1);
                last = n;
                lines = lines.saturating_add(1);
            }
            if !more {
                let files = files.iter();
                let files = files.map(|(set, file)| batch(set, day, EXTRACT_COLUMNS, file));
                return Ok((files.collect(), last, lines));
            }
        }
    }

    /// Stores all files of one day, or none.
    async fn extract(&self, context: &mut Context, day: String) -> Result<(), Fault> {
        self.take_late(context, &day).await?;
        let (files, last, held) = self.files(context, &day).await?;
        context
            .transaction_boxed::<_, Fault, _>(Cause::operation("report.Extract"), |tx| {
                let (day, mut files) = (day.clone(), files.clone());
                Box::pin(async move {
                    let listed = tx.all::<q::Unlisted>(()).await?;
                    let listed: Vec<String> = listed.into_iter().map(|row| row.0).collect();
                    let lines = listed.join("\n") + if listed.is_empty() { "" } else { "\n" };
                    let rows = i64::try_from(listed.len()).map_err(|_| Fault::Damaged("list"))?;
                    files.push(batch(DELETIONS, &day, "person", &(lines, rows)));
                    let files = Value::Array(files).to_string();
                    if tx.run::<q::PutBatches>((&day, &files)).await? > 0 {
                        tx.run::<q::MarkListed>((&day, &listed)).await?;
                        // The lines leave only as the files hold them; if another instance took
                        // more meanwhile, nothing is stored and the next pass makes them anew.
                        if tx.run::<q::ExtractStored>((last,)).await? != held {
                            return Err(Fault::Damaged("extract"));
                        }
                    }
                    Ok(())
                })
            })
            .await
    }

    /// Sends waiting files in order and stops at the first without a receipt; true if there
    /// may be more.
    async fn send_batches(&self, context: &mut Context) -> Result<bool, Fault> {
        let rows = context
            .read_boxed::<_, Fault, _>(|rx| {
                Box::pin(async move { Ok(rx.all::<q::DueBatches>(()).await?) })
            })
            .await?;
        let more = rows.len() == 100;
        for (day, data_set, schema, content, alerted, first_try) in rows {
            let sum = hex(&sha256(&content));
            let start = sum.get(..32).unwrap_or_default();
            let reference = format!("wh.{day}.{data_set}.{schema}.{start}");
            let way = &self.outside.warehouse;
            let boundary = Boundary::new("report.SendBatches", "send", Moment::BeforeSending);
            self.boundaries.step_boundary(boundary);
            let sent = way.send(&reference, "warehouse", &content).await.checked();
            let key = (day, data_set, schema);
            let Sent::Receipt(receipt) = sent else {
                self.batch_waits(context, key, !alerted && self.waited(first_try))
                    .await?;
                return Ok(false);
            };
            context
                .transaction_boxed::<_, Fault, _>(Cause::operation("report.BatchSent"), |tx| {
                    let (key, receipt) = (key.clone(), receipt.clone());
                    Box::pin(async move {
                        let params = (&*key.0, &*key.1, key.2, &*receipt);
                        tx.run::<q::BatchSent>(params).await?;
                        Ok(())
                    })
                })
                .await?;
        }
        Ok(more)
    }

    async fn batch_waits(
        &self,
        context: &mut Context,
        key: (String, String, i32),
        late: bool,
    ) -> Result<(), Fault> {
        if late {
            let alert = Alert::WarehouseNoReceipt(date(&key.0)?);
            self.outside.alerts.raise(alert).await?;
        }
        let now = self.now();
        context
            .transaction_boxed::<_, Fault, _>(Cause::operation("report.BatchTried"), |tx| {
                let key = key.clone();
                Box::pin(async move {
                    let params = (&*key.0, &*key.1, key.2, now, late);
                    tx.run::<q::BatchTried>(params).await?;
                    Ok(())
                })
            })
            .await
    }
}
