// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Opening a case, giving it back, linking it and adding to it; the links of staff; and
//! what time does to a claim and to a deadline (`RSK-090` to `RSK-097`).

use kit_contract::{Admitted, Caller, PersonalText};
use kit_db::{Cause, Context, RowId, Tx};
use kit_errors::GeneralError;
use kit_flow::{Boundary, Moment};
use kit_ids::{CaseId, Instant};

use crate::cases::{self, New, conflict, restricted, staff};
use crate::fault::Fault;
use crate::once::{Once, uuid};
use crate::queries::{
    AddCaseOpening, AddEvidenceRow, AddLink, GiveBack, OwnParties, PreviousCase, PutLink,
    RaiseOverdue, StaffLinks,
};
use crate::{
    AddEvidenceRequest, AddEvidenceResponse, CheckStaffLinkRequest, CheckStaffLinkResponse,
    LinkCasesRequest, LinkCasesResponse, ListStaffLinksRequest, ListStaffLinksResponse,
    OpenCaseRequest, OpenCaseResponse, PutStaffLinkRequest, PutStaffLinkResponse,
    ReturnCaseRequest, ReturnCaseResponse, RiskCaseKind, RiskError, RiskFilePart, RiskModule,
    RiskStaffLink, Settings, op,
};

/// Who may open which kind: `aml` and `insider` only staff with the right of its own
/// (W-0022, P1 15), the other kinds no holder of those rights alone.
fn may_open(admitted: &Admitted<op::OpenCase>, kind: RiskCaseKind) -> Result<(), Fault> {
    let principal = admitted.principal();
    let module = principal.calling_module().map(kit_contract::Module::name);
    let staff = principal.caller() == Caller::Staff;
    let right = match kind {
        RiskCaseKind::Fraud if !staff => return Ok(()),
        RiskCaseKind::CustomerReport if module == Some("trust") => return Ok(()),
        RiskCaseKind::Fraud | RiskCaseKind::CustomerReport if staff => "wallet.risk.decide",
        RiskCaseKind::Aml if staff => "wallet.risk.open_aml",
        RiskCaseKind::Insider if staff => "wallet.risk.open_insider",
        _ => return Err(Fault::invalid("kind")),
    };
    let held = admitted.holds(right);
    held.then_some(())
        .ok_or(Fault::General(GeneralError::NotAllowed))
}

/// What a member of staff opens by hand: who, about whom, and why.
struct ByHand<'a> {
    person: String,
    parties: Vec<String>,
    reason: Option<&'a str>,
}

impl RiskModule {
    /// Keeps a file of a case where it is of an allowed type and size and the store takes
    /// it (`WLT-1710` otherwise); returns its reference.
    pub(crate) async fn file_ref(&self, owner: &str, file: &RiskFilePart) -> Result<String, Fault> {
        let refused = Fault::Own(RiskError::FileNotAccepted);
        let allowed = [
            "application_pdf",
            "image_jpeg",
            "image_png",
            "pdf",
            "jpeg",
            "png",
            "application/pdf",
            "image/jpeg",
            "image/png",
        ];
        let kind = file.media_type.as_ref().map(kit_contract::Code::as_str);
        let limit = self.ports.settings().cases.file_max;
        if !kind.is_some_and(|k| allowed.contains(&k)) || file.size.is_none_or(|s| s > limit) {
            return Err(refused);
        }
        self.ports.keep_file(owner, file).await.ok_or(refused)
    }

    /// Keeps a text in the vault; returns its reference.
    pub(crate) async fn text_ref(&self, owner: &str, text: &PersonalText) -> Result<String, Fault> {
        let after = core::time::Duration::from_secs(1);
        let gone = Fault::General(GeneralError::DependencyUnavailable { after });
        self.ports.keep_text(owner, text).await.ok_or(gone)
    }

    /// `risk.OpenCase`: a fraud case, or the report of a customer for `trust`. Every other
    /// kind is opened by what it is about, or needs a right this operation cannot read.
    pub(crate) async fn open_case_now(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::OpenCase>,
        request: OpenCaseRequest,
    ) -> Result<OpenCaseResponse, Fault> {
        let once = Once::of(admitted, &request)?;
        if let Some(first) = once.first(tx).await? {
            return Ok(first);
        }
        may_open(admitted, request.kind)?;
        let principal = admitted.principal();
        let kind = request.kind.code();
        let by_hand = match principal.staff_id() {
            Some(person) => Some(self.by_hand(tx, person.to_string(), &request).await?),
            None => None,
        };
        let parties = by_hand.as_ref().map_or_else(
            || request.party_ids.iter().map(ToString::to_string).collect(),
            |b| b.parties.clone(),
        );
        let settings = self.ports.settings();
        let subject = request.subject_id.as_str();
        let seconds = self.open_seconds(&settings, &request)?;
        let id = CaseId::new(&*self.clock, &*self.random);
        let new = New {
            id: RowId::new(id.to_bytes()),
            kind,
            subject,
            party: parties.first().map(String::as_str),
            parties: &parties,
            seconds,
        };
        let case = cases::open(tx, &settings, new).await?;
        let row_id = RowId::new(case.to_bytes());
        if let Some((old,)) = tx.optional::<PreviousCase>((subject, kind)).await? {
            tx.run::<AddLink>((row_id, old, "follows")).await?;
        }
        if let Some(ByHand {
            person,
            reason: Some(reason),
            ..
        }) = &by_hand
        {
            tx.run::<AddCaseOpening>((row_id, person, reason)).await?;
        }
        let by = by_hand.map_or_else(|| case.to_string(), |b| b.person);
        self.attach(tx, case, &by, &request).await?;
        let response = OpenCaseResponse { case_id: case };
        once.keep(tx, &response).await?;
        Ok(response)
    }

    /// Refuses a member of staff for the own data, a relative and a case about them or about
    /// somebody whom they lead. A case of a restricted kind names whom it is about and why.
    async fn by_hand<'a>(
        &self,
        tx: &mut Tx<'_>,
        person: String,
        request: &'a OpenCaseRequest,
    ) -> Result<ByHand<'a>, Fault> {
        let subject = request.subject_id.as_str();
        let mut parties: Vec<String> = request.party_ids.iter().map(ToString::to_string).collect();
        let conflicting = || Fault::Own(RiskError::ConflictOfInterest);
        let mut reason = None;
        if restricted(request.kind.code()) {
            let given = request.reason_code.as_ref();
            reason = Some(given.ok_or(Fault::invalid("reason_code"))?.as_str());
            let of = if request.kind == RiskCaseKind::Insider {
                "stf_"
            } else {
                "pty_"
            };
            if !subject.starts_with(of) {
                return Err(Fault::invalid("subject_id"));
            }
        }
        if subject.starts_with("pty_") && !parties.iter().any(|p| p == subject) {
            parties.push(subject.to_owned());
        }
        if request.kind == RiskCaseKind::Insider {
            let led = self.ports.led_by(&person).await;
            let led = led.ok_or(Fault::General(GeneralError::NotAllowed))?;
            if subject == person || led.iter().any(|one| one == subject) {
                return Err(conflicting());
            }
            // Kept with the case, so that it is also hidden from the own party.
            let concerned = [subject.to_owned()];
            for (own,) in tx.all::<OwnParties>((&concerned[..],)).await? {
                parties.push(own);
            }
        }
        let found = conflict(tx, core::slice::from_ref(&person), &parties).await?;
        if found.1 {
            return Err(conflicting());
        }
        Ok(ByHand {
            person,
            parties,
            reason,
        })
    }

    /// The time until the deadline: of a report of a customer the one `trust` gives.
    fn open_seconds(&self, settings: &Settings, request: &OpenCaseRequest) -> Result<i64, Fault> {
        let now = self.clock.now().unix_millis();
        let usual = settings.cases.deadline("fraud");
        let given = request
            .due_at
            .map(|d| d.unix_millis().saturating_sub(now) / 1_000);
        match (request.kind, given) {
            (RiskCaseKind::CustomerReport, Some(s)) if s > 0 => Ok(s),
            (RiskCaseKind::CustomerReport, _) | (_, Some(..=0)) => Err(Fault::invalid("due_at")),
            (_, given) => Ok(given.map_or(usual, |s| s.min(usual))),
        }
    }

    /// The movements, the text and the file that come with a new case.
    async fn attach(
        &self,
        tx: &mut Tx<'_>,
        case: CaseId,
        by: &str,
        request: &OpenCaseRequest,
    ) -> Result<(), Fault> {
        let row = RowId::new(case.to_bytes());
        for movement in &request.movement_ids {
            let movement = movement.to_string();
            tx.run::<AddEvidenceRow>((row, "movement", &movement, by))
                .await?;
        }
        if let Some(text) = &request.text {
            let note = self.text_ref(&case.to_string(), text).await?;
            tx.run::<AddEvidenceRow>((row, "note", &note, by)).await?;
        }
        if let Some(file) = &request.file {
            let kept = self.file_ref(&case.to_string(), file).await?;
            tx.run::<AddEvidenceRow>((row, "document", &kept, by))
                .await?;
        }
        Ok(())
    }

    /// `risk.ReturnCase`, by the team leader, who sees no restricted case here.
    pub(crate) async fn return_case_now(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::ReturnCase>,
        request: ReturnCaseRequest,
    ) -> Result<ReturnCaseResponse, Fault> {
        let once = Once::of(admitted, &request)?;
        if let Some(first) = once.first(tx).await? {
            return Ok(first);
        }
        // The leader does not take back the case of a relation (`RSK-092`).
        let mut case = cases::lock(tx, &*self.ports, admitted, request.case_id, true).await?;
        if restricted(&case.kind) {
            return Err(Fault::General(GeneralError::NotFound));
        }
        if request.etag.as_str() != case.revision.to_string() || case.state != "assigned" {
            return Err(Fault::General(GeneralError::ChangedMeanwhile));
        }
        "open".clone_into(&mut case.state);
        case.assigned_to = None;
        let reason = request.reason_code.as_str();
        cases::save(tx, &mut case, None, reason, &[]).await?;
        let response = ReturnCaseResponse {
            case: cases::summary(&case)?,
        };
        once.keep(tx, &response).await?;
        Ok(response)
    }

    pub(crate) async fn link(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::LinkCases>,
        request: LinkCasesRequest,
    ) -> Result<LinkCasesResponse, Fault> {
        let once = Once::of(admitted, &request)?;
        if let Some(first) = once.first(tx).await? {
            return Ok(first);
        }
        if request.case_id == request.other_case_id {
            return Err(Fault::invalid("other_case_id"));
        }
        let mut ids = [request.case_id, request.other_case_id];
        // One order, so that two links never wait for each other.
        ids.sort_unstable_by_key(|c| c.to_bytes());
        for id in ids {
            // Linking takes the right of the kind of each case, as every other work does.
            let case = cases::lock(tx, &*self.ports, admitted, id, false).await?;
            if restricted(&case.kind) {
                return Err(Fault::General(GeneralError::NotFound));
            }
        }
        let params = (
            RowId::new(request.case_id.to_bytes()),
            RowId::new(request.other_case_id.to_bytes()),
            request.relation.code(),
        );
        tx.run::<AddLink>(params).await?;
        let response = LinkCasesResponse {};
        once.keep(tx, &response).await?;
        Ok(response)
    }

    pub(crate) async fn add_to_case(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::AddEvidence>,
        request: AddEvidenceRequest,
    ) -> Result<AddEvidenceResponse, Fault> {
        let once = Once::of(admitted, &request)?;
        if let Some(first) = once.first(tx).await? {
            return Ok(first);
        }
        let case = cases::lock(tx, &*self.ports, admitted, request.case_id, false).await?;
        if restricted(&case.kind) {
            return Err(Fault::General(GeneralError::NotFound));
        }
        if case.state == "decided" {
            return Err(Fault::General(GeneralError::ChangedMeanwhile));
        }
        let reference = match (&request.reference, &request.file) {
            (Some(reference), None) => reference.as_str().to_owned(),
            (None, Some(file)) => self.file_ref(&uuid(case.id), file).await?,
            _ => return Err(Fault::invalid("reference")),
        };
        let (person, _) = staff(admitted)?;
        let params = (case.id, request.kind.code(), &*reference, &*person);
        tx.run::<AddEvidenceRow>(params).await?;
        let response = AddEvidenceResponse {};
        once.keep(tx, &response).await?;
        Ok(response)
    }

    /// `risk.PutStaffLink`: two persons, neither of them the one it is about.
    pub(crate) async fn put_link(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::PutStaffLink>,
        request: PutStaffLinkRequest,
    ) -> Result<PutStaffLinkResponse, Fault> {
        let once = Once::of(admitted, &request)?;
        if let Some(first) = once.first(tx).await? {
            return Ok(first);
        }
        let (first, second) = staff(admitted)?;
        let about = request.link.staff_id.to_string();
        let second = second.filter(|s| *s != first && *s != about);
        let second = second.ok_or(Fault::Own(RiskError::ConflictOfInterest))?;
        if first == about {
            return Err(Fault::Own(RiskError::ConflictOfInterest));
        }
        let own = request.link.own_party_id.to_string();
        let related: Vec<String> = request
            .link
            .related_party_ids
            .iter()
            .map(ToString::to_string)
            .collect();
        tx.run::<PutLink>((&about, &own, &related, &first, &second))
            .await?;
        let response = PutStaffLinkResponse { link: request.link };
        once.keep(tx, &response).await?;
        Ok(response)
    }

    /// `risk.CheckStaffLink`: what modules ask before a person of the staff decides about a
    /// party (`STF-015`).
    pub(crate) async fn linked(
        &self,
        ctx: &mut Context,
        request: CheckStaffLinkRequest,
    ) -> Result<CheckStaffLinkResponse, Fault> {
        let (staff, party) = (
            [request.staff_id.to_string()],
            [request.party_id.to_string()],
        );
        let boundary = Boundary::new("risk.CheckStaffLink", "read", Moment::BeforeChange);
        self.boundaries.step_boundary(boundary);
        let found = ctx
            .transaction_boxed(Cause::operation("risk.CheckStaffLink"), |tx| {
                Box::pin(async { conflict(tx, &staff, &party).await })
            })
            .await?;
        Ok(CheckStaffLinkResponse {
            concerned: found.0 || found.1,
        })
    }

    pub(crate) async fn links(
        &self,
        ctx: &mut Context,
        _: &Admitted<op::ListStaffLinks>,
        request: ListStaffLinksRequest,
    ) -> Result<ListStaffLinksResponse, Fault> {
        let size = self.ports.settings().page(request.page_size);
        let one = request.staff_id.map(|s| s.to_string());
        let after = request.page_token.as_ref().map(|t| t.as_str().to_owned());
        let (one, after) = (one.as_deref(), after.as_deref());
        let rows = ctx
            .read_boxed(|rx| {
                Box::pin(async move {
                    let rows = rx.all::<StaffLinks>((one, after, size)).await;
                    rows.map_err(Fault::from)
                })
            })
            .await?;
        let full = i64::try_from(rows.len()).is_ok_and(|n| n == size);
        let next = rows.last().filter(|_| full).map(|r| r.0.clone());
        let party = |p: &str| kit_ids::PartyId::parse(p).map_err(|_| Fault::Damaged);
        let links = rows
            .into_iter()
            .map(|(staff, own, related)| {
                Ok(RiskStaffLink {
                    staff_id: kit_ids::StaffId::parse(&staff).map_err(|_| Fault::Damaged)?,
                    own_party_id: party(&own)?,
                    related_party_ids: related
                        .iter()
                        .map(|p| party(p))
                        .collect::<Result<_, _>>()?,
                })
            })
            .collect::<Result<_, Fault>>()?;
        Ok(ListStaffLinksResponse {
            links,
            next_page_token: next
                .map(|n| kit_contract::Token::parse(&n))
                .transpose()
                .map_err(|_| Fault::Damaged)?,
            as_of: Instant::from_unix_millis(self.clock.now().unix_millis())
                .map_err(|_| Fault::Damaged)?,
        })
    }

    /// Claims that nobody touched are given back; what is overdue goes to the team leader.
    pub(crate) async fn tend_cases(&self, ctx: &mut Context) -> Result<(), Fault> {
        let timeout = i32::try_from(self.ports.settings().cases.claim_timeout).unwrap_or(i32::MAX);
        self.boundaries.step_boundary(Boundary::new(
            "risk.case_work",
            "tend_cases 1",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation("risk.TendCases"), |tx| {
            Box::pin(async move {
                tx.run::<GiveBack>((timeout,)).await?;
                tx.run::<RaiseOverdue>(()).await?;
                Ok::<_, Fault>(())
            })
        })
        .await
    }
}
