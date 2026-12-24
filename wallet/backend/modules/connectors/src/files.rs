// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Files from outside: fetched by the calendar or brought by hand, and checked as a whole
//! before one line is handed over (`CNX-050` to `CNX-053`, `CNX-058`).

use kit_db::{At, Cause, Context, Tx};
use kit_errors::GeneralError;
use kit_ids::Instant;
use serde_json::json;

use crate::classify::Passing;
use crate::fault::{Fault, refusal};
use crate::items::page;
use crate::module::{CHECK_TIME, ConnectorModule};
use crate::outside::{Alarm, FileRead, ListedFile, Program};
use crate::queries::{
    AddFile, ExpectFile, FileJson, FileSpecs, FileState, KnownFile, LateFiles, ListFilesQuery,
    ReceiveExpected, SkipFiles,
};
use crate::records::{row, uuid};
use crate::registry::read_json;
use crate::send::parsed;
use crate::tell::tell;
use crate::{
    AddFileRequest, ConnectorDecision as Decision, ConnectorError, ConnectorEvent, ConnectorFile,
    ConnectorFileMissing, ConnectorFileState, ListFilesRequest, ListFilesResponse,
};

/// Whether a name stays in its folder and can be shown.
pub(crate) fn safe_name(name: &str) -> bool {
    // Letters, digits, `.`, `_` and `-` only: no path, no control character, nothing that a
    // page or a shell could read as more than a name.
    let plain = |c: char| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-');
    (1..=255).contains(&name.len()) && !name.starts_with('.') && name.chars().all(plain)
}

/// A file that has arrived, before it is read.
pub(crate) struct Arrived<'a> {
    pub(crate) connector: &'a str,
    pub(crate) kind: &'a str,
    pub(crate) owner: &'a str,
    pub(crate) name: &'a str,
    pub(crate) sha256: Option<&'a str>,
    pub(crate) size: u64,
    pub(crate) sealed: &'a [String],
}

impl ConnectorModule {
    /// Creates what the calendar expects today, fetches what the external system offers,
    /// checks it, and reports what is late (`CNX-050`). Saturday and Sunday are no business
    /// days; holidays are not known here.
    ///
    /// # Errors
    /// An unavailable database.
    pub async fn fetch_due(
        &self,
        ctx: &mut Context,
        connector: &str,
    ) -> Result<(), kit_contract::Refusal<ConnectorError>> {
        self.fetched(ctx, connector).await.map_err(refusal)
    }

    async fn fetched(&self, ctx: &mut Context, connector: &str) -> Result<(), Fault> {
        let specs = ctx.read_boxed(|rx| {
            Box::pin(async move { Ok::<_, Fault>(rx.optional::<FileSpecs>((connector,)).await?) })
        });
        let Some((Some(specs), open)) = specs.await? else {
            return self.late(ctx).await;
        };
        let specs: Vec<serde_json::Value> =
            serde_json::from_str(&specs).map_err(|_| Fault::Damaged)?;
        for spec in specs {
            let text = |name: &str| spec.get(name).and_then(serde_json::Value::as_str);
            let (Some(kind), Some(owner)) = (text("kind"), text("owner")) else {
                return Err(Fault::Damaged);
            };
            let due = spec.get("due_minute").and_then(serde_json::Value::as_i64);
            let business = spec
                .get("business_days")
                .and_then(serde_json::Value::as_bool);
            let due = (due.ok_or(Fault::Damaged)?, business.unwrap_or(false));
            self.expect(ctx, (connector, kind, owner), due).await?;
            if open == Some(true) {
                self.fetch_kind(ctx, connector, kind, owner).await?;
            }
        }
        self.late(ctx).await
    }

    async fn expect(
        &self,
        ctx: &mut Context,
        (connector, kind, owner): (&str, &str, &str),
        (due, business): (i64, bool),
    ) -> Result<(), Fault> {
        let now = self.0.clock.now().unix_millis();
        let day = now.div_euclid(86_400_000);
        // Day 0 was a Thursday; 2 and 3 are Saturday and Sunday.
        let weekend = matches!(day.rem_euclid(7), 2 | 3);
        let at = day.saturating_mul(86_400_000);
        let at = at.saturating_add(due.saturating_mul(60_000));
        if (business && weekend) || now < at {
            return Ok(());
        }
        let at = Instant::from_unix_millis(at).map_err(|_| Fault::Damaged)?;
        let date = at.to_string();
        let date = date.get(..10).ok_or(Fault::Damaged)?;
        let id = self.new_row();
        let done = ctx.transaction_boxed(Cause::operation("connector.FetchFiles"), |tx| {
            Box::pin(async move {
                let row = (id, connector, kind, owner, date, At(at));
                Ok::<_, Fault>(tx.run::<ExpectFile>(row).await?)
            })
        });
        done.await.map(drop)
    }

    async fn fetch_kind(
        &self,
        ctx: &mut Context,
        connector: &str,
        kind: &str,
        owner: &str,
    ) -> Result<(), Fault> {
        let Some(program) = self.ports().program(connector) else {
            return Ok(());
        };
        let listed = program.list_files(connector.to_owned(), kind.to_owned());
        let listed = tokio::time::timeout(CHECK_TIME, listed).await;
        for file in listed.ok().flatten().unwrap_or_default() {
            self.fetch_one(ctx, &*program, (connector, kind, owner), &file)
                .await?;
        }
        Ok(())
    }

    async fn fetch_one(
        &self,
        ctx: &mut Context,
        program: &dyn Program,
        (connector, kind, owner): (&str, &str, &str),
        file: &ListedFile,
    ) -> Result<(), Fault> {
        if !safe_name(&file.name) {
            self.ports().alarm(connector, Alarm::FileName);
            return Ok(());
        }
        let sha = file.sha256.as_deref();
        if self.known(ctx, (connector, kind), sha, &file.name).await? {
            return Ok(());
        }
        let limit = self.ports().settings().file_bytes;
        let sealed = if file.size > limit {
            Vec::new()
        } else {
            let fetched = program.fetch_file(connector.to_owned(), file.name.clone());
            let Some(sealed) = tokio::time::timeout(CHECK_TIME, fetched)
                .await
                .ok()
                .flatten()
            else {
                return Ok(());
            };
            sealed
        };
        let arrived = Arrived {
            connector,
            kind,
            owner,
            name: &file.name,
            sha256: sha,
            size: file.size,
            sealed: &sealed,
        };
        // Read before it is stored, so that an unchanged repeat makes no row.
        let read = if file.size > limit {
            Some(FileRead::TooMuch)
        } else {
            self.read_sealed(connector, kind, sealed.clone()).await
        };
        let Some(read) = read else {
            return Ok(());
        };
        if let FileRead::Read(found) = &read
            && self
                .known(ctx, (connector, kind), Some(&found.sha256), &file.name)
                .await?
        {
            return Ok(());
        }
        self.take_in(ctx, &arrived, &read).await
    }

    pub(crate) async fn read_sealed(
        &self,
        connector: &str,
        kind: &str,
        sealed: Vec<String>,
    ) -> Option<FileRead> {
        let program = self.ports().program(connector)?;
        let read = program.read_file(connector.to_owned(), kind.to_owned(), sealed);
        // Reading that takes too long refuses the file as a whole (`CNX-058`).
        let taken = tokio::time::timeout(CHECK_TIME, read).await;
        taken.unwrap_or(Some(FileRead::TooMuch))
    }

    async fn known(
        &self,
        ctx: &mut Context,
        (connector, kind): (&str, &str),
        sha: Option<&str>,
        name: &str,
    ) -> Result<bool, Fault> {
        let found = ctx.read_boxed(|rx| {
            Box::pin(async move {
                let key = (connector, kind, sha, name);
                Ok::<_, Fault>(rx.optional::<KnownFile>(key).await?.is_some())
            })
        });
        found.await
    }

    /// Stores a fetched file, in the place the calendar made for it, and places it.
    async fn take_in(
        &self,
        ctx: &mut Context,
        file: &Arrived<'_>,
        read: &FileRead,
    ) -> Result<(), Fault> {
        let now = self.now();
        let id = self.new_row();
        let size = i64::try_from(file.size).map_err(|_| Fault::Damaged)?;
        let done = ctx.transaction_boxed(Cause::operation("connector.FetchFiles"), |tx| {
            Box::pin(async move {
                let (connector, kind) = (file.connector, file.kind);
                let expected = (
                    connector,
                    kind,
                    file.name,
                    file.sha256,
                    file.sealed,
                    now,
                    size,
                );
                let found = tx.optional::<ReceiveExpected>(expected).await?;
                let id = if let Some((found,)) = found {
                    found
                } else {
                    let row = (
                        id,
                        connector,
                        kind,
                        file.owner,
                        file.name,
                        file.sha256,
                        file.sealed,
                        now,
                        size,
                        None,
                    );
                    tx.run::<AddFile>(row).await?;
                    id
                };
                self.place(tx, id, file, read).await
            })
        });
        done.await
    }

    /// The calendar files that are late (`connector.fileLateAfter`).
    async fn late(&self, ctx: &mut Context) -> Result<(), Fault> {
        let before = self.now().earlier(self.ports().settings().file_late);
        let done = ctx.transaction_boxed(Cause::operation("connector.FetchFiles"), |tx| {
            Box::pin(async move {
                let late = tx.all::<LateFiles>((before, 100)).await?;
                for (id, connector, kind, expected, number) in late {
                    self.open_item(tx, &connector, "file_missing", &uuid(id))
                        .await?;
                    let event = ConnectorEvent::FileMissing(ConnectorFileMissing {
                        connector_id: parsed(&connector)?,
                        kind: parsed(&kind)?,
                        file_number: number,
                        expected_at: Instant::from_unix_millis(expected)
                            .map_err(|_| Fault::Damaged)?,
                    });
                    tell(tx, uuid(id), &event).await?;
                }
                Ok::<_, Fault>(())
            })
        });
        done.await
    }

    /// Takes a file that staff bring where no file server exists. It is read and checked as a
    /// fetched one; an unchanged repeat returns the first.
    pub(crate) async fn added_file(
        &self,
        tx: &mut Tx<'_>,
        by: &str,
        request: &AddFileRequest,
    ) -> Result<ConnectorFile, Fault> {
        let connector = request.connector_id.as_str();
        let kind = request.kind.as_str();
        let name = request.name.reveal_for(&Passing).as_str();
        if !safe_name(name) {
            return Err(Fault::invalid("name"));
        }
        let size = u64::try_from(request.size).map_err(|_| Fault::invalid("size"))?;
        if size > self.ports().settings().file_bytes {
            return Err(Fault::invalid("size"));
        }
        let specs = tx.optional::<FileSpecs>((connector,)).await?;
        let specs = specs
            .and_then(|r| r.0)
            .ok_or(ConnectorError::ConnectorUnknown)?;
        let owner = owner_of(&specs, kind).ok_or(Fault::invalid("kind"))?;
        let sha = request.sha256.as_str();
        let known = tx
            .optional::<KnownFile>((connector, kind, Some(sha), name))
            .await?;
        let id = if let Some((id,)) = known {
            id
        } else {
            let sealed: Vec<String> = request
                .sealed_parts
                .iter()
                .map(|p| p.as_str().to_owned())
                .collect();
            let id = self.new_row();
            let row = (
                id,
                connector,
                kind,
                owner.as_str(),
                name,
                Some(sha),
                &sealed[..],
                self.now(),
                request.size,
                Some(by),
            );
            tx.run::<AddFile>(row).await?;
            id
        };
        let text = tx.optional::<FileJson>((id,)).await?.and_then(|r| r.0);
        read_json(&text.ok_or(Fault::Damaged)?)
    }

    pub(crate) async fn file(
        &self,
        ctx: &mut Context,
        file_id: &str,
    ) -> Result<ConnectorFile, Fault> {
        let id = row(file_id)?;
        let found = ctx.read_boxed(|rx| {
            Box::pin(async move { Ok::<_, Fault>(rx.optional::<FileJson>((id,)).await?) })
        });
        let text = found.await?.and_then(|r| r.0);
        read_json(&text.ok_or(GeneralError::NotFound)?)
    }

    pub(crate) async fn files(
        &self,
        ctx: &mut Context,
        request: &ListFilesRequest,
    ) -> Result<ListFilesResponse, Fault> {
        let size = page(request.page_size)?;
        let after = request.page_token.as_ref().map(|t| row(t.as_str()));
        let after = after.transpose()?;
        let day = request.day.map(|d| d.to_string());
        let day = day.as_deref();
        let limit = i64::try_from(size.saturating_add(1)).map_err(|_| Fault::Damaged)?;
        let found = ctx.read_boxed(|rx| {
            Box::pin(async move {
                let filters = (
                    request
                        .connector_id
                        .as_ref()
                        .map(kit_contract::Code::as_str),
                    request.kind.as_ref().map(kit_contract::Code::as_str),
                    request.state.map(ConnectorFileState::code),
                    day,
                    after,
                    limit,
                );
                Ok::<_, Fault>(rx.all::<ListFilesQuery>(filters).await?)
            })
        });
        let mut found = found.await?;
        let more = found.len() > size;
        found.truncate(size);
        let next = found.last().filter(|_| more).map(|r| parsed(&uuid(r.0)));
        let files = found
            .iter()
            .map(|r| read_json(r.1.as_deref().ok_or(Fault::Damaged)?))
            .collect::<Result<_, _>>()?;
        Ok(ListFilesResponse {
            files,
            next_page_token: next.transpose()?,
            as_of: self.0.clock.now(),
        })
    }

    /// What a decision about a file does: skip a gap or a missing file, accept or drop a
    /// changed one.
    pub(crate) async fn file_decided(
        &self,
        tx: &mut Tx<'_>,
        subject: &str,
        decision: Decision,
    ) -> Result<u64, Fault> {
        let id = row(subject)?;
        let moved = |to, from| (id, to, from);
        Ok(match decision {
            Decision::Skip => {
                let skipped = tx.run::<SkipFiles>((id,)).await?;
                skipped.max(tx.run::<FileState>(moved("dismissed", "missing")).await?)
            }
            Decision::Accept => tx.run::<FileState>(moved("processing", "changed")).await?,
            Decision::Dismiss => tx.run::<FileState>(moved("dismissed", "changed")).await?,
            _ => 1,
        })
    }
}

/// The owner of a kind of file, as the registration names it.
pub(crate) fn owner_of(specs: &str, kind: &str) -> Option<String> {
    let specs = serde_json::from_str::<serde_json::Value>(specs).ok()?;
    let spec = specs
        .as_array()?
        .iter()
        .find(|s| s.get("kind") == Some(&json!(kind)))?;
    spec.get("owner")?.as_str().map(str::to_owned)
}
