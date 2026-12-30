// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Receipts, their verification and the list of documents.

use core::time::Duration;

use kit_class::Personal;
use kit_contract::{Hash, Language, Masked, Token};
use kit_db::{Cause, Context};
use kit_errors::GeneralError;
use kit_ids::{Instant, MovementId, ReportId};
use kit_money::{Currency, Money};
use serde_json::{Value, json};

use crate::fault::Fault;
use crate::making::balance_of;
use crate::queries::{
    AddDocument, CountVerification, DocumentByCode, DocumentByToken, DocumentsOf, LinksOfMovement,
    ReceiptOf,
};
use crate::seal::{base64, hex};
use crate::sources::{Movement, within};
use crate::statements::{file_part, kind_of, paper};
use crate::store::Row;
use crate::view::{link_of, page_size, token};
use crate::{
    AccountDocument, AccountDocumentKind, AccountDocumentState, AccountEntryState, AccountError,
    AccountFilePart, AccountFormat, AccountModule, AccountVerdict, GetReceiptRequest,
    GetReceiptResponse, ListDocumentsRequest, ListDocumentsResponse, VerifyDocumentRequest,
    VerifyDocumentResponse,
};

/// Letters and digits that are not mistaken for one another; 32, so a byte gives one evenly.
const ALPHABET: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";

/// A document of the list: a receipt, or a paper with its state.
fn document(row: &Row) -> Result<AccountDocument, Fault> {
    if row.opt("state").is_some() {
        return paper(row);
    }
    let movement = row.opt("movement_id").map(MovementId::parse);
    let short = Token::parse(row.text("short_code")?);
    Ok(AccountDocument {
        id: ReportId::parse(row.text("id")?).map_err(|_| Fault::Damaged("id"))?,
        kind: kind_of(row.text("kind")?),
        state: AccountDocumentState::Ready,
        account_id: Some(row.entity("account")?),
        movement_id: movement
            .transpose()
            .map_err(|_| Fault::Damaged("movement"))?,
        from_date: None,
        to_date: None,
        language: Language::parse(row.text("language")?).map_err(|_| Fault::Damaged("language"))?,
        format: match row.text("format")? {
            "picture" => AccountFormat::Picture,
            _ => AccountFormat::Pdf,
        },
        short_code: Some(short.map_err(|_| Fault::Damaged("short_code"))?),
        expires_at: None,
    })
}

/// The link whose own entry has the amount of the movement, so that a receipt never says
/// another amount than the history. A reversed or returned entry has none.
fn shown_by(links: Vec<Row>, movement: &Movement) -> Result<Row, Fault> {
    let currency = movement.amount.currency();
    let charges = [movement.fee, movement.tax];
    let sound = charges
        .iter()
        .all(|m| m.currency() == currency && m.minor_units() >= 0)
        && movement.parties.len() <= 10
        && movement.parties.iter().all(|p| Masked::parse(p).is_ok());
    let link = links.into_iter().find(|link| {
        link.currency().is_ok_and(|c| c == currency)
            && link.number("entry_amount") == Some(movement.amount.minor_units())
    });
    let link = link.filter(|_| sound).ok_or(Fault::Damaged("movement"))?;
    if !matches!(link.text("entry_state")?, "completed" | "pending") {
        return Err(AccountError::NoReceiptYet.into());
    }
    Ok(link)
}

/// What stands on a receipt. Nothing else is ever answered to a check.
fn content(movement: &Movement, id: MovementId, issued: Instant) -> Value {
    json!({"movement": id.to_string(), "reference": movement.reference.to_string(),
        "currency": movement.amount.currency().code(),
        "amount": movement.amount.minor_units(), "fee": movement.fee.minor_units(),
        "tax": movement.tax.minor_units(), "parties": movement.parties,
        "network_ref": movement.network_ref, "state": movement.state.code(),
        "booked_at": movement.booked_at.map(Instant::unix_millis),
        "issued_at": issued.unix_millis()})
}

/// What stands on a statement or letter, and nothing else.
fn genuine(answer: &mut VerifyDocumentResponse, row: &Row) -> Result<(), Fault> {
    let shown = paper(row)?;
    let content = row.value("content").ok_or(Fault::Damaged("content"))?;
    let content = Row::read(&content.to_string())?;
    answer.verdict = AccountVerdict::Genuine;
    answer.kind = Some(shown.kind);
    answer.masked_number = content.opt("number").map(|n| Personal::new(n.to_owned()));
    answer.from_date = shown.from_date;
    answer.to_date = shown.to_date;
    answer.balance = balance_of(&content)?;
    Ok(())
}

impl AccountModule {
    /// A random token of 128 bits and a short code for a document (ACC-042).
    pub(crate) fn code(&self) -> (String, String) {
        let mut secret = [0_u8; 16];
        self.random.fill(&mut secret);
        let mut chosen = [0_u8; 10];
        self.random.fill(&mut chosen);
        let short = chosen
            .iter()
            .filter_map(|b| ALPHABET.get(usize::from(b % 32)))
            .map(|b| char::from(*b));
        (base64(&secret, true), short.collect())
    }

    async fn movement_now(&self, id: MovementId) -> Result<Option<Movement>, Fault> {
        let wait = self.sources.settings().source_wait;
        let read = within(wait, self.sources.movement(id)).await;
        let movement = read.map_err(|_| Fault::down())?;
        // The answer for another movement is no answer.
        if movement.as_ref().is_some_and(|m| m.id != id) {
            return Err(Fault::down());
        }
        Ok(movement)
    }

    /// The receipt of the party for a completed payment, made at the first request.
    async fn issued(
        &self,
        ctx: &mut Context,
        link: &Row,
        movement: (MovementId, &Movement),
        language: &str,
        format: AccountFormat,
    ) -> Result<Row, Fault> {
        let (id, movement) = movement;
        let document = ReportId::new(&*self.clock, &*self.random).to_string();
        let (secret, short) = self.code();
        let hash = self.keys.hash("document", &[secret.as_bytes()]);
        let sealed = self.keys.seal(&format!("token:{document}"), &secret)?;
        let (party, account) = (link.text("party")?, link.text("id")?);
        let content = content(movement, id, self.clock.now()).to_string();
        let now = self.clock.now().unix_millis();
        let movement_id = id.to_string();
        let format = match format {
            AccountFormat::Picture => "picture",
            _ => "pdf",
        };
        let rows = ctx
            .transaction_boxed::<_, Fault, _>(Cause::operation("account.GetReceipt"), |tx| {
                let (document, content, movement_id) = (&document, &content, &movement_id);
                let (hash, sealed, short) = (&hash, &sealed, &short);
                Box::pin(async move {
                    let key = (party, &**movement_id, language);
                    if tx.all::<ReceiptOf>(key).await?.is_empty() {
                        let params = (
                            &**document,
                            party,
                            account,
                            &**movement_id,
                            language,
                            format,
                            &**content,
                            &**hash,
                            &**sealed,
                            &**short,
                            now,
                        );
                        tx.run::<AddDocument>(params).await?;
                    }
                    Ok(tx.all::<ReceiptOf>(key).await?)
                })
            })
            .await?;
        Row::all(rows)?
            .into_iter()
            .next()
            .ok_or(Fault::Damaged("receipt"))
    }

    pub(crate) async fn receipt(
        &self,
        ctx: &mut Context,
        party: Option<String>,
        request: GetReceiptRequest,
    ) -> Result<GetReceiptResponse, Fault> {
        if !matches!(request.format, AccountFormat::Pdf | AccountFormat::Picture) {
            return Err(Fault::invalid("format"));
        }
        let movement_id = request.movement_id.to_string();
        let asked = movement_id.clone();
        let rows = ctx
            .read_boxed::<_, Fault, _>(|rx| {
                let (movement, party) = (asked.clone(), party.clone());
                Box::pin(async move {
                    let params = (&*movement, party.as_deref());
                    Ok(rx.all::<LinksOfMovement>(params).await?)
                })
            })
            .await?;
        let links = Row::all(rows)?;
        if links.is_empty() {
            return Err(Fault::not_found());
        }
        let movement = self.movement_now(request.movement_id).await?;
        let movement = movement.ok_or_else(Fault::not_found)?;
        if movement.state != AccountEntryState::Completed {
            return Err(AccountError::NoReceiptYet.into());
        }
        let link = shown_by(links, &movement)?;
        let language = match &request.language {
            Some(language) => language.to_string(),
            None => "en".to_owned(),
        };
        let movement = (request.movement_id, &movement);
        let row = self
            .issued(ctx, &link, movement, &language, request.format)
            .await?;
        let part = self.part(&row, request.format, request.position).await?;
        let mut document = document(&row)?;
        document.format = request.format;
        Ok(GetReceiptResponse { document, part })
    }

    async fn part(
        &self,
        row: &Row,
        format: AccountFormat,
        position: u32,
    ) -> Result<AccountFilePart, Fault> {
        let id = row.text("id")?;
        let secret = row
            .opened(self, "token", &format!("token:{id}"))?
            .ok_or(Fault::Damaged("token"))?;
        let language =
            Language::parse(row.text("language")?).map_err(|_| Fault::Damaged("language"))?;
        let mut content = row
            .value("content")
            .cloned()
            .ok_or(Fault::Damaged("content"))?;
        // The masks stand as the movement gave them; no number is added.
        if let Some(object) = content.as_object_mut() {
            object.insert("short_code".into(), json!(row.text("short_code")?));
        }
        let content = content.to_string();
        let wait = self.sources.settings().source_wait;
        let rendering = self.sources.render(&content, &secret, format, &language);
        let file = within(wait, rendering).await.map_err(|_| Fault::down())?;
        file_part(&file, position, format)
    }

    /// Counts the check for its network address and refuses above the limit of one minute. All
    /// callers without an address share one count (W-0027 no. 5).
    async fn counted(&self, ctx: &mut Context, network: Option<&Hash>) -> Result<(), Fault> {
        let address = network.map(|hash| self.keys.hash("network", &[hash.as_str().as_bytes()]));
        let address = address.map_or_else(String::new, |hash| hex(&hash));
        let limit = self.sources.settings().bounded().verify_rate;
        let limit = i32::try_from(limit).unwrap_or(i32::MAX);
        let address = address.as_str();
        let allowed = ctx
            .transaction_boxed::<_, Fault, _>(Cause::operation("account.VerifyDocument"), |tx| {
                Box::pin(async move {
                    let asked = (address, limit);
                    Ok(tx.optional::<CountVerification>(asked).await?)
                })
            })
            .await?;
        if allowed != Some((true,)) {
            return Err(Fault::General(GeneralError::TooManyRequests {
                after: Duration::from_secs(60),
            }));
        }
        Ok(())
    }

    pub(crate) async fn verify(
        &self,
        ctx: &mut Context,
        network: Option<&Hash>,
        request: VerifyDocumentRequest,
    ) -> Result<VerifyDocumentResponse, Fault> {
        self.counted(ctx, network).await?;
        let (by_token, value) = match (&request.token, &request.short_code) {
            (Some(token), None) => (true, token.as_str().to_owned()),
            (None, Some(short)) => (false, short.as_str().to_owned()),
            _ => return Err(Fault::invalid("token")),
        };
        let hash = self.keys.hash("document", &[value.as_bytes()]);
        let rows = ctx
            .read_boxed::<_, Fault, _>(|rx| {
                let (hash, value) = (hash.clone(), value.clone());
                Box::pin(async move {
                    Ok(if by_token {
                        rx.all::<DocumentByToken>((&hash,)).await?
                    } else {
                        rx.all::<DocumentByCode>((&value,)).await?
                    })
                })
            })
            .await?;
        let mut answer = VerifyDocumentResponse {
            verdict: AccountVerdict::Unknown,
            kind: None,
            state: None,
            movement_reference: None,
            amount: None,
            fee: None,
            tax: None,
            booked_at: None,
            masked_parties: Vec::new(),
            masked_number: None,
            from_date: None,
            to_date: None,
            balance: None,
        };
        let Some(row) = Row::all(rows)?.into_iter().next() else {
            let asked = if by_token {
                json!({"token_hash": hex(&hash)})
            } else {
                json!({"short_code": value})
            };
            if let Some(row) = self.read_paper(ctx, "check_paper", &asked).await? {
                genuine(&mut answer, &row)?;
            }
            return Ok(answer);
        };
        let printed = Row::read(
            &row.value("content")
                .ok_or(Fault::Damaged("content"))?
                .to_string(),
        )?;
        let id =
            MovementId::parse(printed.text("movement")?).map_err(|_| Fault::Damaged("movement"))?;
        // The state is read now; where it cannot be read, nothing is said to be so.
        let movement = self.movement_now(id).await?.ok_or_else(Fault::down)?;
        // A receipt exists only of a completed payment, and only of one with its reference.
        if movement.reference.to_string() != printed.text("reference")?
            || matches!(
                movement.state,
                AccountEntryState::Pending | AccountEntryState::Failed
            )
        {
            return Err(Fault::down());
        }
        let currency =
            Currency::parse(printed.text("currency")?).map_err(|_| Fault::Damaged("currency"))?;
        let money = |name| {
            printed
                .number(name)
                .map(|minor| Money::new(currency, minor))
        };
        let parties = printed.value("parties").and_then(Value::as_array);
        answer.verdict = AccountVerdict::Genuine;
        answer.kind = Some(AccountDocumentKind::Receipt);
        answer.state = Some(movement.state);
        answer.movement_reference = Some(movement.reference);
        answer.amount = money("amount");
        answer.fee = money("fee");
        answer.tax = money("tax");
        answer.booked_at = printed.instant("booked_at");
        answer.masked_parties = parties
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .map(|p| Personal::new(p.to_owned()))
            .collect();
        Ok(answer)
    }

    pub(crate) async fn documents(
        &self,
        ctx: &mut Context,
        party: Option<String>,
        request: ListDocumentsRequest,
    ) -> Result<ListDocumentsResponse, Fault> {
        let account = request.account_id.to_string();
        let link = link_of(ctx, &account, party.as_deref()).await?;
        let size = page_size(request.page_size)?;
        let owner = link.text("party")?.to_owned();
        let scope = format!("documents|{owner}|{account}");
        let after = match &request.page_token {
            Some(t) => {
                let body = self.keys.read_mark(&scope, t.as_str())?;
                let fields = body.split_once('.');
                let fields = fields.and_then(|(at, id)| Some((at.parse().ok()?, id.to_owned())));
                Some(fields.ok_or(Fault::invalid("page_token"))?)
            }
            None => None,
        };
        let take = i64::try_from(size.saturating_add(1)).unwrap_or(i64::MAX);
        let rows = ctx
            .read_boxed::<_, Fault, _>(|rx| {
                let (owner, account, after) = (owner.clone(), account.clone(), after.clone());
                Box::pin(async move {
                    let at: i64 = after.as_ref().map_or(0, |a: &(i64, String)| a.0);
                    let id = after.as_ref().map(|a| &*a.1);
                    let params = (&*owner, &*account, at, id, take);
                    Ok(rx.all::<DocumentsOf>(params).await?)
                })
            })
            .await?;
        let rows = Row::all(rows)?;
        let next = match rows.get(size.saturating_sub(1)) {
            Some(last) if rows.len() > size => {
                let at = last
                    .number("created_at")
                    .ok_or(Fault::Damaged("created_at"))?;
                let body = format!("{at}.{}", last.text("id")?);
                Some(token(&self.keys.mark(&scope, &body))?)
            }
            _ => None,
        };
        let documents = rows.iter().take(size).map(document);
        Ok(ListDocumentsResponse {
            documents: documents.collect::<Result<_, _>>()?,
            next_page_token: next,
        })
    }
}
