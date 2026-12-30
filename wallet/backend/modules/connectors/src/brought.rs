// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! A file that staff bring where no file server exists (`AddFile`). It is read before it is
//! taken in, outside any transaction, and refused at once if it fails a check, changes a known
//! file or leaves a gap; such a file is kept as a fetched one would be.

use kit_db::{Cause, Context, RowId};
use kit_flow::{Boundary, Moment};

use crate::classify::Passing;
use crate::fault::Fault;
use crate::files::{Arrived, owner_of, safe_name};
use crate::module::ConnectorModule;
use crate::outside::FileRead;
use crate::queries::{AddFile, FileSpecs, KnownFile, ReadBrought};
use crate::{AddFileRequest, ConnectorError, ConnectorFile, ConnectorFileState as State};

impl ConnectorModule {
    pub(crate) async fn added_file(
        &self,
        ctx: &mut Context,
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
        let specs = ctx.read_boxed(|rx| {
            Box::pin(async move { Ok::<_, Fault>(rx.optional::<FileSpecs>((connector,)).await?) })
        });
        let specs = specs.await?.and_then(|r| r.0);
        let specs = specs.ok_or(ConnectorError::ConnectorUnknown)?;
        let owner = owner_of(&specs, kind).ok_or(Fault::invalid("kind"))?;
        let sha = request.sha256.as_str();
        let known = ctx.read_boxed(|rx| {
            Box::pin(async move {
                let key = (connector, kind, Some(sha), name);
                Ok::<_, Fault>(rx.optional::<KnownFile>(key).await?)
            })
        });
        // The same file again is answered as the first time and is not read again.
        if let Some((id,)) = known.await? {
            return self.brought(ctx, id).await;
        }
        let sealed: Vec<String> = request
            .sealed_parts
            .iter()
            .map(|p| p.as_str().to_owned())
            .collect();
        let read = self.read_sealed(connector, kind, sealed.clone()).await;
        let read = read.ok_or(ConnectorError::NoAnswer)?;
        let file = Arrived {
            connector,
            kind,
            owner: &owner,
            name,
            sha256: Some(sha),
            size,
            sealed: &sealed,
        };
        let id = self.take_brought(ctx, by, &file, &read).await?;
        self.brought(ctx, id).await
    }

    async fn take_brought(
        &self,
        ctx: &mut Context,
        by: &str,
        file: &Arrived<'_>,
        read: &FileRead,
    ) -> Result<RowId, Fault> {
        let id = self.new_row();
        let now = self.now();
        let size = i64::try_from(file.size).map_err(|_| Fault::Damaged)?;
        let (_, facts) = self.read_row(file, read);
        let facts = facts.to_string();
        let boundary = Boundary::new("connector.TakeBrought", "store", Moment::BeforeChange);
        self.0.boundaries.step_boundary(boundary);
        let done = ctx.transaction_boxed(Cause::operation("connector.AddFile"), |tx| {
            let facts = &facts;
            Box::pin(async move {
                let row = (
                    id,
                    file.connector,
                    file.kind,
                    file.owner,
                    file.name,
                    file.sha256,
                    file.sealed,
                    now,
                    size,
                    Some(by),
                );
                tx.run::<AddFile>(row).await?;
                let word = tx.optional::<ReadBrought>((id, facts)).await?;
                if word.ok_or(Fault::Damaged)?.0 != "ok" {
                    self.place(tx, id, file, read).await?;
                }
                Ok::<_, Fault>(id)
            })
        });
        done.await
    }

    /// The file, or the refusal that its state stands for.
    async fn brought(&self, ctx: &mut Context, id: RowId) -> Result<ConnectorFile, Fault> {
        let file = self.file(ctx, &crate::records::uuid(id)).await?;
        match file.state {
            State::Refused => {
                let faults = file.faults.iter();
                Err(ConnectorError::FileInvalid {
                    lines: faults
                        .clone()
                        .filter_map(|f| u32::try_from(f.line).ok())
                        .collect(),
                    faults: faults.map(|f| f.code.clone()).collect(),
                }
                .into())
            }
            State::Changed => Err(ConnectorError::FileChanged.into()),
            State::Waiting => Err(ConnectorError::FileOutOfSequence.into()),
            _ => Ok(file),
        }
    }
}
