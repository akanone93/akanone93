// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The upload of a payment file in parts (BUS-030). The parts are sealed and go when the
//! check ends; all parts of one file are sent under one key.

use aws_lc_rs::digest::{SHA256, digest};
use core::fmt::Write as _;
use kit_contract::{Admitted, Declared, Halt};
use kit_db::{Cause, Context, Tx};
use kit_errors::GeneralError;
use kit_flow::{Boundary, Moment};
use kit_ids::BulkFileId;
use serde_json::json;

use crate::access::{Acting, Member, Touches, member_in};
use crate::file_csv::rows;
use crate::file_xml::transfers;
use crate::module::{acting, said};
use crate::once::Once;
use crate::orders::parsed;
use crate::queries::{DropUpload, MakeFile, TakePart, UploadParts};
use crate::{
    ApiUploadFileRequest, ApiUploadFileResponse, BusinessError, BusinessFileFormat,
    BusinessFileKind, BusinessModule, Fault, Secrets, UploadFileRequest, UploadFileResponse, op,
};

const SIGNS: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

pub(crate) fn decode(text: &str) -> Option<Vec<u8>> {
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

pub(crate) fn encode(bytes: &[u8]) -> String {
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let number = (0..3).fold(0_u32, |all, place| {
            (all << 8) | u32::from(chunk.get(place).copied().unwrap_or(0))
        });
        for place in 0..4_usize {
            let sign = (number >> (18_usize.saturating_sub(place.saturating_mul(6)))) & 63;
            let sign = usize::try_from(sign).ok().and_then(|at| SIGNS.get(at));
            let filled = place <= chunk.len();
            out.push(
                sign.filter(|_| filled)
                    .map_or('=', |sign| char::from(*sign)),
            );
        }
    }
    out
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
    kind: &'static str,
    /// Sent over the interface for company software.
    software: bool,
}

/// What either upload brings.
struct Upload {
    part: kit_contract::FilePart,
    kind: BusinessFileKind,
    format: BusinessFileFormat,
    wallet: kit_ids::WalletId,
    execute_on: Option<String>,
    software: bool,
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
        if request.from_file_id.is_some() {
            return self.next_salaries(ctx, admitted, &request).await;
        }
        let upload = Upload {
            part: request.part.ok_or(Fault::invalid("part"))?,
            kind: request.kind,
            format: request.format,
            wallet: request.source_wallet,
            execute_on: request.execute_on.map(|day| day.to_string()),
            software: false,
        };
        self.take_upload(ctx, admitted, upload).await
    }

    pub(crate) async fn do_api_upload_file(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::ApiUploadFile>,
        request: ApiUploadFileRequest,
    ) -> Result<ApiUploadFileResponse, Halt<BusinessError>> {
        let record = request.source_wallet.to_string();
        let upload = Upload {
            part: request.part,
            kind: request.kind,
            format: request.format,
            wallet: request.source_wallet,
            execute_on: None,
            software: true,
        };
        let done = self.take_upload(ctx, admitted, upload).await;
        // Nothing of the file is in the answer, whatever its kind (BUS-101).
        done.map(|done| ApiUploadFileResponse {
            complete: done.complete,
            file_id: done.file_id,
        })
        .map_err(|fault| crate::fault::halt(fault, &record))
    }

    async fn take_upload<O: Declared>(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<O>,
        upload: Upload,
    ) -> Result<UploadFileResponse, Fault> {
        let (format, media): (_, &[&str]) = match upload.format {
            BusinessFileFormat::TemplateCsv => ("template_csv", &["text/csv"]),
            BusinessFileFormat::SpreadsheetCsv => ("spreadsheet_csv", &["text/csv"]),
            BusinessFileFormat::Pain001 => ("pain001", &["application/xml", "text/xml"]),
        };
        let who = acting(admitted)?;
        if upload.kind == BusinessFileKind::Collections {
            if upload.format != BusinessFileFormat::TemplateCsv {
                return Err(Fault::invalid("format"));
            }
            if upload.execute_on.is_none() {
                return Err(Fault::invalid("execute_on"));
            }
            self.debit_terms(who.organisation).await?;
        }
        let scope = admitted.scope().ok_or(Fault::invalid("idempotency_key"))?;
        let part = upload
            .part
            .checked()
            .map_err(|_| Fault::invalid("part.head"))?;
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
            meta = json!({ "kind": upload.kind.code(), "format": format,
                "wallet": upload.wallet.to_string(), "execute_on": upload.execute_on,
                "size": head.size_bytes.to_string(), "sha256": head.sha256.as_str() });
        }
        let sent = Part {
            caller: scope.principal,
            key: scope.key,
            meta,
            position: part.position,
            bytes,
            kind: upload.kind.code(),
            software: upload.software,
        };
        let wallet = upload.wallet.to_string();
        let file = BulkFileId::new(&*self.clock, &*self.random).to_string();
        let flow = if upload.software {
            "business.ApiUploadFile"
        } else {
            "business.UploadFile"
        };
        self.boundaries
            .step_boundary(Boundary::new(flow, "store_part", Moment::BeforeChange));
        let answer = ctx
            .transaction_boxed(Cause::operation("business.UploadFile"), |tx| {
                let (sent, wallet, file) = (&sent, &wallet, &file);
                Box::pin(async move { self.store_part(tx, who, sent, wallet, file).await })
            })
            .await??;
        self.boundaries
            .step_boundary(Boundary::new(flow, "create_file", Moment::AfterChange));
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
        let right = if sent.kind == "salaries" {
            "company.salary.create"
        } else {
            "company.files.create"
        };
        self.may_upload(tx, who, &member, right, touches, sent.software)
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
        // A part under the key of another wallet, account, kind or person is none of this
        // upload.
        let stored = told.get("meta").map(|m| {
            let (kind, creator) = (said(m, "kind"), said(m, "creator"));
            (said(m, "wallet"), said(m, "account"), kind, creator)
        });
        let person = who.person.to_string();
        if stored != Some((wallet, &*member.account, sent.kind, &*person)) {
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

    /// A person by the rights of the company and `parties`; software, on its own interface
    /// only, by the rights that the company gave it.
    async fn may_upload(
        &self,
        tx: &mut Tx<'_>,
        who: Acting,
        member: &Member,
        right: &str,
        touches: Touches<'_>,
        software: bool,
    ) -> Result<(), Fault> {
        if !software {
            self.require_in(tx, who, &[right], touches).await?;
        } else if !(member.technical && member.may(&[right], true, touches)) {
            return Err(BusinessError::TechnicalUserLimit.into());
        }
        Ok(())
    }

    /// The next salary file, from the last finished one (BUS-052). Its lines are checked
    /// again by `CheckFile`.
    async fn next_salaries(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::UploadFile>,
        request: &UploadFileRequest,
    ) -> Result<UploadFileResponse, Fault> {
        if request.kind != BusinessFileKind::Salaries || request.part.is_some() {
            return Err(Fault::invalid("from_file_id"));
        }
        // An execution date is not taken over from the request of a copy.
        if request.execute_on.is_some() {
            return Err(Fault::invalid("execute_on"));
        }
        self.files_joined()?;
        let who = acting(admitted)?;
        let once = Once::of(admitted, request)?;
        let source = request.from_file_id.as_ref().map(ToString::to_string);
        let source = source.ok_or(Fault::invalid("from_file_id"))?;
        let wallet = request.source_wallet.to_string();
        self.boundaries.step_boundary(Boundary::new(
            "business.UploadFile",
            "create_file",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation("business.UploadFile"), |tx| {
            let (once, source, wallet) = (&once, &source, &wallet);
            Box::pin(async move {
                if let Some(first) = once.first(tx).await? {
                    return Ok(first);
                }
                let (member, found) = self.may_file(tx, who, source, None).await?;
                if found.service() != "salary" || found.word("wallet") != wallet {
                    return Err(Fault::not_found());
                }
                let made = self.copy(tx, who, &member.account, source, false).await?;
                let answer = completed(&made)?;
                once.keep(tx, &answer).await?;
                Ok::<_, Fault>(answer)
            })
        })
        .await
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
