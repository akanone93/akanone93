// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Exports and assisted service (`OPS-076`, `OPS-100` to `OPS-102`, `OPS-105`).

use std::sync::PoisonError;

use kit_contract::{
    Admitted, Approval, Code, Declared, FileHead, FilePart, Hash, PartContent, Principal, Token,
    Wire,
};
use kit_db::{Cause, Context, RowId, Tx};
use kit_errors::GeneralError;
use kit_flow::{Boundary, Moment};
use kit_ids::{Instant, PartyId};

use crate::entry::Entry;
use crate::fault::{DAMAGED, Fault};
use crate::files::{Sheet, base64, hex, table};
use crate::help::HELP;
use crate::module::OpsModule;
use crate::once::{Once, row};
use crate::peers::Peers;
use crate::queries::{
    AddDownload, AddExport, AddPresence, AuditRows, ExpireExports, ListExportRows, ReadExport,
    ReadView,
};
use crate::view::{staff_of, uuid};
use crate::{
    ConfirmPresenceRequest, ConfirmPresenceResponse, DownloadExportRequest, DownloadExportResponse,
    GetExportRequest, GetExportResponse, ListExportsRequest, ListExportsResponse, OpsError,
    OpsEvent, OpsExport, OpsExportProduced, OpsExportState, OpsPresence, RequestExportRequest,
    RequestExportResponse, op,
};

const EXPORT: &str = "ops.RequestExport";
const LARGEST: usize = 1_048_576;

type Listed = (RowId, String, String, i32, bool, i64);

fn export_of(found: Listed) -> Result<OpsExport, Fault> {
    let (id, _, kind, rows, ready, expires) = found;
    Ok(OpsExport {
        export_id: uuid(*id.as_bytes())?,
        kind: Code::parse(&kind).map_err(|_| DAMAGED)?,
        rows: u64::try_from(rows).map_err(|_| DAMAGED)?,
        state: if ready {
            OpsExportState::Ready
        } else {
            OpsExportState::Expired
        },
        expires_at: Some(Instant::from_unix_millis(expires).map_err(|_| DAMAGED)?),
    })
}

fn holds(principal: &Principal, right: &str) -> bool {
    principal
        .evidence()
        .signed()
        .is_some_and(|signed| signed.holds(right))
}

impl<P: Peers> OpsModule<P> {
    /// The class that a second person has signed, or 0 for one person alone (`OPS-101`).
    async fn signed_class<O: Declared>(
        &self,
        admitted: &Admitted<O>,
        change: Option<&str>,
    ) -> Result<i16, Fault> {
        let principal = admitted.principal();
        let person = staff_of(principal)?;
        let second = principal
            .evidence()
            .signed()
            .and_then(kit_contract::Signed::second);
        match (second, change) {
            (Some(second), Some(change)) if second != person => {
                Ok(self.peers.change_class(principal, change).await?)
            }
            _ => Ok(0),
        }
    }

    /// The entries of the audit log that are open to all holders of the right.
    async fn audit_sheet(&self, context: &mut Context, max: i64) -> Result<Sheet, Fault> {
        let rows = context
            .read_boxed(|rx| {
                Box::pin(async move { Ok::<_, Fault>(rx.all::<AuditRows>((max,)).await?) })
            })
            .await?;
        let header = ["id", "at_ms", "actor", "action", "result", "subjects"];
        Ok(Sheet {
            header: header.map(str::to_owned).to_vec(),
            rows: rows
                .into_iter()
                .map(|(id, at, actor, action, result, subjects)| {
                    vec![
                        id,
                        at.to_string(),
                        actor,
                        action,
                        result,
                        subjects.join(" "),
                    ]
                })
                .collect(),
            persons: 0,
        })
    }

    /// The rows, after the rights and signatures that their kind and size ask.
    async fn gathered(
        &self,
        context: &mut Context,
        admitted: &Admitted<op::RequestExport>,
        request: &RequestExportRequest,
    ) -> Result<Sheet, Fault> {
        let principal = admitted.principal();
        let audit = request.kind.as_str() == "audit";
        let right = if audit {
            "wallet.ops.audit.export"
        } else {
            "wallet.ops.export"
        };
        if !holds(principal, right) {
            return Err(Fault::General(GeneralError::NotAllowed));
        }
        // Names and numbers of people ask for the right of `parties` as well (its §10).
        if request.personal_columns && !holds(principal, "wallet.party.export") {
            return Err(Fault::General(GeneralError::NotAllowed));
        }
        // No column of the package is personal, and no filter widens it.
        let help = request.kind.as_str() == HELP;
        if help && (request.personal_columns || !request.filters.is_empty()) {
            let field = "filters";
            return Err(Fault::General(GeneralError::InvalidRequest { field }));
        }
        if audit || help || request.personal_columns {
            let two = [Approval::FourEyes, Approval::Reason];
            admitted.demand(&two).map_err(Fault::General)?;
        }
        let change = request.change_id.map(|c| c.to_string());
        let class = self.signed_class(admitted, change.as_deref()).await?;
        let unsigned = Fault::General(GeneralError::ApprovalRequired);
        if (audit && class < 3) || ((help || request.personal_columns) && class < 2) {
            return Err(unsigned);
        }
        let max = self.peers.export_max_rows().clamp(1, 100_000);
        let sheet = if audit {
            self.audit_sheet(context, i64::from(max).saturating_add(1))
                .await?
        } else if help {
            self.help_sheet(context, principal).await?
        } else {
            let (kind, filters) = (&request.kind, &request.filters);
            let personal = request.personal_columns;
            self.peers.rows(principal, kind, filters, personal).await?
        };
        if sheet.rows.len() > usize::try_from(max).unwrap_or(0) {
            return Err(Fault::General(GeneralError::InvalidRequest {
                field: "filters",
            }));
        }
        if sheet.persons > self.peers.persons_step() && class < 3 {
            return Err(Fault::General(GeneralError::ApprovalRequired));
        }
        Ok(sheet)
    }

    pub(crate) async fn export_request(
        &self,
        context: &mut Context,
        admitted: &Admitted<op::RequestExport>,
        request: RequestExportRequest,
    ) -> Result<RequestExportResponse, Fault> {
        let principal = admitted.principal();
        let person = staff_of(principal)?;
        let once = Once::of(&*self.peers, admitted, &request)?;
        let boundary = Boundary::new("ops.ExportRequest", "store2", Moment::BeforeChange);
        self.boundaries.step_boundary(boundary);
        let kept = context
            .transaction_boxed(Cause::operation(EXPORT), |tx| {
                let once = once.clone();
                Box::pin(async move { once.answer::<RequestExportResponse>(tx).await })
            })
            .await?;
        if let Some(first) = kept {
            return Ok(first);
        }
        let sheet = self.gathered(context, admitted, &request).await?;
        let staff = person.to_string();
        let now = self.clock.now().unix_millis().to_string();
        let file = table(&sheet, &staff, &now);
        if file.len() > LARGEST {
            let field = "filters";
            return Err(Fault::General(GeneralError::InvalidRequest { field }));
        }
        let id = RowId::new(self.fresh());
        let export_id = uuid(*id.as_bytes())?;
        let sealed = self.peers.seal(id.as_bytes(), &file);
        let digest = self.peers.digest(&file).to_vec();
        let rows = i32::try_from(sheet.rows.len()).map_err(|_| DAMAGED)?;
        let size = i64::try_from(file.len()).map_err(|_| DAMAGED)?;
        let life = i64::from(self.peers.export_lifetime_seconds().clamp(3_600, 604_800));
        let entry = self
            .entry(principal, EXPORT, None)
            .subject(&export_id)
            .reason(request.reason.as_str());
        let kind = request.kind.clone();
        let boundary = Boundary::new("ops.ExportRequest", "store", Moment::BeforeChange);
        self.boundaries.step_boundary(boundary);
        context
            .transaction_boxed(Cause::operation(EXPORT), |tx| {
                let (once, entry, kind) = (once.clone(), entry.clone(), kind.clone());
                let (staff, export_id) = (staff.clone(), export_id.clone());
                let (sealed, digest) = (sealed.clone(), digest.clone());
                Box::pin(async move {
                    if let Some(first) = once.answer(tx).await? {
                        return Ok(first);
                    }
                    let values = (
                        id,
                        &*staff,
                        kind.as_str(),
                        rows,
                        &sealed[..],
                        &digest[..],
                        size,
                        life,
                    );
                    let added = tx.optional::<AddExport>(values).await?;
                    let (expires,) = added.ok_or(DAMAGED)?;
                    entry.write(tx).await?;
                    let event = OpsExportProduced {
                        export_id: export_id.clone(),
                        staff_id: person,
                        row_count: u64::try_from(rows).map_err(|_| DAMAGED)?,
                    };
                    let subject = export_id.to_string();
                    let event = OpsEvent::ExportProduced(event);
                    kit_events::write(tx, &subject, &event).await?;
                    let found = (id, staff.clone(), kind.to_string(), rows, true, expires);
                    let answer = RequestExportResponse {
                        export: export_of(found)?,
                    };
                    once.keep(tx, Some(&answer.write().to_string())).await?;
                    Ok::<_, Fault>(answer)
                })
            })
            .await
    }

    pub(crate) async fn export_list(
        &self,
        context: &mut Context,
        admitted: &Admitted<op::ListExports>,
        request: ListExportsRequest,
    ) -> Result<ListExportsResponse, Fault> {
        let principal = admitted.principal();
        let staff = staff_of(principal)?.to_string();
        let others = holds(principal, "wallet.ops.export.approve");
        let invalid = Fault::General(GeneralError::InvalidRequest { field: "cursor" });
        let after = match &request.cursor {
            Some(cursor) => row(cursor.as_str()).ok_or(invalid)?,
            None => RowId::new([0; 16]),
        };
        let rows = context
            .read_boxed(|rx| {
                let staff = staff.clone();
                Box::pin(async move {
                    let values = (&*staff, others, after);
                    Ok::<_, Fault>(rx.all::<ListExportRows>(values).await?)
                })
            })
            .await?;
        let next = rows.get(49).map(|r| uuid(*r.0.as_bytes())).transpose()?;
        let next_cursor = next
            .map(|id| Token::parse(&id.to_string()).map_err(|_| DAMAGED))
            .transpose()?;
        Ok(ListExportsResponse {
            exports: rows.into_iter().map(export_of).collect::<Result<_, _>>()?,
            next_cursor,
        })
    }

    pub(crate) async fn export_get(
        &self,
        context: &mut Context,
        admitted: &Admitted<op::GetExport>,
        request: GetExportRequest,
    ) -> Result<GetExportResponse, Fault> {
        let principal = admitted.principal();
        let staff = staff_of(principal)?.to_string();
        let id = row(&request.export_id.to_string()).ok_or(DAMAGED)?;
        let found = context
            .read_boxed(|rx| {
                Box::pin(async move { Ok::<_, Fault>(rx.optional::<ReadExport>((id,)).await?) })
            })
            .await?;
        let others = holds(principal, "wallet.ops.export.approve");
        let found = found
            .filter(|f| others || f.1 == staff)
            .ok_or(Fault::General(GeneralError::NotFound))?;
        let (id, owner, kind, rows, ready, expires, ..) = found;
        Ok(GetExportResponse {
            export: export_of((id, owner, kind, rows, ready, expires))?,
        })
    }

    /// A refused download rolls its transaction back; its entry is written by the next round
    /// of the own work.
    fn refuse_download(&self, entry: Entry) -> Fault {
        let mut waiting = self
            .unwritten
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if waiting.len() < 1_000 {
            waiting.push(entry.refused("WLT-2518"));
        }
        Fault::Own(OpsError::ExportNotAvailable)
    }

    pub(crate) async fn export_download(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::DownloadExport>,
        request: DownloadExportRequest,
    ) -> Result<DownloadExportResponse, Fault> {
        let principal = admitted.principal();
        let staff = staff_of(principal)?.to_string();
        // The answer holds the data, so none is kept: a repeat reads and records again.
        Once::of(&*self.peers, admitted, &request)?
            .mark_only(tx)
            .await?;
        let id = row(&request.export_id.to_string()).ok_or(DAMAGED)?;
        let entry = self
            .entry(principal, "ops.DownloadExport", None)
            .subject(&request.export_id)
            .reason(request.reason.as_str());
        let found = tx.optional::<ReadExport>((id,)).await?;
        let Some((_, _, _, _, true, _, Some(sealed), digest, size)) =
            found.filter(|f| f.1 == staff)
        else {
            return Err(self.refuse_download(entry));
        };
        let values = (RowId::new(self.fresh()), id, &*staff);
        if tx.run::<AddDownload>(values).await? != 1 {
            return Err(self.refuse_download(entry));
        }
        entry.write(tx).await?;
        let file = self.peers.open(id.as_bytes(), &sealed).ok_or(DAMAGED)?;
        if self.peers.digest(&file)[..] != digest[..] {
            return Err(DAMAGED);
        }
        let code = |text: &str| Code::parse(text).map_err(|_| DAMAGED);
        Ok(DownloadExportResponse {
            file: FilePart {
                position: 0,
                content: PartContent::parse(&base64(&file)).map_err(|_| DAMAGED)?,
                head: Some(FileHead {
                    kind: code("csv")?,
                    media_type: code("text/csv")?,
                    size_bytes: u64::try_from(size).map_err(|_| DAMAGED)?,
                    sha256: Hash::parse(&hex(&digest)).map_err(|_| DAMAGED)?,
                }),
            },
        })
    }

    /// Deletes files past their time and writes the entries of refused downloads.
    pub(crate) async fn end_exports(&self, context: &mut Context) -> Result<(), Fault> {
        let refused = {
            let mut waiting = self
                .unwritten
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            std::mem::take(&mut *waiting)
        };
        for entry in refused {
            self.log(context, entry).await?;
        }
        let boundary = Boundary::new("ops.EndExports", "store", Moment::BeforeChange);
        self.boundaries.step_boundary(boundary);
        context
            .transaction_boxed(Cause::job("ops.ExpireExports"), |tx| {
                Box::pin(async move {
                    tx.run::<ExpireExports>(()).await?;
                    Ok::<_, Fault>(())
                })
            })
            .await
    }

    pub(crate) async fn presence_confirm(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::ConfirmPresence>,
        request: ConfirmPresenceRequest,
    ) -> Result<ConfirmPresenceResponse, Fault> {
        let once = Once::of(&*self.peers, admitted, &request)?;
        if let Some(first) = once.answer(tx).await? {
            return Ok(first);
        }
        let principal = admitted.principal();
        let person = staff_of(principal)?.to_string();
        let id = row(&request.view_id.to_string()).ok_or(DAMAGED)?;
        let found = tx.optional::<ReadView>((id, &person)).await?;
        let found = found.ok_or(Fault::General(GeneralError::NotFound))?;
        if found.5 != "open" {
            return Err(Fault::Own(OpsError::ViewExpired));
        }
        let party = PartyId::parse(&found.0).map_err(|_| DAMAGED)?;
        let method = match request.method {
            OpsPresence::AppCode => "app_code",
            OpsPresence::DocumentNumber => "document_number",
        };
        let right = self
            .peers
            .presence(principal, party, method, &request.value)
            .await?;
        if !right {
            return Err(Fault::Own(OpsError::CustomerNotPresent));
        }
        let added = tx.optional::<AddPresence>((id, method)).await?;
        let (at,) = added.ok_or(DAMAGED)?;
        let entry = self
            .entry(principal, "ops.ConfirmPresence", None)
            .party(Some(party))
            .reason(request.reason.as_str());
        entry.subject(&request.view_id).write(tx).await?;
        let answer = ConfirmPresenceResponse {
            confirmed_at: Instant::from_unix_millis(at).map_err(|_| DAMAGED)?,
        };
        once.keep(tx, Some(&answer.write().to_string())).await?;
        Ok(answer)
    }
}
