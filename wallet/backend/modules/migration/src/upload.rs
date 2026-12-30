// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Files come in parts and are kept sealed (MIG-016). The name of a file is never taken
//! from the caller: it is the run, the object type and the number of the upload.

use kit_contract::{Admitted, FilePart};
use kit_db::{Cause, Context, RowId, Tx};
use kit_errors::GeneralError;
use kit_flow::{Boundary, Moment};

use crate::common::{Run, locked, row_of, view};
use crate::fault::{DAMAGED, Fault};
use crate::module::MigrationModule;
use crate::once::Once;
use crate::queries::{
    AddPart, AddUpload, DropParts, ExtendUpload, LastUpload, Parts, SetFile, SetState,
};
use crate::secrets::{Keys, sha256};
use crate::templates::{VERSION, has_card_number, template};
use crate::{MigrationError, UploadFileRequest, UploadFileResponse, op};

const SIGNS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

fn decode(text: &str) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    let (mut bits, mut held) = (0_u32, 0_u32);
    for sign in text.trim_end_matches('=').bytes() {
        let value = SIGNS.iter().position(|s| *s == sign)?;
        bits = (bits << 6) | u32::try_from(value).ok()?;
        held = held.checked_add(6)?;
        if let Some(rest) = held.checked_sub(8) {
            held = rest;
            out.push(u8::try_from((bits >> held) & 0xff).ok()?);
            bits &= (1_u32 << held).wrapping_sub(1);
        }
    }
    (bits == 0 && held < 6).then_some(out)
}

/// The upload that a part belongs to.
struct Upload {
    run: RowId,
    object_type: &'static str,
    number: i32,
    size: i64,
    sha256: String,
    received: i64,
}

impl Upload {
    fn place(&self, position: i32) -> String {
        format!(
            "part:{:?}:{}:{}:{position}",
            self.run, self.object_type, self.number
        )
    }
}

/// The content of a complete upload.
pub(crate) async fn content(
    keys: &Keys,
    tx: &mut Tx<'_>,
    run: RowId,
    object_type: &'static str,
    number: i32,
) -> Result<Option<Vec<u8>>, Fault> {
    let upload = Upload {
        run,
        object_type,
        number,
        size: 0,
        sha256: String::new(),
        received: 0,
    };
    let mut all = Vec::new();
    for (position, sealed) in tx.all::<Parts>((run, object_type, number)).await? {
        let Some(sealed) = sealed else {
            return Ok(None);
        };
        all.append(&mut keys.open(&upload.place(position), &sealed)?);
    }
    Ok(Some(all))
}

impl MigrationModule {
    pub(crate) async fn upload(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::UploadFile>,
        request: UploadFileRequest,
    ) -> Result<UploadFileResponse, Fault> {
        let once = Once::of(&self.keys, admitted, &request, request.part.position)?;
        let id = row_of(request.run_id);
        let (_, object_type, _) =
            template(request.object_type.as_str()).ok_or(Fault::invalid("objectType"))?;
        if request.template_version != VERSION {
            return Err(Fault::invalid("templateVersion"));
        }
        let bytes = decode(request.part.content.as_str())
            .filter(|bytes| !bytes.is_empty())
            .ok_or(Fault::invalid("part.content"))?;
        let cause = Cause::operation("migration.UploadFile");
        let boundary = Boundary::new("migration.Upload", "store", Moment::BeforeChange);
        self.boundaries.step_boundary(boundary);
        ctx.transaction_boxed(cause, |tx| {
            let (once, part, bytes) = (once.clone(), &request.part, &bytes);
            Box::pin(async move {
                if let Some(first) = once.answer(tx).await? {
                    return Ok(Ok(first));
                }
                let run = locked(tx, id).await?;
                run.require(&["prepared", "checked", "trial"])?;
                if !run.object_types.split(',').any(|t| t == object_type) {
                    return Err(Fault::invalid("objectType"));
                }
                let upload = self.accept_part(tx, id, object_type, part, bytes).await?;
                if object_type == "card" && has_card_number(object_type, bytes) {
                    return refused(tx, &upload).await;
                }
                let complete = upload.received == upload.size;
                if complete {
                    let all = content(&self.keys, tx, id, object_type, upload.number).await?;
                    let all = all.ok_or(DAMAGED)?;
                    if sha256(&all) != upload.sha256 {
                        return Err(Fault::invalid("part.head.sha256"));
                    }
                    if has_card_number(object_type, &all) {
                        return refused(tx, &upload).await;
                    }
                    complete_file(tx, &run, &upload).await?;
                }
                let received_bytes = upload.received;
                let run = view(tx, id).await?;
                let answer = UploadFileResponse {
                    received_bytes,
                    complete,
                    run,
                };
                once.keep(tx, answer).await.map(Ok)
            })
        })
        .await?
    }

    /// Stores one part: the first starts a new upload, the others follow in order.
    async fn accept_part(
        &self,
        tx: &mut Tx<'_>,
        run: RowId,
        object_type: &'static str,
        part: &FilePart,
        bytes: &[u8],
    ) -> Result<Upload, Fault> {
        let length = i64::try_from(bytes.len()).map_err(|_| Fault::invalid("part.content"))?;
        let last = tx.optional::<LastUpload>((run, object_type)).await?;
        let position = i32::try_from(part.position).map_err(|_| Fault::invalid("part.position"))?;
        let upload = if let Some(head) = &part.head {
            if position != 0 {
                return Err(Fault::invalid("part.head"));
            }
            // A packed file is not opened, so nothing can grow without end.
            if head.media_type.as_str() != "text/csv" {
                return Err(Fault::invalid("part.head.mediaType"));
            }
            if head.kind.as_str() != "migration_file" {
                return Err(Fault::invalid("part.head.kind"));
            }
            let most = self.settings.max_file_bytes();
            let size = i64::try_from(head.size_bytes).ok();
            let size = size.filter(|_| head.size_bytes <= most);
            let size = size.ok_or(Fault::invalid("part.head.sizeBytes"))?;
            if length > size {
                return Err(Fault::invalid("part.content"));
            }
            let number = last.map_or(0, |row| row.0).checked_add(1).ok_or(DAMAGED)?;
            let sha256 = head.sha256.as_str().to_string();
            let version = i32::try_from(VERSION).map_err(|_| DAMAGED)?;
            let params = (
                run,
                object_type,
                number,
                version,
                size,
                &*sha256,
                length,
                length == size,
            );
            tx.run::<AddUpload>(params).await?;
            Upload {
                run,
                object_type,
                number,
                size,
                sha256,
                received: length,
            }
        } else {
            let (number, _, size, sha256, received, parts, done) =
                last.ok_or(Fault::invalid("part.head"))?;
            if done || position != parts {
                return Err(Fault::invalid("part.position"));
            }
            let received = received.checked_add(length).filter(|all| *all <= size);
            let received = received.ok_or(Fault::invalid("part.content"))?;
            let params = (run, object_type, number, received, received == size);
            tx.run::<ExtendUpload>(params).await?;
            Upload {
                run,
                object_type,
                number,
                size,
                sha256,
                received,
            }
        };
        let sealed = self.keys.seal(&upload.place(position), bytes)?;
        let params = (
            run,
            object_type,
            upload.number,
            position,
            length,
            &sealed[..],
        );
        tx.run::<AddPart>(params).await?;
        Ok(upload)
    }
}

/// A file with a card number is removed, and the removal is committed (MIG-035).
async fn refused(
    tx: &mut Tx<'_>,
    upload: &Upload,
) -> Result<Result<UploadFileResponse, Fault>, Fault> {
    let params = (upload.run, upload.object_type, upload.number);
    tx.run::<DropParts>(params).await?;
    Ok(Err(Fault::Own(MigrationError::CardDataRefused)))
}

/// The file of this object type is now this upload; a checked run is prepared again.
async fn complete_file(tx: &mut Tx<'_>, run: &Run, upload: &Upload) -> Result<(), Fault> {
    let version = i32::try_from(VERSION).map_err(|_| DAMAGED)?;
    let reference = upload.place(0);
    let params = (
        upload.run,
        upload.object_type,
        version,
        &*reference,
        &*upload.sha256,
        upload.size,
    );
    tx.run::<SetFile>(params).await.map_err(|error| {
        error
            .general()
            .map_or(Fault::General(GeneralError::NotAllowed), Fault::General)
    })?;
    if run.state != "prepared" {
        tx.run::<SetState>((upload.run, "prepared", None)).await?;
    }
    Ok(())
}
