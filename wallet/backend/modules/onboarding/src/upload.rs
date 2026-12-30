// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Pictures and recordings: taken in parts, checked to be what they say, and stored sealed.

use aws_lc_rs::digest::{SHA256, digest};
use kit_contract::Value;
use kit_db::{Cause, Context, RowId, Tx};
use kit_errors::GeneralError;
use kit_flow::{Boundary, Moment};
use kit_ids::ApplicationId;

use crate::app::{lock_app, row};
use crate::checks::hex;
use crate::fault::Fault;
use crate::module::OnboardingModule;
use crate::ports::{Pack, Ports};
use crate::queries::{AddDocument, DropParts, ListParts, PutPart};
use crate::rules::{from_base64, in_hex, is_of_type, kinds_of};
use crate::submit::{ended, open, to_take};
use crate::{
    OnboardingDocumentKind, OnboardingError, OnboardingFilePart, OnboardingMediaType,
    OnboardingState,
};

const PART_BYTES: usize = 1_048_576;
const SEAL_BYTES: usize = 28;

/// A file that arrived completely.
pub(crate) struct File {
    kind: OnboardingDocumentKind,
    media: OnboardingMediaType,
    content: Vec<u8>,
}

impl<P: Ports> OnboardingModule<P> {
    /// Takes one part; the file once all of it is there and is what it says (`ONB-030`).
    pub(crate) async fn upload(
        &self,
        ctx: &mut Context,
        pack: &Pack,
        id: ApplicationId,
        step: &str,
        part: &OnboardingFilePart,
    ) -> Result<Option<File>, Fault> {
        self.boundaries.step_boundary(Boundary::new(
            "onboarding.upload",
            "upload 1",
            Moment::BeforeChange,
        ));
        let done = ctx
            .transaction_boxed(Cause::operation("onboarding.SubmitStep"), |tx| {
                Box::pin(async move {
                    let app = lock_app(tx, id).await?.ok_or(GeneralError::NotFound)?;
                    ended(&app)?;
                    let open = open(tx, pack, app).await?;
                    if !to_take(&open, step)? {
                        return Ok::<_, Fault>(Ok(None));
                    }
                    let taken = self.take_part(tx, pack, id, step, part).await?;
                    if taken.is_err() {
                        // The broken file goes; the step stays open.
                        tx.run::<DropParts>((row(id), Some(step))).await?;
                    }
                    Ok(taken)
                })
            })
            .await??;
        Ok(done)
    }

    async fn take_part(
        &self,
        tx: &mut Tx<'_>,
        pack: &Pack,
        id: ApplicationId,
        step: &str,
        part: &OnboardingFilePart,
    ) -> Result<Result<Option<File>, OnboardingError>, Fault> {
        const BROKEN: Result<Option<File>, OnboardingError> = Err(OnboardingError::ImageNotUsable);
        let max = pack.settings.max_image_bytes;
        let content = from_base64(part.content.as_str()).filter(|c| !c.is_empty());
        let position = i32::try_from(part.position).ok().filter(|p| *p <= 255);
        let (Some(content), Some(position)) = (content, position) else {
            return Ok(BROKEN);
        };
        if content.len() > PART_BYTES {
            return Ok(BROKEN);
        }
        let head = if position == 0 {
            let kind = part.kind.filter(|k| kinds_of(step).contains(k));
            let size = part.size.filter(|s| *s > 0 && *s <= max);
            let (Some(kind), Some(media), Some(size), Some(sha)) =
                (kind, part.media_type, size, part.sha256.as_ref())
            else {
                return Ok(BROKEN);
            };
            let video = media == OnboardingMediaType::Video;
            if video != (kind == OnboardingDocumentKind::LivenessRecord) {
                return Ok(BROKEN);
            }
            tx.run::<DropParts>((row(id), Some(step))).await?;
            let head = serde_json::json!({
                "kind": kind.code(), "media": media.code(),
                "size": size, "sha256": sha.as_str(),
            });
            Some(head.to_string())
        } else {
            None
        };
        let bound = format!("part:{id}:{step}:{position}");
        let sealed = self.secrets.seal(&bound, &content)?;
        let params = (row(id), step, position, head.as_deref(), &*sealed);
        tx.run::<PutPart>(params).await?;
        self.assemble(tx, id, step).await
    }

    async fn assemble(
        &self,
        tx: &mut Tx<'_>,
        id: ApplicationId,
        step: &str,
    ) -> Result<Result<Option<File>, OnboardingError>, Fault> {
        const BROKEN: Result<Option<File>, OnboardingError> = Err(OnboardingError::ImageNotUsable);
        let parts = tx.all::<ListParts>((row(id), step)).await?;
        let head = parts.first().filter(|p| p.0 == 0).and_then(|p| p.1.clone());
        let Some(head) = head else {
            return Ok(BROKEN);
        };
        let head: Value = serde_json::from_str(&head).map_err(|_| Fault::Damaged("head"))?;
        let size = head.get("size").and_then(Value::as_u64);
        let size = size.ok_or(Fault::Damaged("head"))?;
        // Sealed, a part is longer than it is: a nonce before it and a tag after it.
        let stored_bytes: usize = parts
            .iter()
            .map(|p| p.2.len().saturating_sub(SEAL_BYTES))
            .sum();
        if u64::try_from(stored_bytes).unwrap_or(u64::MAX) > size {
            return Ok(BROKEN);
        }
        let mut content = Vec::new();
        for (place, (position, _, sealed)) in parts.iter().enumerate() {
            // A part is missing: more will come.
            if i32::try_from(place).ok() != Some(*position) {
                return Ok(Ok(None));
            }
            let bound = format!("part:{id}:{step}:{position}");
            content.extend(self.secrets.open(&bound, sealed)?);
        }
        let length = u64::try_from(content.len()).unwrap_or(u64::MAX);
        if length < size {
            return Ok(Ok(None));
        }
        let text = |name: &str| head.get(name).and_then(Value::as_str);
        let kind = text("kind").and_then(OnboardingDocumentKind::of);
        let media = text("media").and_then(OnboardingMediaType::of);
        let (Some(kind), Some(media)) = (kind, media) else {
            return Err(Fault::Damaged("head"));
        };
        let sum = in_hex(digest(&SHA256, &content).as_ref());
        let right = length == size && text("sha256") == Some(&*sum) && is_of_type(&content, media);
        if !right {
            return Ok(BROKEN);
        }
        Ok(Ok(Some(File {
            kind,
            media,
            content,
        })))
    }

    /// Stores the picture sealed, with the day on which it is deleted (`ONB-026`).
    pub(crate) async fn keep_document(
        &self,
        ctx: &mut Context,
        id: ApplicationId,
        step: &str,
        file: File,
        captured_by: &'static str,
    ) -> Result<(), Fault> {
        let mut bytes = [0_u8; 16];
        self.random.fill(&mut bytes);
        let document = RowId::new(bytes);
        let bound = format!("document:{}", hex(document));
        let sealed = self.secrets.seal(&bound, &file.content)?;
        let until = self.ports.delete_after().await;
        let until = until.ok_or(Fault::unanswered())?.to_string();
        let reference = self.ports.put(sealed).await;
        let reference = reference.ok_or(Fault::unanswered())?;
        let hash = digest(&SHA256, &file.content);
        self.boundaries.step_boundary(Boundary::new(
            "onboarding.upload",
            "keep_document 1",
            Moment::BeforeChange,
        ));
        let stored = ctx
            .transaction_boxed(Cause::operation("onboarding.SubmitStep"), |tx| {
                let (until, reference) = (&until, &reference);
                Box::pin(async move {
                    let app = lock_app(tx, id).await?.ok_or(GeneralError::NotFound)?;
                    ended(&app)?;
                    if app.state != OnboardingState::Collecting {
                        return Err(OnboardingError::StepOrder.into());
                    }
                    let params = (
                        document,
                        row(id),
                        step,
                        file.kind.code(),
                        file.media.code(),
                        &**reference,
                        hash.as_ref(),
                        &**until,
                        captured_by,
                    );
                    tx.run::<AddDocument>(params).await?;
                    tx.run::<DropParts>((row(id), Some(step))).await?;
                    Ok::<_, Fault>(())
                })
            })
            .await;
        if stored.is_err() {
            // An object without its row would never be deleted.
            let _ = self.ports.delete(&reference).await;
        }
        stored
    }
}
