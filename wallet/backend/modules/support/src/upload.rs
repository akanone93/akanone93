// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Files and voice messages (SUP-014, SUP-015): taken in parts, checked against their content
//! and kept sealed until the scanner has spoken. No operation gives one out.

use aws_lc_rs::digest::{SHA256, digest};
use kit_contract::{Admitted, FileHead};
use kit_db::{RowId, Tx};

use crate::content::{kind_of, media_of, named, opus_millis};
use crate::convo::{Written, owner, row_of, uuid};
use crate::fault::Fault;
use crate::once::Once;
use crate::queries::{
    CompleteFile, CountFiles, FindUpload, InsertAttachment, PartSizes, Parts, PutPart, SetHead,
    UploadRow,
};
use crate::{
    Ports, Settings, SupportAttachment, SupportAttachmentKind, SupportAuthor, SupportError,
    SupportMediaType, SupportModule, SupportScan, UploadFileRequest, UploadFileResponse, op,
};

/// Bytes of one part, and the last position a part can have.
const PART_BYTES: usize = 1 << 20;
const LAST_PART: i32 = 31;

const REFUSED: Fault = Fault::Own(SupportError::FileNotAccepted);

/// Base64 with padding.
pub(crate) fn to_base64(bytes: &[u8]) -> String {
    const SIGNS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().saturating_mul(2));
    for chunk in bytes.chunks(3) {
        let pool = (0..3).fold(0_u32, |pool, at| {
            pool.wrapping_shl(8) | u32::from(chunk.get(at).copied().unwrap_or(0))
        });
        for (at, shift) in [18_u32, 12, 6, 0].into_iter().enumerate() {
            let sign = usize::try_from(pool.wrapping_shr(shift) & 63).ok();
            let sign = sign
                .and_then(|s| SIGNS.get(s))
                .filter(|_| at <= chunk.len());
            out.push(sign.map_or('=', |s| char::from(*s)));
        }
    }
    out
}

/// The bytes of a Base64 text.
pub(crate) fn from_base64(text: &str) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    let (mut held, mut bits) = (0_u32, 0_u32);
    for byte in text.trim_end_matches('=').bytes() {
        let value = match byte {
            b'A'..=b'Z' => byte.checked_sub(b'A')?,
            b'a'..=b'z' => byte.checked_sub(b'a')?.checked_add(26)?,
            b'0'..=b'9' => byte.checked_sub(b'0')?.checked_add(52)?,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        };
        held = (held.wrapping_shl(6) | u32::from(value)) & 0x00ff_ffff;
        bits = bits.saturating_add(6);
        if bits >= 8 {
            bits = bits.saturating_sub(8);
            out.push(u8::try_from(held.wrapping_shr(bits) & 0xff).ok()?);
        }
    }
    Some(out)
}

/// What the first part says, if the settings allow it and the content shows the same type.
fn accepted(
    head: &FileHead,
    content: &[u8],
    settings: &Settings,
) -> Result<(SupportMediaType, i64, Vec<u8>), Fault> {
    let media = media_of(content).ok_or(REFUSED)?;
    let kind = SupportAttachmentKind::of(head.kind.as_str());
    let size = head.size_bytes;
    let fits = head.media_type.as_str() == named(media)
        && kind == Some(kind_of(media))
        && size > 0
        && size <= settings.file_max_bytes;
    let size = i64::try_from(size).ok().filter(|_| fits).ok_or(REFUSED)?;
    let hex = head.sha256.as_str().as_bytes();
    let sha = hex.as_chunks::<2>().0.iter().map(|pair| {
        let text = core::str::from_utf8(pair).ok()?;
        u8::from_str_radix(text, 16).ok()
    });
    let sha: Option<Vec<u8>> = sha.collect();
    Ok((media, size, sha.ok_or(REFUSED)?))
}

impl<P: Ports> SupportModule<P> {
    pub(crate) async fn upload_file_now(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::UploadFile>,
        request: UploadFileRequest,
    ) -> Result<UploadFileResponse, Fault> {
        let position = i32::try_from(request.part.position).ok();
        let position = position.filter(|p| *p <= LAST_PART).ok_or(REFUSED)?;
        let once = Once::of(&self.keys, admitted, &request, position)?;
        if let Some(first) = once.first(&self.keys, tx).await? {
            return Ok(first);
        }
        let settings = self.settings().await?;
        let (owner, _) = owner(admitted.principal())?;
        let id = request.conversation_id;
        let row = self.locked(tx, id, Some(&owner), &settings).await?;
        crate::convo::writable_now(&row)?;
        let content = from_base64(request.part.content.as_str())
            .filter(|c| !c.is_empty() && c.len() <= PART_BYTES)
            .ok_or(REFUSED)?;
        let file = self.upload_of(tx, row_of(id), once.key, &settings).await?;
        self.take_part(tx, &settings, &file, position, &content, &request)
            .await?;
        let attachment = self.assemble(tx, &settings, row_of(id), &file, once.key);
        let attachment = attachment.await?;
        let answer = UploadFileResponse {
            complete: attachment.is_some(),
            attachment,
        };
        once.keep_about(&self.keys, tx, row_of(id), &answer).await?;
        Ok(answer)
    }

    /// The upload of this key, begun if there is none and the case has room for a file.
    async fn upload_of(
        &self,
        tx: &mut Tx<'_>,
        conversation: RowId,
        key: RowId,
        settings: &Settings,
    ) -> Result<UploadRow, Fault> {
        if let Some(found) = tx.optional::<FindUpload>((conversation, key)).await? {
            return match found.1.as_str() {
                "uploading" => Ok(found),
                "rejected" => Err(SupportError::FileUnsafe.into()),
                _ => Err(REFUSED),
            };
        }
        let files = tx.optional::<CountFiles>((conversation,)).await?;
        if files.map_or(i64::MAX, |f| f.0) >= i64::from(settings.files_per_case) {
            return Err(REFUSED);
        }
        let id = self.new_row();
        tx.run::<InsertAttachment>((id, conversation, key)).await?;
        Ok((id, "uploading".to_owned(), None, None, None, None))
    }

    /// Keeps one part, sealed. Together the parts are never above the limit.
    async fn take_part(
        &self,
        tx: &mut Tx<'_>,
        settings: &Settings,
        file: &UploadRow,
        position: i32,
        content: &[u8],
        request: &UploadFileRequest,
    ) -> Result<(), Fault> {
        let mut size = file.4.and_then(|s| u64::try_from(s).ok());
        match (&request.part.head, position) {
            (Some(head), 0) => {
                let (media, bytes, sha) = accepted(head, content, settings)?;
                let kind = kind_of(media).code();
                tx.run::<SetHead>((file.0, kind, media.code(), bytes, &sha))
                    .await?;
                size = u64::try_from(bytes).ok();
            }
            (None, 1..) => {}
            _ => return Err(REFUSED),
        }
        let stored = tx.all::<PartSizes>((file.0,)).await?;
        if stored.iter().any(|p| p.0 == position) {
            return Err(REFUSED);
        }
        let total: u64 = stored.iter().filter_map(|p| u64::try_from(p.1).ok()).fold(
            u64::try_from(content.len()).unwrap_or(u64::MAX),
            u64::saturating_add,
        );
        if total > size.unwrap_or(settings.file_max_bytes) {
            return Err(REFUSED);
        }
        let row = self.new_row();
        let sealed = self.keys.seal(row, content)?;
        let bytes = i32::try_from(content.len()).map_err(|_| REFUSED)?;
        tx.run::<PutPart>((file.0, position, row, bytes, &sealed))
            .await?;
        Ok(())
    }

    /// The whole content of a file from its parts.
    pub(crate) fn joined(&self, parts: &[(RowId, Vec<u8>)]) -> Result<Vec<u8>, Fault> {
        let mut content = Vec::new();
        for (row, sealed) in parts {
            content.append(&mut self.keys.open(*row, sealed)?);
        }
        Ok(content)
    }

    /// Takes effect with the last missing part: the content has the size, hash and type that
    /// were named, and waits for the scanner.
    async fn assemble(
        &self,
        tx: &mut Tx<'_>,
        settings: &Settings,
        conversation: RowId,
        file: &UploadRow,
        key: RowId,
    ) -> Result<Option<SupportAttachment>, Fault> {
        let head = tx.optional::<FindUpload>((conversation, key)).await?;
        let Some((id, _, _, Some(media), Some(size), Some(sha))) = head else {
            return Ok(None);
        };
        let stored = tx.all::<PartSizes>((file.0,)).await?;
        let total: i64 = stored.iter().map(|p| i64::from(p.1)).sum();
        let gapless = stored.iter().zip(0_i32..).all(|(p, at)| p.0 == at);
        if total < size || !gapless {
            return Ok(None);
        }
        let content = self.joined(&tx.all::<Parts>((id,)).await?)?;
        let media = SupportMediaType::of(&media).ok_or(Fault::Damaged("media"))?;
        let length_fits = media != SupportMediaType::Ogg
            || opus_millis(&content)
                .is_some_and(|ms| u128::from(ms) <= settings.voice_max.as_millis());
        if digest(&SHA256, &content).as_ref() != sha.as_slice()
            || media_of(&content) != Some(media)
            || !length_fits
        {
            return Err(REFUSED);
        }
        tx.run::<CompleteFile>((id,)).await?;
        let attachment = SupportAttachment {
            attachment_id: uuid(id)?,
            kind: kind_of(media),
            media_type: media,
            size_bytes: u64::try_from(size).map_err(|_| Fault::Damaged("size"))?,
            scan: SupportScan::Checking,
        };
        let written = Written {
            author: SupportAuthor::Customer,
            text: None,
            file: Some(attachment.clone()),
        };
        self.append(tx, settings, conversation, written).await?;
        Ok(Some(attachment))
    }
}
