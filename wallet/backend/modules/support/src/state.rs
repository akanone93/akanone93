// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The service state page (SUP-080, SUP-082), the quality mark of a lead (SUP-083) and the
//! measures of conversations (SUP-088).

use kit_contract::{Admitted, Code, Language, Wire};
use kit_db::{At, Cause, Context, RowId, Rx, Tx};
use kit_errors::GeneralError;
use kit_flow::{Boundary, Moment};
use kit_ids::{PartyId, ServiceNoticeId};
use kit_money::Ppm;

use crate::convo::{note, row_of};
use crate::fault::Fault;
use crate::once::Once;
use crate::queries::{
    ChangeNotice, CloseNotice, InsertNotice, Mark, Measures, NoticesAlerted, OpenNotices,
    OverdueNotices, OwnWork, PutNoticeText, UntoldWatchers, Watch, WatcherTold, Watching,
};
use crate::seal::note_text;
use crate::secrets::refused;
use crate::view::view;
use crate::{
    Alert, EndNoticeRequest, EndNoticeResponse, GetMeasuresRequest, GetMeasuresResponse,
    GetServiceStateRequest, GetServiceStateResponse, MarkQualityRequest, MarkQualityResponse,
    Ports, PublishNoticeRequest, PublishNoticeResponse, SupportError, SupportEvent, SupportModule,
    SupportNotice, SupportNoticeOver, SupportNoticePublished, SupportNoticeState,
    WatchNoticeRequest, WatchNoticeResponse, op,
};

type NoticeRow = (RowId, String, String, String, At, At);

fn cause() -> Cause {
    Cause::operation("support.Notices")
}

fn codes(list: &str) -> Result<Vec<Code>, Fault> {
    let parse = |c| Code::parse(c).map_err(|_| Fault::Damaged("code"));
    list.split_whitespace().map(parse).collect()
}

fn joined(codes: &[Code]) -> String {
    let words: Vec<&str> = codes.iter().map(Code::as_str).collect();
    words.join(" ")
}

fn notice_id(row: RowId) -> Result<ServiceNoticeId, Fault> {
    ServiceNoticeId::from_bytes(*row.as_bytes()).map_err(|_| Fault::Damaged("notice"))
}

fn shown(row: NoticeRow) -> Result<SupportNotice, Fault> {
    let (id, services, channels, body, from, until) = row;
    Ok(SupportNotice {
        notice_id: notice_id(id)?,
        services: codes(&services)?,
        channels: codes(&channels)?,
        text: note(&body)?,
        from: from.0,
        expected_until: until.0,
        state: SupportNoticeState::Published,
    })
}

fn duration(seconds: i64) -> Result<kit_contract::Duration, Fault> {
    kit_contract::Duration::parse(&format!("{seconds} s")).map_err(|_| Fault::Damaged("time"))
}

impl<P: Ports> SupportModule<P> {
    /// The open faults and, where `configuration` answers, the planned work: shown before
    /// what a person asked for.
    pub(crate) async fn notices_in(
        &self,
        tx: &mut Tx<'_>,
        language: &Language,
    ) -> Result<Vec<SupportNotice>, Fault> {
        let rows = tx.all::<OpenNotices>((language.as_str(),)).await?;
        self.with_planned(rows, language).await
    }

    pub(crate) async fn notices_read(
        &self,
        rx: &mut Rx<'_>,
        language: &Language,
    ) -> Result<Vec<SupportNotice>, Fault> {
        let rows = rx.all::<OpenNotices>((language.as_str(),)).await?;
        self.with_planned(rows, language).await
    }

    async fn with_planned(
        &self,
        rows: Vec<NoticeRow>,
        language: &Language,
    ) -> Result<Vec<SupportNotice>, Fault> {
        let mut all: Vec<SupportNotice> = rows.into_iter().map(shown).collect::<Result<_, _>>()?;
        all.extend(
            self.ports
                .planned_work(language)
                .await
                .into_iter()
                .flatten(),
        );
        Ok(all)
    }

    /// The state page. Without an answer of `configuration` there is no page: a list without
    /// its planned work would read as "all is well".
    pub(crate) async fn get_service_state_now(
        &self,
        ctx: &mut Context,
        _: &Admitted<op::GetServiceState>,
        request: GetServiceStateRequest,
    ) -> Result<GetServiceStateResponse, Fault> {
        let planned = self.ports.planned_work(&request.language).await;
        let planned = planned.ok_or_else(Fault::unanswered)?;
        let language = request.language.as_str().to_owned();
        let rows = ctx
            .read_boxed(|rx| {
                let language = language.clone();
                Box::pin(async move { Ok::<_, Fault>(rx.all::<OpenNotices>((&language,)).await?) })
            })
            .await?;
        let mut notices: Vec<SupportNotice> =
            rows.into_iter().map(shown).collect::<Result<_, _>>()?;
        notices.extend(planned);
        Ok(GetServiceStateResponse { notices })
    }

    pub(crate) async fn watch_notice_now(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::WatchNotice>,
        request: WatchNoticeRequest,
    ) -> Result<WatchNoticeResponse, Fault> {
        let once = Once::of(&self.keys, admitted, &request, 0)?;
        if let Some(first) = once.first(&self.keys, tx).await? {
            return Ok(first);
        }
        let party = admitted.principal().party().ok_or_else(Fault::not_found)?;
        let party = RowId::new(party.to_bytes());
        let notice = RowId::new(request.notice_id.to_bytes());
        tx.run::<Watch>((notice, party)).await?;
        let watching = tx.optional::<Watching>((notice, party)).await?;
        watching.ok_or_else(Fault::not_found)?;
        let answer = WatchNoticeResponse {};
        once.keep(&self.keys, tx, &answer).await?;
        Ok(answer)
    }

    /// A text for every language of the institution, and none that asks for a secret.
    async fn checked_texts(&self, request: &PublishNoticeRequest) -> Result<(), Fault> {
        let languages = self.ports.languages().await;
        let languages = languages.filter(|l| !l.is_empty());
        let languages = languages.ok_or_else(Fault::unanswered)?;
        let has = |wanted: &Language| {
            let text = request.texts.iter().filter(|t| &t.language == wanted);
            text.filter(|t| !note_text(&t.text).trim().is_empty())
                .count()
                == 1
        };
        let known = request.texts.len() == languages.len();
        if !languages.iter().all(has) || !known {
            return Err(SupportError::NoticeTextMissing.into());
        }
        for text in &request.texts {
            let words = self.words(text.language.as_str()).await?;
            if refused(note_text(&text.text), words.as_ref()) {
                return Err(SupportError::SecretInText.into());
            }
        }
        Ok(())
    }

    pub(crate) async fn publish_notice_now(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::PublishNotice>,
        request: PublishNoticeRequest,
    ) -> Result<PublishNoticeResponse, Fault> {
        let once = Once::of(&self.keys, admitted, &request, 0)?;
        if let Some(first) = once.first(&self.keys, tx).await? {
            return Ok(first);
        }
        self.checked_texts(&request).await?;
        if request.services.is_empty() {
            return Err(Fault::invalid("services"));
        }
        if request.expected_until <= request.from {
            return Err(Fault::invalid("expected_until"));
        }
        let id = match request.notice_id {
            Some(id) => id,
            None => ServiceNoticeId::new(&*self.clock, &*self.random),
        };
        let row = RowId::new(id.to_bytes());
        let (services, channels) = (joined(&request.services), joined(&request.channels));
        let times = (At(request.from), At(request.expected_until));
        let params = (row, &*services, &*channels, times.0, times.1);
        if request.notice_id.is_none() {
            tx.run::<InsertNotice>(params).await?;
        } else if tx.run::<ChangeNotice>(params).await? == 0 {
            return Err(Fault::invalid("notice_id"));
        }
        for text in &request.texts {
            let params = (row, text.language.as_str(), note_text(&text.text));
            tx.run::<PutNoticeText>(params).await?;
        }
        let event = SupportEvent::NoticePublished(SupportNoticePublished {
            notice_id: id,
            services: request.services.clone(),
        });
        kit_events::write(tx, id, &event).await?;
        let answer = PublishNoticeResponse { notice_id: id };
        once.keep(&self.keys, tx, &answer).await?;
        Ok(answer)
    }

    pub(crate) async fn end_notice_now(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::EndNotice>,
        request: EndNoticeRequest,
    ) -> Result<EndNoticeResponse, Fault> {
        let once = Once::of(&self.keys, admitted, &request, 0)?;
        if let Some(first) = once.first(&self.keys, tx).await? {
            return Ok(first);
        }
        let id = request.notice_id;
        let ended = tx
            .optional::<CloseNotice>((RowId::new(id.to_bytes()),))
            .await?;
        let (services,) = ended.ok_or_else(|| Fault::invalid("notice_id"))?;
        let event = SupportEvent::NoticeOver(SupportNoticeOver {
            notice_id: id,
            services: codes(&services)?,
        });
        kit_events::write(tx, id, &event).await?;
        let answer = EndNoticeResponse {
            state: SupportNoticeState::Over,
        };
        once.keep(&self.keys, tx, &answer).await?;
        Ok(answer)
    }

    /// Tells those who asked that a fault is over, and staff of notices past their end.
    pub(crate) async fn sweep_notices(&self, ctx: &mut Context) -> Result<(), Fault> {
        let (watchers, overdue) = ctx
            .read_boxed(|rx| {
                Box::pin(async move {
                    let watchers = rx.all::<UntoldWatchers>(()).await?;
                    let overdue = rx.all::<OverdueNotices>(()).await?;
                    Ok::<_, Fault>((watchers, overdue))
                })
            })
            .await?;
        for (notice, party, services) in watchers {
            let person = PartyId::from_bytes(*party.as_bytes());
            let person = person.map_err(|_| Fault::Damaged("party"))?;
            self.boundaries.step_boundary(Boundary::new(
                "support.state",
                "sweep_notices 1",
                Moment::BeforeSending,
            ));
            let services = codes(&services)?;
            let told = self
                .ports
                .notice_over(person, notice_id(notice)?, &services);
            let told = told.await;
            if told.is_some() {
                self.boundaries.step_boundary(Boundary::new(
                    "support.state",
                    "sweep_notices 2",
                    Moment::BeforeStoring,
                ));
                ctx.transaction_boxed(cause(), |tx| {
                    Box::pin(async move {
                        tx.run::<WatcherTold>((notice, party)).await?;
                        Ok::<_, Fault>(())
                    })
                })
                .await?;
            }
        }
        let overdue: Vec<RowId> = overdue.into_iter().map(|r| r.0).collect();
        let alert = Alert::NoticesOverdue(overdue.len());
        self.boundaries.step_boundary(Boundary::new(
            "support.state",
            "sweep_notices 3",
            Moment::BeforeSending,
        ));
        if !overdue.is_empty() && self.ports.alert(alert).await.is_some() {
            self.boundaries.step_boundary(Boundary::new(
                "support.state",
                "sweep_notices 4",
                Moment::BeforeStoring,
            ));
            ctx.transaction_boxed(cause(), |tx| {
                let overdue = overdue.clone();
                Box::pin(async move {
                    tx.run::<NoticesAlerted>((&overdue,)).await?;
                    Ok::<_, Fault>(())
                })
            })
            .await?;
        }
        Ok(())
    }

    /// A lead of the team marks a solved conversation that somebody else worked. The mark
    /// changes nothing of the conversation.
    pub(crate) async fn mark_quality_now(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::MarkQuality>,
        request: MarkQualityRequest,
    ) -> Result<MarkQualityResponse, Fault> {
        let once = Once::of(&self.keys, admitted, &request, 0)?;
        if let Some(first) = once.first(&self.keys, tx).await? {
            return Ok(first);
        }
        let settings = self.settings().await?;
        let staff = admitted.principal().staff_id();
        let staff = staff.ok_or_else(Fault::not_found)?;
        let id = request.conversation_id;
        let row = self.locked(tx, id, None, &settings).await?;
        self.may_work(staff, &row).await?;
        if !matches!(row.3.as_str(), "solved" | "closed") {
            return Err(Fault::invalid("conversation_id"));
        }
        let mark = i32::try_from(request.quality).ok();
        let mark = mark.filter(|m| (1..=5).contains(m));
        let mark = mark.ok_or_else(|| Fault::invalid("quality"))?;
        let by = staff.to_string();
        if tx.optional::<OwnWork>((row_of(id), &*by)).await?.is_some() {
            return Err(Fault::General(GeneralError::NotAllowed));
        }
        let reason = request.reason_code.as_str();
        tx.run::<Mark>((row_of(id), mark, reason, &*by)).await?;
        let answer = MarkQualityResponse {
            conversation: view(&row, true)?,
        };
        once.keep_about(&self.keys, tx, row_of(id), &answer).await?;
        Ok(answer)
    }

    /// Of the conversations that began in these days. No complaint or dispute exists yet, so
    /// no volume is given.
    pub(crate) async fn get_measures_now(
        &self,
        ctx: &mut Context,
        _: &Admitted<op::GetMeasures>,
        request: GetMeasuresRequest,
    ) -> Result<GetMeasuresResponse, Fault> {
        let day = |date: &kit_ids::CalendarDate| {
            let written = date.write();
            written.as_str().map(str::to_owned)
        };
        let (from, to) = (day(&request.from), day(&request.to));
        let (from, to) = from.zip(to).ok_or_else(|| Fault::invalid("from"))?;
        if request.to < request.from {
            return Err(Fault::invalid("to"));
        }
        let (first, solve, reopened) = ctx
            .read_boxed(|rx| {
                let (from, to) = (from.clone(), to.clone());
                Box::pin(async move {
                    let found = rx.optional::<Measures>((&from, &to)).await?;
                    found.ok_or(Fault::Damaged("answer"))
                })
            })
            .await?;
        let reopened = i32::try_from(reopened).ok();
        let reopened = reopened.and_then(|r| Ppm::new(r).ok());
        Ok(GetMeasuresResponse {
            first_answer: duration(first)?,
            solve: duration(solve)?,
            reopened: reopened.ok_or(Fault::Damaged("share"))?,
            volumes: Vec::new(),
        })
    }
}
