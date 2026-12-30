// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Debit mandates that a company uploads (BUS-084): one person brings the signed document,
//! another one confirms what it says, and the payer can end it at any time.

use aws_lc_rs::digest::{SHA256, digest};
use kit_contract::{Admitted, Declared, Halt};
use kit_db::{Cause, Context, Tx};
use kit_errors::GeneralError;
use kit_flow::{Boundary, Moment};
use kit_money::Money;
use serde_json::{Value, json};

use crate::access::{Acting, Touches, names_of};
use crate::file_upload::{decode, encode, hex};
use crate::module::{accept, acting, read_answer, said, session_party};
use crate::once::Once;
use crate::orders::parsed;
use crate::queries::{
    ConfirmTheMandate, EndUpload, MandateHindrance, MandatePage, OneMandate, UploadMandate,
};
use crate::{
    AddMandateRequest, AddMandateResponse, BusinessError, BusinessMandate, BusinessMandateState,
    BusinessModule, ConfirmMandateRequest, ConfirmMandateResponse, DebitTerms, EndMandateRequest,
    EndMandateResponse, Fault, GetMandateRequest, GetMandateResponse, ListMandatesRequest,
    ListMandatesResponse, Scanned, op,
};

const ADD: &str = "business.AddMandate";

fn refused(outcome: &str) -> Fault {
    match outcome {
        "NOT_FOUND" => Fault::not_found(),
        "FORBIDDEN" => BusinessError::RightMissing.into(),
        "SAME_PERSON" => BusinessError::SupplierSamePerson.into(),
        "STATE" => Fault::changed(),
        "SIGNED" => Fault::invalid("signed_on"),
        _ => Fault::Damaged("outcome"),
    }
}

fn mandate_of(told: &Value) -> Result<BusinessMandate, Fault> {
    if said(told, "outcome") != "OK" {
        return Err(refused(said(told, "outcome")));
    }
    let mandate = told.get("mandate").cloned();
    accept(mandate.ok_or(Fault::Damaged("mandate"))?)
}

/// The signed document as it was brought: whole, of a kind that is taken, and with its hash.
struct Document {
    media: String,
    hash: String,
    bytes: Vec<u8>,
}

fn document(request: &AddMandateRequest) -> Result<Document, Fault> {
    let part = request.document.clone().checked();
    let part = part.map_err(|_| Fault::invalid("document.head"))?;
    let head = part.head.as_ref().ok_or(Fault::invalid("document.head"))?;
    let bytes = decode(part.content.as_str()).filter(|bytes| !bytes.is_empty());
    let bytes = bytes.ok_or(Fault::invalid("document.content"))?;
    let media = head.media_type.as_str();
    let begins: &[u8] = match media {
        "application/pdf" => b"%PDF-",
        "image/jpeg" => &[0xff, 0xd8, 0xff],
        "image/png" => &[0x89, b'P', b'N', b'G'],
        _ => return Err(Fault::invalid("document.head.mediaType")),
    };
    let hash = hex(digest(&SHA256, &bytes).as_ref());
    let whole = u64::try_from(bytes.len()).is_ok_and(|size| size == head.size_bytes);
    if !whole || hash != head.sha256.as_str() || !bytes.starts_with(begins) {
        return Err(Fault::invalid("document.content"));
    }
    let media = media.to_owned();
    Ok(Document { media, hash, bytes })
}

/// A user must hold the right up to the largest amount of one debit.
const fn up_to(largest: Money) -> Touches<'static> {
    Touches {
        wallet: None,
        amount: Some(largest),
    }
}

/// Whether the call was answered before, or goes on with the longest life of a mandate in days.
enum Gone {
    Answered(Box<AddMandateResponse>),
    On(i32),
}

/// What the other parts said of the payer account.
struct Payer {
    masked: String,
    hash: String,
    party: Option<String>,
}

impl BusinessModule {
    pub(crate) async fn do_list_mandates(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::ListMandates>,
        request: ListMandatesRequest,
    ) -> Result<ListMandatesResponse, Fault> {
        let person = session_party(admitted)?.to_string();
        let account = if of_payer(admitted)? {
            None
        } else {
            let names = names_of::<op::ListMandates>();
            let member = self.require(ctx, acting(admitted)?, &names).await?;
            Some(member.account)
        };
        let after = crate::reading::after_of(request.page_token.as_ref())?;
        self.boundaries.step_boundary(Boundary::new(
            "business.Read",
            "mandates",
            Moment::BeforeChange,
        ));
        let row = ctx
            .transaction_boxed(Cause::operation("business.Read"), |tx| {
                let (account, person, after) = (&account, &person, &after);
                Box::pin(async move {
                    let params = (account.as_deref(), &**person, after.as_deref());
                    Ok::<_, Fault>(tx.optional::<MandatePage>(params).await?)
                })
            })
            .await?;
        read_answer(&row.ok_or(Fault::Damaged("answer"))?.0)
    }

    pub(crate) async fn do_get_mandate(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::GetMandate>,
        request: GetMandateRequest,
    ) -> Result<GetMandateResponse, Fault> {
        let (who, id) = (acting(admitted)?, request.mandate_id.to_string());
        if request.position != 0 {
            return Err(Fault::invalid("position"));
        }
        let names = names_of::<op::GetMandate>();
        let member = self.require(ctx, who, &names).await?;
        self.boundaries.step_boundary(Boundary::new(
            "business.Read",
            "mandate",
            Moment::BeforeChange,
        ));
        let row = ctx
            .transaction_boxed(Cause::operation("business.Read"), |tx| {
                let (account, id) = (&member.account, &id);
                Box::pin(async move {
                    let params = (&**account, &**id);
                    Ok::<_, Fault>(tx.optional::<OneMandate>(params).await?)
                })
            })
            .await?;
        let (Some(mandate), Some(media)) = row.unwrap_or_default() else {
            return Err(Fault::not_found());
        };
        let mandate: BusinessMandate = read_answer(&mandate)?;
        self.boundaries.step_boundary(Boundary::new(
            "business.Read",
            "mandate",
            Moment::BeforeSending,
        ));
        let bytes = self.file_work.read_document(who.organisation, &id).await?;
        if hex(digest(&SHA256, &bytes).as_ref()) != mandate.document_sha256.as_str() {
            return Err(Fault::Damaged("document"));
        }
        let document = accept(json!({ "position": 0, "content": encode(&bytes),
            "head": { "kind": "mandate", "mediaType": media,
                "sizeBytes": bytes.len().to_string(),
                "sha256": mandate.document_sha256.as_str() } }))?;
        Ok(GetMandateResponse { mandate, document })
    }

    pub(crate) async fn do_add_mandate(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::AddMandate>,
        request: AddMandateRequest,
    ) -> Result<AddMandateResponse, Halt<BusinessError>> {
        let record = request.external_ref.to_string();
        self.add_mandate_of(ctx, admitted, request)
            .await
            .map_err(|fault| crate::fault::halt(fault, &record))
    }

    async fn add_mandate_of(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::AddMandate>,
        request: AddMandateRequest,
    ) -> Result<AddMandateResponse, Fault> {
        let who = acting(admitted)?;
        let document = document(&request)?;
        let largest = request.largest;
        let named = request.reference.as_str();
        if !crate::debit_csv::mandate_reference(named) {
            return Err(Fault::invalid("reference"));
        }
        if largest.minor_units() <= 0 {
            return Err(Fault::invalid("largest"));
        }
        let once = Once::of_document(admitted, &request)?;
        let terms = self.debit_terms(who.organisation).await.ok();
        let days = match self.may_add(ctx, who, &once, &request, terms).await? {
            Gone::Answered(answer) => return Ok(*answer),
            Gone::On(days) => days,
        };
        let id = self.mandate_id(admitted)?;
        let external = request.external_ref.to_string();
        let payer = self.payer(who, &external, &id, &document).await?;
        let values = json!({ "id": id, "reference": named, "external_ref": external,
            "masked": payer.masked, "payer_hash": payer.hash, "payer": payer.party,
            "currency": largest.currency().code(),
            "max_minor": largest.minor_units().to_string(),
            "signed_on": request.signed_on.to_string(), "media_type": document.media,
            "document_hash": document.hash })
        .to_string();
        self.boundaries
            .step_boundary(Boundary::new(ADD, "propose", Moment::BeforeChange));
        ctx.transaction_boxed(Cause::operation(ADD), |tx| {
            let (once, values) = (&once, &values);
            Box::pin(async move {
                if let Some(answer) = once.first(tx).await? {
                    return Ok(answer);
                }
                let rights = names_of::<op::AddMandate>();
                let member = self.require_in(tx, who, &rights, up_to(largest)).await?;
                let person = who.person.to_string();
                let params = (&*member.account, &*person, &**values, days);
                let row = tx.optional::<UploadMandate>(params).await?;
                let told = parsed(&row.ok_or(Fault::Damaged("answer"))?.0)?;
                let mandate = mandate_of(&told)?;
                let answer = AddMandateResponse { mandate };
                once.keep(tx, &answer).await?;
                Ok::<_, Fault>(answer)
            })
        })
        .await
    }

    /// The answer that was given before, or whether the person may upload at all: nothing goes
    /// to another part for somebody who may not.
    async fn may_add(
        &self,
        ctx: &mut Context,
        who: Acting,
        once: &Once,
        request: &AddMandateRequest,
        terms: Option<DebitTerms>,
    ) -> Result<Gone, Fault> {
        let signed = request.signed_on.to_string();
        self.boundaries
            .step_boundary(Boundary::new(ADD, "check_payer", Moment::BeforeChange));
        ctx.transaction_boxed(Cause::operation(ADD), |tx| {
            let signed = &signed;
            Box::pin(async move {
                if let Some(answer) = once.first(tx).await? {
                    return Ok(Gone::Answered(Box::new(answer)));
                }
                let (rights, most) = (names_of::<op::AddMandate>(), up_to(request.largest));
                let member = self.require_in(tx, who, &rights, most).await?;
                let terms = terms.ok_or(Fault::General(GeneralError::FeatureDisabled))?;
                let days = i32::from(terms.mandate_days);
                let named = request.reference.as_str();
                let params = (&*member.account, named, &**signed, days);
                let row = tx.optional::<MandateHindrance>(params).await?;
                match row.ok_or(Fault::Damaged("answer"))?.0 {
                    Some(why) => Err(refused(&why)),
                    None => Ok::<_, Fault>(Gone::On(days)),
                }
            })
        })
        .await
    }

    /// The ID of an upload is that of its call: when it is made again after a crash, the vault
    /// keeps one document and not two.
    fn mandate_id<O: Declared>(&self, admitted: &Admitted<O>) -> Result<String, Fault> {
        let scope = admitted.scope().ok_or(Fault::invalid("idempotency_key"))?;
        let parts = [scope.principal.as_bytes(), scope.key.as_bytes()];
        let hash = hex(&self.files_joined()?.hash("mandate.id", &parts));
        let part = |from, to| hash.get(from..to).unwrap_or_default();
        Ok(format!(
            "{}-{}-4{}-8{}-{}",
            part(0, 8),
            part(8, 12),
            part(12, 15),
            part(15, 18),
            part(18, 30)
        ))
    }

    /// The account of the payer and the document, as the vault and the virus check see them.
    async fn payer(
        &self,
        who: Acting,
        external: &str,
        id: &str,
        document: &Document,
    ) -> Result<Payer, Fault> {
        let step = |moment| Boundary::new(ADD, "check_payer", moment);
        self.boundaries.step_boundary(step(Moment::BeforeSending));
        let company = who.organisation;
        let found = self.others.outside_account(company, external).await?;
        let found = found.ok_or(Fault::not_found())?;
        let party = self.debits.payer_of(company, external).await?;
        if self.file_work.scan(&document.bytes).await? != Scanned::Clean {
            return Err(BusinessError::FileUnsafe.into());
        }
        self.boundaries.step_boundary(step(Moment::BeforeSending));
        let kept = self.file_work.keep_document(company, id, &document.bytes);
        kept.await?;
        Ok(Payer {
            masked: found.masked.as_str().to_owned(),
            hash: hex(&found.hash),
            party: party.map(|party| party.to_string()),
        })
    }

    pub(crate) async fn do_confirm_mandate(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::ConfirmMandate>,
        request: ConfirmMandateRequest,
    ) -> Result<ConfirmMandateResponse, Fault> {
        let who = acting(admitted)?;
        let once = Once::of(admitted, &request)?;
        if let Some(answer) = once.first(tx).await? {
            return Ok(answer);
        }
        let names = names_of::<op::ConfirmMandate>();
        let member = self.require_in(tx, who, &names, Touches::default()).await?;
        let (id, person) = (request.mandate_id.to_string(), who.person.to_string());
        let wait = crate::account::seconds(self.settings.owner_change_delay)?;
        let seen = request.document_sha256.as_str();
        let params = (&*member.account, &*id, &*person, seen, wait);
        let row = tx.optional::<ConfirmTheMandate>(params).await?;
        let told = parsed(&row.ok_or(Fault::Damaged("answer"))?.0)?;
        let mandate = mandate_of(&told)?;
        // The ceiling of the person holds for the debits too; a refusal takes all back.
        self.require_in(tx, who, &names, up_to(mandate.largest))
            .await?;
        let answer = ConfirmMandateResponse { mandate };
        once.keep(tx, &answer).await?;
        self.boundaries.step_boundary(Boundary::new(
            "business.ConfirmMandate",
            "confirm_mandate",
            Moment::BeforeChange,
        ));
        Ok(answer)
    }

    pub(crate) async fn do_end_mandate(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::EndMandate>,
        request: EndMandateRequest,
    ) -> Result<EndMandateResponse, Fault> {
        let once = Once::of(admitted, &request)?;
        if let Some(answer) = once.first(tx).await? {
            return Ok(answer);
        }
        let account = if of_payer(admitted)? {
            None
        } else {
            let names = names_of::<op::EndMandate>();
            let who = acting(admitted)?;
            let member = self.require_in(tx, who, &names, Touches::default()).await?;
            Some(member.account)
        };
        let id = request.mandate_id.to_string();
        let person = session_party(admitted)?.to_string();
        let params = (account.as_deref(), &*id, &*person);
        let row = tx.optional::<EndUpload>(params).await?;
        match row.as_ref().map(|row| row.0.as_str()) {
            Some("OK") => {}
            Some(other) => return Err(refused(other)),
            None => return Err(Fault::Damaged("answer")),
        }
        let state = BusinessMandateState::Ended;
        let answer = EndMandateResponse { state };
        once.keep(tx, &answer).await?;
        self.boundaries.step_boundary(Boundary::new(
            "business.EndMandate",
            "end_mandate",
            Moment::BeforeChange,
        ));
        Ok(answer)
    }
}

/// Whether the payer asks. Nobody asks for a payer in the place of somebody else.
fn of_payer<O: Declared>(admitted: &Admitted<O>) -> Result<bool, Fault> {
    let principal = admitted.principal();
    if principal.caller() != kit_contract::Caller::Customer {
        return Ok(false);
    }
    if principal.acting_for().is_some() {
        return Err(Fault::not_found());
    }
    Ok(true)
}
