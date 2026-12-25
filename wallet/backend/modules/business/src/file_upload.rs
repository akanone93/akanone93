// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The upload of a payment file in parts (BUS-030). The parts are sealed and go when the
//! check ends; all parts of one file are sent under one key.

use aws_lc_rs::digest::{SHA256, digest};
use core::fmt::Write as _;
use kit_contract::{Admitted, Halt};
use kit_db::{Cause, Context, Tx};
use kit_errors::GeneralError;
use kit_flow::{Boundary, Moment};
use kit_ids::BulkFileId;
use serde_json::json;

use crate::access::{Acting, Touches, member_in};
use crate::file_csv::rows;
use crate::file_xml::transfers;
use crate::module::{acting, said};
use crate::orders::parsed;
use crate::queries::{DropUpload, MakeFile, TakePart, UploadParts};
use crate::{
    BusinessError, BusinessFileFormat, BusinessFileKind, BusinessModule, Fault, Secrets,
    UploadFileRequest, UploadFileResponse, op,
};

const SIGNS: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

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

pub(crate) fn hex(bytes: &[u8]) -> String {
    bytes.iter().fold(String::new(), |mut all, b| {
        let _ = write!(all, "{b:02x}");
        all
    })
}

/// The sealed parts of an upload, opened and joined.
pub(crate) async fn joined(
    tx: &mut Tx<'_>,
    keys: &Secrets,
    caller: &str,
    key: &str,
) -> Result<Vec<u8>, Fault> {
    let mut all = Vec::new();
    for (position, sealed) in tx.all::<UploadParts>((caller, key)).await? {
        let bound = format!("{caller}|{key}|{position}");
        let sealed = sealed.ok_or(Fault::Damaged("part"))?;
        all.extend(keys.open(bound, &sealed).ok_or(Fault::Damaged("part"))?);
    }
    Ok(all)
}

/// The part that a call brings, and under which upload it stands.
struct Part {
    caller: String,
    key: String,
    meta: serde_json::Value,
    position: u32,
    bytes: Vec<u8>,
}

impl BusinessModule {
    pub(crate) async fn do_upload_file(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::UploadFile>,
        request: UploadFileRequest,
    ) -> Result<UploadFileResponse, Halt<BusinessError>> {
        let record = request.source_wallet.to_string();
        self.upload(ctx, admitted, request)
            .await
            .map_err(|fault| crate::fault::halt(fault, &record))
    }

    async fn upload(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::UploadFile>,
        request: UploadFileRequest,
    ) -> Result<UploadFileResponse, Fault> {
        // Salary files and the next file from the last one are a later part.
        if request.kind == BusinessFileKind::Salaries || request.from_file_id.is_some() {
            return Err(Fault::General(GeneralError::FeatureDisabled));
        }
        let (format, media): (_, &[&str]) = match request.format {
            BusinessFileFormat::TemplateCsv => ("template_csv", &["text/csv"]),
            BusinessFileFormat::SpreadsheetCsv => ("spreadsheet_csv", &["text/csv"]),
            BusinessFileFormat::Pain001 => ("pain001", &["application/xml", "text/xml"]),
        };
        let who = acting(admitted)?;
        let scope = admitted.scope().ok_or(Fault::invalid("idempotency_key"))?;
        let part = request.part.ok_or(Fault::invalid("part"))?;
        let part = part.checked().map_err(|_| Fault::invalid("part.head"))?;
        let bytes = decode(part.content.as_str()).filter(|b| !b.is_empty());
        let bytes = bytes.ok_or(Fault::invalid("part.content"))?;
        let mut meta = serde_json::Value::Null;
        if let Some(head) = &part.head {
            if !media.contains(&head.media_type.as_str()) {
                return Err(Fault::invalid("part.head.mediaType"));
            }
            if head.size_bytes > self.settings.files.max_size {
                return Err(BusinessError::FileTooLarge.into());
            }
            meta = json!({ "kind": request.kind.code(), "format": format, "wallet": request.source_wallet.to_string(),
                "execute_on": request.execute_on.map(|d| d.to_string()),
                "size": head.size_bytes.to_string(), "sha256": head.sha256.as_str() });
        }
        let sent = Part {
            caller: scope.principal,
            key: scope.key,
            meta,
            position: part.position,
            bytes,
        };
        let wallet = request.source_wallet.to_string();
        let file = BulkFileId::new(&*self.clock, &*self.random).to_string();
        self.boundaries.step_boundary(Boundary::new(
            "business.UploadFile",
            "store_part",
            Moment::BeforeChange,
        ));
        let answer = ctx
            .transaction_boxed(Cause::operation("business.UploadFile"), |tx| {
                let (sent, wallet, file) = (&sent, &wallet, &file);
                Box::pin(async move { self.store_part(tx, who, sent, wallet, file).await })
            })
            .await??;
        self.boundaries.step_boundary(Boundary::new(
            "business.UploadFile",
            "create_file",
            Moment::AfterChange,
        ));
        Ok(answer)
    }

    /// The inner refusal commits: a file over a limit is removed (BUS-030).
    async fn store_part(
        &self,
        tx: &mut Tx<'_>,
        who: Acting,
        sent: &Part,
        wallet: &str,
        file: &str,
    ) -> Result<Result<UploadFileResponse, Fault>, Fault> {
        let keys = self.files_joined()?;
        let member = member_in(tx, who, true).await?;
        if !member.wallets.iter().any(|w| w == wallet) {
            return Err(Fault::not_found());
        }
        let touches = Touches {
            wallet: Some(wallet),
            amount: None,
        };
        self.require_in(tx, who, &["company.files.create"], touches)
            .await?;
        let (caller, key) = (&*sent.caller, &*sent.key);
        let bound = format!("{caller}|{key}|{}", sent.position);
        let sealed = keys
            .seal(bound, &sent.bytes)
            .ok_or(Fault::Damaged("seal"))?;
        let mut meta = sent.meta.clone();
        if let Some(object) = meta.as_object_mut() {
            object.insert("account".to_owned(), json!(member.account));
            object.insert("creator".to_owned(), json!(who.person.to_string()));
        }
        let part = json!({ "caller": caller, "key": key, "meta": meta,
            "position": sent.position, "length": sent.bytes.len(),
            "digest": hex(&keys.hash("upload.part", &[&sent.bytes])) })
        .to_string();
        let row = tx.optional::<TakePart>((&part, &sealed[..])).await?;
        let told = parsed(&row.ok_or(Fault::Damaged("answer"))?.0)?;
        match said(&told, "outcome") {
            "OK" => {}
            "KEY_REUSED" => return Err(Fault::General(GeneralError::KeyReused)),
            _ => return Err(Fault::invalid("part.position")),
        }
        // A part under the key of another wallet or account is no part of that upload.
        let stored = told
            .get("meta")
            .map(|m| (said(m, "wallet"), said(m, "account")));
        if stored != Some((wallet, &*member.account)) {
            return Err(Fault::General(GeneralError::KeyReused));
        }
        if told.get("complete").and_then(serde_json::Value::as_bool) != Some(true) {
            return Ok(Ok(UploadFileResponse {
                complete: false,
                file_id: None,
            }));
        }
        if let Some(made) = told.get("file").and_then(serde_json::Value::as_str) {
            return Ok(Ok(completed(made)?));
        }
        let whole = joined(tx, keys, caller, key).await?;
        let expected = told.get("meta").map(|m| said(m, "sha256"));
        if expected != Some(&*hex(digest(&SHA256, &whole).as_ref())) {
            tx.optional::<DropUpload>((caller, key)).await?;
            return Ok(Err(Fault::invalid("part.head.sha256")));
        }
        let format = told.get("meta").map(|m| said(m, "format"));
        let count = if format == Some("pain001") {
            transfers(&whole)
        } else {
            rows(&whole)
        };
        if count > self.settings.files.max_lines {
            tx.optional::<DropUpload>((caller, key)).await?;
            return Ok(Err(BusinessError::FileTooLarge.into()));
        }
        let row = tx.optional::<MakeFile>((caller, key, file)).await?;
        let made = row.and_then(|row| row.0).ok_or(Fault::Damaged("file"))?;
        Ok(Ok(completed(&made)?))
    }

    /// The keys of the module; without them files are not taken.
    pub(crate) fn files_joined(&self) -> Result<&Secrets, Fault> {
        self.keys
            .as_deref()
            .ok_or(Fault::General(GeneralError::FeatureDisabled))
    }
}

fn completed(made: &str) -> Result<UploadFileResponse, Fault> {
    let file_id = BulkFileId::parse(made).map_err(|_| Fault::Damaged("file"))?;
    Ok(UploadFileResponse {
        complete: true,
        file_id: Some(file_id),
    })
}
