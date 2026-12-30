// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Requests for statements and letters, and their files. A request only begins a paper; the
//! worker in `making.rs` makes it.

use aws_lc_rs::digest::{SHA256, digest};
use kit_contract::{Admitted, Base64, Caller, Code, Declared, Hash, Language, Token};
use kit_db::{Cause, Context};
use kit_ids::{BusinessDate, ReportId};
use kit_money::Money;
use serde_json::{Value, json};

use crate::fault::Fault;
use crate::papers::{Papers, Quoted};
use crate::queries::{PaperChange, PaperReading};
use crate::seal::{base64, hex};
use crate::sources::{Target, within};
use crate::store::{Once, Row};
use crate::view::{balance_kind, link_of, not_viewer, whose};
use crate::{
    AccountDocument, AccountDocumentKind, AccountDocumentState, AccountError, AccountFilePart,
    AccountFormat, AccountModule, GetStatementRequest, GetStatementResponse,
    PrepareDocumentRequest, PrepareDocumentResponse, RequestStatementRequest,
    RequestStatementResponse, op,
};

/// The bytes of one part: as base64 they fill the field that carries them.
pub(crate) const PART: usize = 49_152;

pub(crate) fn state_of(word: &str) -> AccountDocumentState {
    match word {
        "awaiting_payment" => AccountDocumentState::AwaitingPayment,
        "producing" => AccountDocumentState::Producing,
        "ready" => AccountDocumentState::Ready,
        "cancelled" => AccountDocumentState::Cancelled,
        "expired" => AccountDocumentState::Expired,
        _ => AccountDocumentState::Failed,
    }
}

pub(crate) fn kind_of(word: &str) -> AccountDocumentKind {
    match word {
        "statement" => AccountDocumentKind::Statement,
        "receipt" => AccountDocumentKind::Receipt,
        "account_proof" => AccountDocumentKind::AccountProof,
        _ => AccountDocumentKind::BalanceCertificate,
    }
}

fn date(row: &Row, name: &'static str) -> Result<Option<BusinessDate>, Fault> {
    let date = row.opt(name).map(BusinessDate::parse);
    date.transpose().map_err(|_| Fault::Damaged(name))
}

/// A paper as an answer shows it. Its code is shown when it can be checked.
pub(crate) fn paper(row: &Row) -> Result<AccountDocument, Fault> {
    let state = state_of(row.text("state")?);
    let given = matches!(
        state,
        AccountDocumentState::Ready | AccountDocumentState::Expired
    );
    let short = row.opt("short_code").filter(|_| given).map(Token::parse);
    Ok(AccountDocument {
        id: ReportId::parse(row.text("id")?).map_err(|_| Fault::Damaged("id"))?,
        kind: kind_of(row.text("kind")?),
        state,
        account_id: Some(row.entity("account")?),
        movement_id: None,
        from_date: date(row, "from")?,
        to_date: date(row, "to")?,
        language: Language::parse(row.text("language")?).map_err(|_| Fault::Damaged("language"))?,
        format: match row.text("format")? {
            "csv" => AccountFormat::Csv,
            _ => AccountFormat::Pdf,
        },
        short_code: short
            .transpose()
            .map_err(|_| Fault::Damaged("short_code"))?,
        expires_at: row.instant("expires_at").filter(|_| given),
    })
}

/// One part of a file, with the size and hash of the whole.
pub(crate) fn file_part(
    file: &[u8],
    position: u32,
    format: AccountFormat,
) -> Result<AccountFilePart, Fault> {
    let wanted = usize::try_from(position).map_err(|_| Fault::invalid("position"))?;
    let chunk = file.chunks(PART).nth(wanted);
    let chunk = chunk.ok_or(Fault::invalid("position"))?;
    let hash = hex(digest(&SHA256, file).as_ref());
    Ok(AccountFilePart {
        position,
        content: Base64::parse(&base64(chunk, false)).map_err(|_| Fault::Damaged("file"))?,
        format: Some(format),
        size: u64::try_from(file.len()).ok(),
        sha256: Some(Hash::parse(&hash).map_err(|_| Fault::Damaged("hash"))?),
    })
}

/// Staff give a reason for every paper of a customer.
fn reasoned<O: Declared>(admitted: &Admitted<O>, reason: Option<&Code>) -> Result<(), Fault> {
    if admitted.principal().caller() == Caller::Staff && reason.is_none() {
        return Err(Fault::invalid("reason_code"));
    }
    Ok(())
}

impl AccountModule {
    pub(crate) fn papers(&self) -> Result<&dyn Papers, Fault> {
        self.papers.as_deref().ok_or_else(Fault::unbuilt)
    }

    /// One change of the papers, in a transaction of its own.
    pub(crate) async fn change_paper(
        &self,
        ctx: &mut Context,
        name: &'static str,
        request: &Value,
    ) -> Result<Row, Fault> {
        let request = request.to_string();
        let answer = ctx
            .transaction_boxed::<_, Fault, _>(Cause::job("account.Papers"), |tx| {
                let request = &request;
                Box::pin(async move { Ok(tx.optional::<PaperChange>((name, request)).await?) })
            })
            .await?;
        Row::read(
            &answer
                .and_then(|(text,)| text)
                .ok_or(Fault::Damaged("paper"))?,
        )
    }

    pub(crate) async fn read_paper(
        &self,
        ctx: &mut Context,
        name: &'static str,
        request: &Value,
    ) -> Result<Option<Row>, Fault> {
        let request = request.to_string();
        let answer = ctx
            .read_boxed::<_, Fault, _>(|rx| {
                let request = request.clone();
                Box::pin(async move { Ok(rx.optional::<PaperReading>((name, &request)).await?) })
            })
            .await?;
        let text = answer.and_then(|(text,)| text);
        text.as_deref().map(Row::read).transpose()
    }

    fn spoken(papers: &dyn Papers, language: &Language) -> Result<(), Fault> {
        let known = papers.rules().languages;
        let known = known.iter().any(|one| one.as_str() == language.as_str());
        known.then_some(()).ok_or(Fault::invalid("language"))
    }

    /// The first answer of a key, read before anything outside is asked.
    pub(crate) async fn answered<A: kit_contract::Wire + Send>(
        &self,
        ctx: &mut Context,
        name: &'static str,
        once: &Once,
    ) -> Result<Option<A>, Fault> {
        ctx.transaction_boxed::<_, Fault, _>(Cause::operation(name), |tx| {
            Box::pin(async move { once.first::<A>(self, tx).await })
        })
        .await
    }

    /// Keeps the answer of a key; the first one stands.
    pub(crate) async fn kept<A: kit_contract::Wire + Clone + Send + Sync>(
        &self,
        ctx: &mut Context,
        name: &'static str,
        once: &Once,
        answer: A,
    ) -> Result<A, Fault> {
        ctx.transaction_boxed::<_, Fault, _>(Cause::operation(name), |tx| {
            let answer = &answer;
            Box::pin(async move {
                if let Some(first) = once.first(self, tx).await? {
                    return Ok(first);
                }
                once.keep(self, tx, answer).await?;
                Ok(answer.clone())
            })
        })
        .await
    }

    /// Begins a paper, or finds the one that is being made for the same request, and keeps the
    /// answer that is made of it.
    async fn begin<A: kit_contract::Wire + Send + Sync>(
        &self,
        ctx: &mut Context,
        name: &'static str,
        once: &Once,
        request: &Value,
        answer: impl Fn(&Row) -> Result<A, Fault> + Send + Sync,
    ) -> Result<A, Fault> {
        let request = request.to_string();
        ctx.transaction_boxed::<_, Fault, _>(Cause::operation(name), |tx| {
            let (request, answer) = (&request, &answer);
            Box::pin(async move {
                if let Some(first) = once.first(self, tx).await? {
                    return Ok(first);
                }
                let begun = tx.optional::<PaperChange>(("begin_paper", request)).await?;
                let begun = begun.and_then(|(text,)| text);
                let row = Row::read(&begun.ok_or(Fault::Damaged("paper"))?)?;
                let answer = answer(&row)?;
                once.keep(self, tx, &answer).await?;
                Ok(answer)
            })
        })
        .await
    }

    pub(crate) async fn request_paper(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::RequestStatement>,
        request: RequestStatementRequest,
    ) -> Result<RequestStatementResponse, Fault> {
        const NAME: &str = "account.RequestStatement";
        let once = Once::of(self, admitted, &request)?;
        if let Some(first) = self.answered(ctx, NAME, &once).await? {
            return Ok(first);
        }
        let account = request.account_id.to_string();
        let link = link_of(ctx, &account, whose(admitted)?.as_deref()).await?;
        not_viewer(&link)?;
        reasoned(admitted, request.reason_code.as_ref())?;
        let papers = self.papers()?;
        if !balance_kind(link.kind()?) {
            return Err(Fault::invalid("account_id"));
        }
        Self::spoken(papers, &request.language)?;
        let format = match request.format {
            AccountFormat::Pdf => "pdf",
            AccountFormat::Csv if request.password.is_none() => "csv",
            AccountFormat::Csv => return Err(Fault::invalid("password")),
            AccountFormat::Picture => return Err(Fault::invalid("format")),
        };
        let mut asked = json!({"id": ReportId::new(&*self.clock, &*self.random).to_string(),
            "party": link.text("party")?, "account": account, "kind": "statement",
            "from": request.from_date.to_string(), "to": request.to_date.to_string(),
            "language": request.language.as_str(), "format": format,
            "protected": request.password.is_some(),
            "reason": request.reason_code.as_ref().map(Code::as_str),
            "now": self.clock.now().unix_millis()});
        self.read_paper(ctx, "check_period", &asked).await?;
        if let Some(password) = &request.password {
            let made = within(
                self.sources.settings().source_wait,
                papers.protect(password),
            );
            let made = made.await.map_err(|_| Fault::down())?;
            let sealed = self.keys.seal_bytes("protection", &made)?;
            put(&mut asked, "protection", json!(hex(&sealed)));
        }
        let begun = self.begin(ctx, NAME, &once, &asked, |row| {
            Ok(RequestStatementResponse {
                document: paper(row)?,
            })
        });
        begun.await
    }

    /// The letter that is waiting for its fee or being made for the same request.
    async fn letter_begun(
        &self,
        ctx: &mut Context,
        papers: &dyn Papers,
        asked: &Value,
    ) -> Result<bool, Fault> {
        let Some(row) = self.read_paper(ctx, "open_paper", asked).await? else {
            return Ok(false);
        };
        let ended = row
            .instant("quote_ends")
            .is_some_and(|ends| ends <= self.clock.now());
        if row.text("state")? == "awaiting_payment" && ended {
            // A quote that has ended is of no use; what became of it is settled first.
            self.fee_known(ctx, papers, &row).await?;
            return Ok(self.read_paper(ctx, "open_paper", asked).await?.is_some());
        }
        Ok(true)
    }

    pub(crate) async fn prepare_letter(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::PrepareDocument>,
        request: PrepareDocumentRequest,
    ) -> Result<PrepareDocumentResponse, Fault> {
        const NAME: &str = "account.PrepareDocument";
        let once = Once::of(self, admitted, &request)?;
        if let Some(first) = self.answered(ctx, NAME, &once).await? {
            return Ok(first);
        }
        let account = request.account_id.to_string();
        let party = whose(admitted)?.ok_or_else(Fault::not_found)?;
        let link = link_of(ctx, &account, Some(&party)).await?;
        not_viewer(&link)?;
        let papers = self.papers()?;
        let kind = match request.kind {
            AccountDocumentKind::AccountProof => "account_proof",
            AccountDocumentKind::BalanceCertificate => "balance_certificate",
            _ => return Err(Fault::invalid("kind")),
        };
        if !balance_kind(link.kind()?) {
            return Err(Fault::invalid("account_id"));
        }
        Self::spoken(papers, &request.language)?;
        if request.kind == AccountDocumentKind::BalanceCertificate {
            let (seen, _) = self.one(ctx, &account, Some(&party)).await?;
            let known = seen.reading.as_ref().is_some_and(|r| r.booked.is_some());
            if !known {
                return Err(AccountError::SourceUnavailable.into());
            }
        }
        let id = ReportId::new(&*self.clock, &*self.random).to_string();
        let mut asked = json!({"id": id, "party": party, "account": account, "kind": kind,
            "language": request.language.as_str(), "format": "pdf",
            "now": self.clock.now().unix_millis()});
        if !self.letter_begun(ctx, papers, &asked).await? {
            let reference = self.reference(&link)?;
            let target = Target {
                kind: link.kind()?,
                reference: &reference,
            };
            let person = kit_ids::PartyId::parse(&party).map_err(|_| Fault::Damaged("party"))?;
            let wait = self.sources.settings().source_wait;
            let quoted = within(wait, papers.charge(person, target, request.kind, &id)).await;
            if let Some(fee) = quoted.map_err(|_| Fault::down())? {
                self.priced(&mut asked, &fee)?;
            }
        }
        let begun = self.begin(ctx, NAME, &once, &asked, prepared);
        begun.await
    }

    /// Writes the fee of a letter into its request. A quote that is over or asks for nothing is
    /// no quote.
    fn priced(&self, asked: &mut Value, fee: &Quoted) -> Result<(), Fault> {
        if fee.amount.minor_units() <= 0 || fee.ends_at <= self.clock.now() {
            return Err(Fault::down());
        }
        put(asked, "quote", json!(fee.quote.to_string()));
        put(asked, "fee", json!(fee.amount.minor_units()));
        put(asked, "fee_currency", json!(fee.amount.currency().code()));
        put(asked, "quote_ends", json!(fee.ends_at.unix_millis()));
        Ok(())
    }

    pub(crate) async fn fetch_paper(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::GetStatement>,
        request: GetStatementRequest,
    ) -> Result<GetStatementResponse, Fault> {
        let party = whose(admitted)?;
        let asked = json!({"id": request.document_id.to_string(), "party": party});
        let row = self.read_paper(ctx, "get_paper", &asked).await?;
        let row = row.ok_or_else(Fault::not_found)?;
        not_viewer(&row)?;
        reasoned(admitted, request.reason_code.as_ref())?;
        let document = paper(&row)?;
        if document.state == AccountDocumentState::Failed {
            return Err(AccountError::DocumentFailed.into());
        }
        let part = match request.position {
            Some(position) if document.state == AccountDocumentState::Ready => {
                let papers = self.papers()?;
                let id = row.text("id")?;
                let object = row.opened(self, "object", &format!("object:{id}"))?;
                let object = object.ok_or(Fault::Damaged("object"))?;
                let wait = self.sources.settings().source_wait;
                let file = within(wait, papers.fetch(&object)).await;
                let file = file.map_err(|_| Fault::down())?;
                // Bytes that are not those that were made are never given out.
                if hex(digest(&SHA256, &file).as_ref()) != row.text("file_hash")? {
                    return Err(Fault::Damaged("file"));
                }
                Some(file_part(&file, position, document.format)?)
            }
            _ => None,
        };
        Ok(GetStatementResponse { document, part })
    }
}

/// The answer for a letter: with its quote while the fee is not reserved.
fn prepared(row: &Row) -> Result<PrepareDocumentResponse, Fault> {
    let document = paper(row)?;
    let waiting = document.state == AccountDocumentState::AwaitingPayment;
    let quote = row.opt("quote").filter(|_| waiting);
    let quote = quote.map(kit_ids::QuoteId::parse).transpose();
    let fee = match row.number("fee").filter(|_| waiting) {
        Some(minor) => Some(Money::new(row.currency()?, minor)),
        None => None,
    };
    Ok(PrepareDocumentResponse {
        document,
        quote_id: quote.map_err(|_| Fault::Damaged("quote"))?,
        fee,
        quote_expires_at: row.instant("quote_ends").filter(|_| waiting),
    })
}

/// Writes a field of an object.
pub(crate) fn put(object: &mut Value, name: &'static str, value: Value) {
    if let Some(fields) = object.as_object_mut() {
        fields.insert(name.to_owned(), value);
    }
}
