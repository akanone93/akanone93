// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The worker of papers: it learns of fees, makes files, settles the fee and deletes what has
//! passed its time. Every step can be repeated: what a stop has left is taken up when the lease
//! of the paper has ended.

use aws_lc_rs::digest::{SHA256, digest};
use kit_class::Personal;
use kit_contract::{Refusal, WebAddress};
use kit_db::{Cause, Context};
use kit_events::write;
use kit_ids::{Instant, MovementId, PartyId, QuoteId, ReportId};
use kit_money::Money;
use serde_json::{Value, json};

use crate::fault::Fault;
use crate::history::DAY;
use crate::papers::{Charged, FeeOrder, Papers, Sheet};
use crate::queries::PaperChange;
use crate::seal::{hex, unhex};
use crate::sheet::{Sheets, only};
use crate::sources::{Target, within};
use crate::statements::{kind_of, put};
use crate::store::Row;
use crate::view::{link_of, mask, span};
use crate::{
    AccountDocumentKind, AccountError, AccountEvent, AccountModule, AccountStatementReady,
};

/// How many entries are read at once.
const PAGE: usize = 1000;
/// How many papers one run takes, so that it ends within the time of a job.
const RUN: usize = 20;

/// Why a paper was not made at this attempt.
enum Stop {
    /// The older history is on its way: this is no failed attempt.
    Later,
    /// Another attempt can help.
    Again,
    /// None can.
    Never,
    /// The database did not answer; the paper stays as it is.
    Broken(Fault),
}

impl From<Fault> for Stop {
    fn from(fault: Fault) -> Self {
        match fault {
            Fault::Refused(AccountError::HistoryPreparing) => Self::Later,
            Fault::Database(_) => Self::Broken(fault),
            Fault::General(_) => Self::Again,
            Fault::Refused(_) | Fault::Damaged(_) => Self::Never,
        }
    }
}

/// A file with what is stored of it.
struct Made {
    file: Vec<u8>,
    content: Value,
    /// The token of its QR code and its short code; a file with values has none.
    code: Option<(String, String)>,
}

impl AccountModule {
    /// Makes papers and settles their fees until nothing is due. A job calls it often.
    ///
    /// # Errors
    /// Those of the database.
    pub async fn make_papers(&self, ctx: &mut Context) -> Result<usize, Refusal<AccountError>> {
        let papers = self.papers()?;
        let mut done = 0;
        while done < RUN {
            let now = self.clock.now().unix_millis();
            let until = now.saturating_add(span(papers.rules().work));
            let asked = json!({"now": now, "until": until, "count": 1});
            let taken = self.change_paper(ctx, "take_papers", &asked).await?;
            let Some(row) = taken.first() else { break };
            self.go_on(ctx, papers, &row).await?;
            done = done.saturating_add(1);
        }
        Ok(done)
    }

    /// The next step of one paper.
    async fn go_on(&self, ctx: &mut Context, papers: &dyn Papers, row: &Row) -> Result<(), Fault> {
        if row.text("state")? == "failed" && !row.yes("told") {
            let id = row.text("id")?;
            let wait = self.sources.settings().source_wait;
            if within(wait, papers.alert(id)).await.is_ok() {
                self.change_paper(ctx, "paper_told", &json!({"id": id}))
                    .await?;
            }
        }
        if row.opt("fee_order").is_some() && !row.yes("fee_done") {
            return self.settle_fee(ctx, papers, row).await;
        }
        match row.text("state")? {
            "awaiting_payment" => self.fee_known(ctx, papers, row).await,
            "producing" => self.attempt(ctx, papers, row).await,
            _ => Ok(()),
        }
    }

    /// Learns from `movement` what became of the quote of a letter. No answer changes nothing.
    pub(crate) async fn fee_known(
        &self,
        ctx: &mut Context,
        papers: &dyn Papers,
        row: &Row,
    ) -> Result<(), Fault> {
        let quote = QuoteId::parse(row.text("quote")?).map_err(|_| Fault::Damaged("quote"))?;
        let ends = row.instant("quote_ends");
        // Read before the question: a quote that ended before it can no longer be submitted.
        let over = ends.is_none_or(|ends| ends <= self.clock.now());
        let wait = self.sources.settings().source_wait;
        let movement = match within(wait, papers.charged(quote)).await {
            Ok(Charged::Reserved(movement)) => Some(movement.to_string()),
            Ok(Charged::Refused) => None,
            Ok(Charged::Waiting) if over => None,
            Ok(Charged::Waiting) | Err(_) => return Ok(()),
        };
        let now = self.clock.now().unix_millis();
        let answer = json!({"id": row.text("id")?, "movement": movement, "now": now});
        self.change_paper(ctx, "fee_answer", &answer).await?;
        Ok(())
    }

    /// `movement` says that something became of the quote of a letter. What it was is asked,
    /// not taken from the message.
    ///
    /// # Errors
    /// Those of the database.
    pub async fn letter_paid(
        &self,
        ctx: &mut Context,
        quote: QuoteId,
    ) -> Result<(), Refusal<AccountError>> {
        let papers = self.papers()?;
        let asked = json!({"quote": quote.to_string()});
        if let Some(row) = self.read_paper(ctx, "paper_by_quote", &asked).await?
            && row.opt("movement").is_none()
        {
            self.fee_known(ctx, papers, &row).await?;
        }
        Ok(())
    }

    /// Books or releases the fee; only then a letter is ready.
    async fn settle_fee(
        &self,
        ctx: &mut Context,
        papers: &dyn Papers,
        row: &Row,
    ) -> Result<(), Fault> {
        let id = row.text("id")?;
        let movement = row.text("movement")?;
        let movement = MovementId::parse(movement).map_err(|_| Fault::Damaged("movement"))?;
        let word = row.text("fee_order")?;
        let order = match word {
            "book" => FeeOrder::Book,
            _ => FeeOrder::Release,
        };
        let wait = self.sources.settings().source_wait;
        let Ok(done) = within(wait, papers.settle(id, movement, order)).await else {
            return Ok(());
        };
        let asked = json!({"id": id, "order": word, "done": done});
        self.finish(ctx, "fee_settled", &asked).await?;
        Ok(())
    }

    /// A change that can make a paper ready, with its event in the same transaction. Says
    /// whether it changed anything.
    async fn finish(
        &self,
        ctx: &mut Context,
        name: &'static str,
        request: &Value,
    ) -> Result<bool, Fault> {
        let request = request.to_string();
        ctx.transaction_boxed::<_, Fault, _>(Cause::job("account.Papers"), |tx| {
            let request = &request;
            Box::pin(async move {
                let answer = tx.optional::<PaperChange>((name, request)).await?;
                let answer = answer.and_then(|(text,)| text);
                let answer = Row::read(&answer.ok_or(Fault::Damaged("paper"))?)?;
                let paper = answer.value("paper").ok_or(Fault::Damaged("paper"))?;
                let row = Row::read(&paper.to_string())?;
                let changed = answer.yes("changed");
                if changed && row.text("state")? == "ready" {
                    let event = AccountStatementReady {
                        party_id: PartyId::parse(row.text("party")?)
                            .map_err(|_| Fault::Damaged("party"))?,
                        document_id: ReportId::parse(row.text("id")?)
                            .map_err(|_| Fault::Damaged("id"))?,
                        kind: kind_of(row.text("kind")?),
                    };
                    let account = row.entity("account")?;
                    write(tx, account, &AccountEvent::StatementReady(event)).await?;
                }
                Ok(changed)
            })
        })
        .await
    }

    /// One attempt to make a paper within its time.
    async fn attempt(
        &self,
        ctx: &mut Context,
        papers: &dyn Papers,
        row: &Row,
    ) -> Result<(), Fault> {
        let work = tokio::time::timeout(papers.rules().work, self.make(ctx, papers, row));
        let stopped = match work.await.unwrap_or(Err(Stop::Again)) {
            Ok(()) | Err(Stop::Later) => return Ok(()),
            Err(Stop::Broken(fault)) => return Err(fault),
            Err(stopped) => stopped,
        };
        let now = self.clock.now().unix_millis();
        let tries = row.number("attempts").unwrap_or(0).saturating_add(1);
        let again = span(papers.rules().again).saturating_mul(tries);
        let failed = json!({"id": row.text("id")?, "now": now,
            "final": matches!(stopped, Stop::Never), "again": now.saturating_add(again)});
        self.change_paper(ctx, "paper_failed", &failed).await?;
        Ok(())
    }

    async fn make(&self, ctx: &mut Context, papers: &dyn Papers, row: &Row) -> Result<(), Stop> {
        let id = row.text("id")?;
        let made = self.produced(ctx, papers, row).await?;
        let hash = hex(digest(&SHA256, &made.file).as_ref());
        // The name holds the hash, so that two attempts never write over one another.
        let kept = papers.keep(&format!("{id}-{hash}"), &made.file).await;
        let object = kept.map_err(|_| Stop::Again)?;
        let sealed = self.keys.seal(&format!("object:{id}"), &object)?;
        let now = self.clock.now().unix_millis();
        let expires = now.saturating_add(span(papers.rules().bounded().document_keep));
        let mut asked = json!({"id": id, "object": hex(&sealed), "hash": hash,
            "content": made.content, "now": now, "expires": expires});
        if let Some((secret, short)) = &made.code {
            let token = self.keys.seal(&format!("token:{id}"), secret)?;
            let hash = self.keys.hash("document", &[secret.as_bytes()]);
            put(&mut asked, "token", json!(hex(&token)));
            put(&mut asked, "token_hash", json!(hex(&hash)));
            put(&mut asked, "short_code", json!(short));
        }
        if !self.finish(ctx, "paper_made", &asked).await? {
            // Another attempt was first; this file belongs to nothing.
            let _ = papers.remove(&object).await;
        }
        Ok(())
    }

    /// The paper as a file. Nothing is issued unless everything on it is known.
    async fn produced(
        &self,
        ctx: &mut Context,
        papers: &dyn Papers,
        row: &Row,
    ) -> Result<Made, Stop> {
        let link = link_of(ctx, row.text("account")?, Some(row.text("party")?)).await?;
        let reference = self.reference(&link)?;
        let target = Target {
            kind: link.kind()?,
            reference: &reference,
        };
        let party = PartyId::parse(row.text("party")?).map_err(|_| Fault::Damaged("party"))?;
        let number = link.opened(self, "number", &format!("number:{}", link.text("id")?))?;
        let mut stored = json!({"number": number.as_deref().map(mask),
            "from": row.opt("from"), "to": row.opt("to")});
        let mut printed = match kind_of(row.text("kind")?) {
            AccountDocumentKind::Statement => {
                let sheets = self.lines(ctx, papers, row, &link).await?;
                if row.text("format")? == "csv" {
                    let file = sheets.csv().into_bytes();
                    let code = None;
                    return Ok(Made {
                        file,
                        content: stored,
                        code,
                    });
                }
                sheets.page()
            }
            AccountDocumentKind::BalanceCertificate => {
                let read = self
                    .sources
                    .balance(target)
                    .await
                    .map_err(|_| Stop::Again)?;
                let booked = only(link.currency()?, read.booked)?;
                put(&mut stored, "balance", json!(booked.minor_units()));
                put(&mut stored, "currency", json!(booked.currency().code()));
                json!({"balance": booked.to_decimal_text(), "currency": booked.currency().code(),
                    "as_of": read.as_of.to_string()})
            }
            _ => json!({"currency": link.currency()?.code()}),
        };
        let holder = papers
            .holder(party, target)
            .await
            .map_err(|_| Stop::Again)?;
        let shown = |value: &Personal<String>| json!(value.reveal_for(&crate::view::Use));
        put(&mut printed, "holder", shown(&holder.name));
        put(&mut printed, "number", shown(&holder.number));
        put(&mut printed, "from", json!(row.opt("from")));
        put(&mut printed, "to", json!(row.opt("to")));
        put(
            &mut printed,
            "issued_at",
            json!(self.clock.now().to_string()),
        );
        put(
            &mut stored,
            "number",
            json!(mask(holder.number.reveal_for(&crate::view::Use))),
        );
        let (secret, short) = self.code();
        let file = self.page(papers, row, &printed, (&secret, &short)).await?;
        let code = Some((secret, short));
        Ok(Made {
            file,
            content: stored,
            code,
        })
    }

    async fn page(
        &self,
        papers: &dyn Papers,
        row: &Row,
        content: &Value,
        code: (&str, &str),
    ) -> Result<Vec<u8>, Stop> {
        let base = papers.rules().verify_base;
        let plain = !base.contains(['?', '#', '@']);
        let address = format!("{}/{}", base.trim_end_matches('/'), code.0);
        let address = WebAddress::parse(&address).ok().filter(|_| plain);
        let address = address.ok_or(Stop::Again)?;
        let language = row.text("language")?;
        let language = kit_contract::Language::parse(language);
        let language = language.map_err(|_| Fault::Damaged("language"))?;
        let protection = match row.opt("protection") {
            Some(sealed) => Some(self.keys.open_bytes("protection", &unhex(sealed)?)?),
            None => None,
        };
        let sheet = Sheet {
            kind: kind_of(row.text("kind")?),
            content,
            address: address.as_str(),
            short_code: code.1,
            language: &language,
            protection: protection.as_deref(),
        };
        let file = papers.make(sheet).await.map_err(|_| Stop::Again)?;
        // A file that is no PDF was not made.
        if !file.starts_with(b"%PDF-") {
            return Err(Stop::Again);
        }
        Ok(file)
    }

    /// The entries of the period, whose sum is checked against the source itself (ACC-051).
    async fn lines(
        &self,
        ctx: &mut Context,
        papers: &dyn Papers,
        row: &Row,
        link: &Row,
    ) -> Result<Sheets, Stop> {
        let from = row.instant("starts_at").ok_or(Fault::Damaged("from"))?;
        let to = row.instant("closes_at").ok_or(Fault::Damaged("to"))?;
        self.known_until(ctx, link, from, to).await?;
        let reference = self.reference(link)?;
        let target = Target {
            kind: link.kind()?,
            reference: &reference,
        };
        let bounds = papers.bounds(target, from, to).await;
        let (opening, closing) = bounds.map_err(|_| Stop::Again)?;
        let currency = link.currency()?;
        let (opening, closing) = (only(currency, opening)?, only(currency, closing)?);
        let most = usize::try_from(papers.rules().most_entries).unwrap_or(usize::MAX);
        let mut sheets = Sheets::from(opening);
        let mut asked = json!({"link": link.text("row")?, "party": link.text("party")?,
            "from": from.unix_millis(), "to": to.unix_millis(), "count": PAGE});
        loop {
            let page = self.read_paper(ctx, "booked_entries", &asked).await?;
            let page = page.ok_or(Fault::Damaged("entries"))?.rows();
            for entry in &page {
                let source = entry.opt("name_from").unwrap_or_default();
                sheets.add(self, entry, &format!("payee:{source}"))?;
            }
            if sheets.lines.len() > most {
                return Err(Stop::Never);
            }
            let Some(last) = page.last().filter(|_| page.len() == PAGE) else {
                break;
            };
            put(&mut asked, "after", json!(last.number("at")));
            put(&mut asked, "after_id", json!(last.text("id")?));
        }
        if !sheets.agree(closing) {
            return Err(Stop::Never);
        }
        Ok(sheets)
    }

    /// The index holds everything of the period, also what is older than it lists directly.
    async fn known_until(
        &self,
        ctx: &mut Context,
        link: &Row,
        from: Instant,
        to: Instant,
    ) -> Result<(), Stop> {
        let complete = link.instant("complete_to");
        let complete = complete.ok_or(Fault::Damaged("complete_to"))?;
        if complete < to {
            let since = Some(complete).filter(|at| at.unix_millis() > 0);
            if self.repair(ctx, link, since).await? < to {
                return Err(Stop::Again);
            }
        }
        let online = i64::from(self.sources.settings().bounded().history_online);
        let online = online.saturating_mul(31_i64.saturating_mul(DAY));
        let listed = self.clock.now().unix_millis().saturating_sub(online);
        if from.unix_millis() < listed {
            self.older(ctx, link.id("row")?).await?;
        }
        Ok(())
    }

    /// Begins the statements of the month before when their day has come, each once. A job
    /// calls it every day; it goes on until no account is left.
    ///
    /// # Errors
    /// Those of the database.
    pub async fn begin_monthly(&self, ctx: &mut Context) -> Result<i64, Refusal<AccountError>> {
        let rules = self.papers()?.rules().bounded();
        let language = rules.languages.first().ok_or(Fault::Damaged("languages"))?;
        let mut all = 0_i64;
        loop {
            let ids = (0..PAGE).map(|_| ReportId::new(&*self.clock, &*self.random).to_string());
            let asked = json!({"now": self.clock.now().unix_millis(), "day": rules.monthly_day,
                "language": language.as_str(), "ids": ids.collect::<Vec<_>>()});
            let begun = self.change_paper(ctx, "begin_monthly", &asked).await?;
            let begun = begun.number("begun").unwrap_or(0);
            all = all.saturating_add(begun);
            if begun == 0 {
                return Ok(all);
            }
        }
    }

    /// Deletes the files whose time has passed. What stands on them can still be checked.
    ///
    /// # Errors
    /// Those of the database.
    pub async fn expire_papers(&self, ctx: &mut Context) -> Result<usize, Refusal<AccountError>> {
        let papers = self.papers()?;
        let wait = self.sources.settings().source_wait;
        let asked = json!({"now": self.clock.now().unix_millis(), "count": 100});
        let rows = self.read_paper(ctx, "expiring", &asked).await?;
        let rows = rows.map_or_else(Vec::new, Row::rows);
        let mut gone = 0_usize;
        for row in &rows {
            let id = row.text("id")?;
            let object = row.opened(self, "object", &format!("object:{id}"))?;
            let object = object.ok_or(Fault::Damaged("object"))?;
            // The state follows the file: until it is deleted, the paper is not expired.
            if within(wait, papers.remove(&object)).await.is_err() {
                continue;
            }
            let asked = json!({"id": id, "now": self.clock.now().unix_millis()});
            self.change_paper(ctx, "paper_expired", &asked).await?;
            gone = gone.saturating_add(1);
        }
        Ok(gone)
    }
}

/// The amount that a certificate printed.
pub(crate) fn balance_of(content: &Row) -> Result<Option<Money>, Fault> {
    if content.opt("currency").is_none() {
        return Ok(None);
    }
    content.money("balance")
}
