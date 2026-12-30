// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Notices about current frauds (`TRS-070`, `TRS-071`): published by two members of staff, in
//! every active language, with an end.

use kit_class::Purpose;
use kit_contract::{
    Admitted, Evidence, PersonalNote, PersonalText, Principal, Refusal, Signed, UuidText,
};
use kit_db::{At, Cause, Context, RowId, Tx};
use kit_errors::GeneralError;
use kit_flow::{Boundary, Moment};

use crate::fault::Fault;
use crate::module::{TrustModule, row};
use crate::once::Once;
use crate::ports::{NoticeLimits, Ports};
use crate::queries::{
    EndNotice, InsertNotice, InsertTexts, LockNotices, NoteRead, NoticesFor, OpenNotices,
    UnreadNotices,
};
use crate::{
    EndFraudNoticeRequest, EndFraudNoticeResponse, PublishFraudNoticeRequest,
    PublishFraudNoticeResponse, TrustError, TrustNotice, TrustNoticeText, op,
};

/// The most words of the text of a notice.
const MOST_WORDS: usize = 60;

/// The text of a notice is kept so that it can be shown.
struct Keeping;

impl Purpose for Keeping {
    fn name(&self) -> &'static str {
        "keep_notice"
    }
}

fn signed(principal: &Principal) -> Result<&Signed, Fault> {
    match principal.evidence() {
        Evidence::Staff(signed) => Ok(signed),
        _ => Err(Fault::General(GeneralError::NotAllowed)),
    }
}

/// The texts as columns.
#[derive(Default)]
struct Texts {
    languages: Vec<String>,
    titles: Vec<String>,
    bodies: Vec<String>,
}

/// One text for every active language, and no other.
fn columns(texts: &[TrustNoticeText], active: &[String]) -> Result<Texts, Fault> {
    let bad = Fault::invalid("texts");
    let mut found = Texts::default();
    for text in texts {
        let language = text.language.as_str().to_owned();
        let title = text.title.reveal_for(&Keeping).clone();
        let body = text.text.text().reveal_for(&Keeping).clone();
        let words = body.split_whitespace().count();
        if found.languages.contains(&language)
            || !active.contains(&language)
            || title.trim().is_empty()
            || !(1..=MOST_WORDS).contains(&words)
        {
            return Err(bad);
        }
        found.languages.push(language);
        found.titles.push(title);
        found.bodies.push(body);
    }
    if active.iter().any(|a| !found.languages.contains(a)) {
        return Err(bad);
    }
    Ok(found)
}

async fn save(
    tx: &mut Tx<'_>,
    request: &PublishFraudNoticeRequest,
    limits: NoticeLimits,
    texts: &Texts,
    by: (RowId, RowId),
) -> Result<RowId, Fault> {
    tx.optional::<LockNotices>(()).await?;
    let (open, now) = tx
        .optional::<OpenNotices>(())
        .await?
        .ok_or(Fault::Damaged("count"))?;
    let (from, until) = (At(request.from), At(request.until));
    if until.0 <= from.0 || until.0 <= now.0 || until.0 > from.later(limits.life).0 {
        return Err(Fault::invalid("until"));
    }
    if open >= i64::from(limits.most) {
        return Err(TrustError::NoticeLimit.into());
    }
    let mut warnings: Vec<String> = request
        .warnings
        .iter()
        .map(|w| w.code().to_owned())
        .collect();
    warnings.sort_unstable();
    warnings.dedup();
    let params = (
        &warnings[..],
        from,
        until,
        by.0,
        by.1,
        i16::from(limits.most),
    );
    let (id,) = tx
        .optional::<InsertNotice>(params)
        .await?
        .ok_or(Fault::Damaged("notice"))?;
    let columns = (
        id,
        &texts.languages[..],
        &texts.titles[..],
        &texts.bodies[..],
    );
    tx.run::<InsertTexts>(columns).await?;
    Ok(id)
}

fn uuid_of(id: RowId) -> Result<UuidText, Fault> {
    let hex = crate::stop::hex(id.as_bytes());
    let parts = [0..8, 8..12, 12..16, 16..20, 20..32]
        .into_iter()
        .map(|range| hex.get(range))
        .collect::<Option<Vec<_>>>();
    let text = parts.ok_or(Fault::Damaged("notice"))?.join("-");
    UuidText::parse(&text).map_err(|_| Fault::Damaged("notice"))
}

fn id_of(text: &UuidText) -> Result<RowId, Fault> {
    let digits: String = text.as_str().chars().filter(|c| *c != '-').collect();
    let id = u128::from_str_radix(&digits, 16).map_err(|_| Fault::invalid("noticeId"))?;
    Ok(row(id.to_be_bytes()))
}

impl<P: Ports> TrustModule<P> {
    pub(crate) async fn publish(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::PublishFraudNotice>,
        request: PublishFraudNoticeRequest,
    ) -> Result<PublishFraudNoticeResponse, Fault> {
        let signed = signed(admitted.principal())?;
        let first = signed.staff();
        let second = signed.second().filter(|second| *second != first);
        let second = second.ok_or(Fault::General(GeneralError::ApprovalRequired))?;
        let once = Once::of(&self.keys, admitted, &request, &first.to_string())?;
        if let Some(answer) = once.first(tx).await? {
            return Ok(answer);
        }
        let limits = self.ask(self.ports.notice_limits()).await;
        let limits = limits.ok_or_else(Fault::unanswered)?;
        let active = self.active_languages().await?;
        let active: Vec<String> = active.iter().map(|l| l.as_str().to_owned()).collect();
        let texts = columns(&request.texts, &active)?;
        let by = (row(first.to_bytes()), row(second.to_bytes()));
        let id = save(tx, &request, limits, &texts, by).await?;
        let answer = PublishFraudNoticeResponse {
            notice_id: uuid_of(id)?,
        };
        once.keep(tx, &answer).await?;
        Ok(answer)
    }

    pub(crate) async fn end_notice(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::EndFraudNotice>,
        request: EndFraudNoticeRequest,
    ) -> Result<EndFraudNoticeResponse, Fault> {
        let by = signed(admitted.principal())?.staff();
        let once = Once::of(&self.keys, admitted, &request, &by.to_string())?;
        if let Some(answer) = once.first(tx).await? {
            return Ok(answer);
        }
        let params = (id_of(&request.notice_id)?, row(by.to_bytes()));
        if tx.run::<EndNotice>(params).await? != 1 {
            return Err(Fault::not_found());
        }
        let answer = EndFraudNoticeResponse {};
        once.keep(tx, &answer).await?;
        Ok(answer)
    }

    /// The active notices that belong to one of these warnings.
    pub(crate) async fn notices_for(
        &self,
        ctx: &mut Context,
        warnings: Vec<String>,
    ) -> Result<Vec<TrustNotice>, Fault> {
        let warnings = &warnings;
        let rows = ctx
            .read_boxed(|rx| {
                Box::pin(async move {
                    let rows = rx.all::<NoticesFor>((&warnings[..],)).await;
                    rows.map_err(Fault::from)
                })
            })
            .await?;
        grouped(rows)
    }

    /// The active notices that this person has not read, for the start page (`TRS-071`).
    ///
    /// # Errors
    /// `NotFound` for a caller that is no signed-in person, and without the database.
    pub async fn start_page_notices(
        &self,
        ctx: &mut Context,
        principal: &Principal,
    ) -> Result<Vec<TrustNotice>, Refusal<TrustError>> {
        let party = row(principal.party().ok_or_else(Fault::not_found)?.to_bytes());
        let rows = ctx
            .read_boxed(|rx| {
                Box::pin(async move {
                    let rows = rx.all::<UnreadNotices>((party,)).await;
                    rows.map_err(Fault::from)
                })
            })
            .await?;
        Ok(grouped(rows)?)
    }

    /// The person has read the notice; it leaves the start page of this person.
    ///
    /// # Errors
    /// `NotFound` for a caller that is no signed-in person, and without the database.
    pub async fn note_notice_read(
        &self,
        ctx: &mut Context,
        principal: &Principal,
        notice: &UuidText,
    ) -> Result<(), Refusal<TrustError>> {
        let party = row(principal.party().ok_or_else(Fault::not_found)?.to_bytes());
        let notice = id_of(notice)?;
        self.boundaries.step_boundary(Boundary::new(
            "trust.NoteNoticeRead",
            "note_notice_read 1",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation("trust.NoteNoticeRead"), |tx| {
            Box::pin(async move {
                tx.run::<NoteRead>((party, notice)).await?;
                Ok::<_, Fault>(())
            })
        })
        .await?;
        Ok(())
    }
}

fn grouped(rows: Vec<(RowId, String, String, String)>) -> Result<Vec<TrustNotice>, Fault> {
    let mut notices: Vec<TrustNotice> = Vec::new();
    for (id, language, title, body) in rows {
        let damaged = |_| Fault::Damaged("notice");
        let text = TrustNoticeText {
            language: kit_contract::Language::parse(&language).map_err(damaged)?,
            title: PersonalText::new(title),
            text: PersonalNote::parse(body).map_err(damaged)?,
        };
        let notice_id = uuid_of(id)?;
        match notices.last_mut() {
            Some(last) if last.notice_id == notice_id => last.texts.push(text),
            _ => notices.push(TrustNotice {
                notice_id,
                texts: vec![text],
            }),
        }
    }
    Ok(notices)
}
