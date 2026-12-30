// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The sign-in to the business portal (identity.md §4.8, `IDN-090` to `IDN-094`): a browser
//! begins with a key of its own and finishes with a passkey, or with the yes of the app that
//! scanned its code and chose the number on its page.

use crate::approval::Shown;
use crate::approval::answer_need;
use crate::approval::waiting;
use crate::confirm::{Sent, enrolled};
use crate::module::{Fault, Outside, SignIn, row};
use crate::op;
use crate::queries::{
    AddApproval, AddQuestion, AddState, AddWeb, AddWebSession, AllowWeb, ApprovalById, CloseAccess,
    CountAttempt, EndSessions, LockAccess, LockAccessAlone, LockSession, ScanWeb, UsableKeys,
    WebByApproval, WebByCode, WebBySession,
};
use crate::secrets::{base64, hex, to_base64, url64};
use crate::session::{Asking, Need};
use crate::tell::tell;
use crate::verify::sha256;
use crate::web_session::may_enter;
use crate::{
    AddProofResponse, AnswerApprovalRequest, AnswerApprovalResponse, IdentityAnswer,
    IdentityApprovalState, IdentityError, IdentityProgress, ScanWebCodeRequest,
    ScanWebCodeResponse, StartSignInResponse,
};
use kit_contract::{Admitted, Halt, Token};
use kit_db::{At, Cause, Context, RowId, Tx};
use kit_errors::GeneralError;
use kit_flow::{Boundary, Moment};
use kit_ids::{ApprovalId, Instant, PartyId, SessionId};
use proofs::{Binding, Channel, Content, Entry, PersonKey, Reference, Word};

const FAILED: Fault = Fault::Refused(IdentityError::WebSignInFailed);
const UNAPPROVED: Fault = Fault::General(GeneralError::ApprovalRequired);

/// The browser behind a question: its sign-in, who scanned with which phone, and the number.
pub(crate) type BrowserQuestion = (RowId, RowId, RowId, i16);

/// Three different numbers of two digits and the place of the right one.
fn numbers(bytes: &[u8]) -> ([i16; 3], i16) {
    let mut numbers = [0_i16; 3];
    let mut taken = 0_usize;
    for chunk in bytes.as_chunks::<2>().0 {
        let value = u16::from_be_bytes(*chunk);
        let number = i16::try_from(value % 90).unwrap_or(0).saturating_add(10);
        let fresh = !numbers.contains(&number);
        if let Some(free) = numbers.get_mut(taken).filter(|_| fresh) {
            *free = number;
            taken = taken.saturating_add(1);
        }
    }
    // Too few different ones practically never happens; the rest is filled in order.
    for number in 10..=99 {
        let fresh = !numbers.contains(&number);
        if let Some(free) = numbers.get_mut(taken).filter(|_| fresh) {
            *free = number;
            taken = taken.saturating_add(1);
        }
    }
    let place = usize::from(bytes.last().copied().unwrap_or(0) % 3);
    let right = numbers.get(place).copied().unwrap_or(10);
    (numbers, right)
}

impl<P: Send + Sync, O: Outside> SignIn<P, O> {
    /// Begins the sign-in of a browser with its public key and a code for the app.
    pub(crate) async fn open_web(
        &self,
        tx: &mut Tx<'_>,
        session: SessionId,
        public_key: &str,
        network: Option<&kit_contract::Hash>,
    ) -> Result<StartSignInResponse, Fault> {
        if self.trust.web.is_none() {
            return Err(FAILED);
        }
        let public = base64(public_key).ok_or(Fault::invalid("public_key"))?;
        let key = PersonKey::new(&public).map_err(|_| Fault::invalid("public_key"))?;
        let thumbprint = Word::write(&key.thumbprint());
        let pace = self.secrets.hash("browser", &[thumbprint.as_bytes()]);
        let counted = tx.optional::<CountAttempt>(("address", &pace[..])).await?;
        let counted = counted.map_or(i32::MAX, |(count,)| count);
        crate::codes::within(counted, self.settings.phone_attempts)?;
        self.address_attempt(tx, network).await?;
        let mut bytes = [0_u8; 16];
        self.random.fill(&mut bytes);
        let code = url64(&bytes).ok_or_else(Fault::damaged)?;
        let hash = self.secrets.hash("web-code", &[code.as_bytes()]);
        let id = row(session.to_bytes());
        let seconds = i32::try_from(self.settings.sign_in_seconds).unwrap_or(0);
        let added = tx.optional::<AddWebSession>((id, seconds)).await?;
        let (At(expires_at),) = added.ok_or_else(Fault::damaged)?;
        let seconds = i32::try_from(self.settings.web_sign_in_seconds).unwrap_or(0);
        let values = (
            id,
            public.as_slice(),
            thumbprint.as_str(),
            &hash[..],
            seconds,
        );
        let added = tx.optional::<AddWeb>(values).await?;
        let (At(code_ends),) = added.ok_or_else(Fault::damaged)?;
        Ok(StartSignInResponse {
            session_id: session,
            expires_at,
            web_code: Some(Token::parse(&code).map_err(|_| Fault::damaged())?),
            web_code_expires_at: Some(code_ends),
            external_address: None,
        })
    }

    /// What the page of a browser waits for: its number, once its code is scanned.
    pub(crate) async fn web_progress(
        &self,
        ctx: &mut Context,
        session: SessionId,
    ) -> Result<AddProofResponse, Fault> {
        let found = self.find(ctx, session).await.map_err(|_| FAILED)?;
        let id = row(session.to_bytes());
        let web = ctx
            .read_boxed(|rx| {
                Box::pin(async move {
                    rx.optional::<WebBySession>((id,))
                        .await
                        .map_err(Fault::from)
                })
            })
            .await?;
        let (_, _, _, number, _) = web.ok_or(FAILED)?;
        let number = number
            .map(|number| Token::parse(&number.to_string()).map_err(|_| Fault::damaged()))
            .transpose()?;
        Ok(AddProofResponse {
            progress: IdentityProgress {
                session_id: session,
                proofs: Vec::new(),
                sets: Vec::new(),
                person_code: None,
                web_number: number,
                expires_at: found.expires_at,
            },
        })
    }

    /// `identity.ScanWebCode`: connects the app with the browser that shows the code, once.
    ///
    /// # Errors
    /// `WLT-1410` for a code that is unknown, old or scanned, and while the browser cannot be
    /// named; `WLT-1430`, a child's refusal and those of the own session.
    pub async fn scan_web_code(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::ScanWebCode>,
        request: ScanWebCodeRequest,
    ) -> Result<ScanWebCodeResponse, Halt<IdentityError>> {
        let asking = Asking::of(admitted.principal()).map_err(|f| Halt::from(f.refusal()))?;
        let done = self.scan(ctx, &asking, request.code.as_str()).await;
        done.map_err(|fault| fault.halt(asking.session))
    }

    async fn scan(
        &self,
        ctx: &mut Context,
        asking: &Asking,
        code: &str,
    ) -> Result<ScanWebCodeResponse, Fault> {
        let operation = "identity.ScanWebCode";
        let held = self.standing(ctx, asking, (Need::Use, operation)).await?;
        let hash = self.secrets.hash("web-code", &[code.as_bytes()]);
        let found = ctx
            .read_boxed(|rx| {
                Box::pin(async move {
                    let found = rx.optional::<WebByCode>((&hash[..],)).await;
                    found.map_err(Fault::from)
                })
            })
            .await?;
        let (web, At(sign_in_ends)) = found.ok_or(FAILED)?;
        let session = SessionId::from_bytes(*web.as_bytes()).map_err(|_| Fault::damaged())?;
        // A person is never asked about a browser that cannot be named.
        let browser = self.outside.browser_of(session).await.ok_or(FAILED)?;
        let now = self.clock.now();
        let lifetime = i64::from(self.settings.approval_seconds).saturating_mul(1000);
        let millis = now.unix_millis().saturating_add(lifetime);
        let millis = millis.min(sign_in_ends.unix_millis());
        let until = Instant::from_unix_millis(millis).map_err(|_| Fault::damaged())?;
        let content = sign_in_content(session, millis)?;
        let text = content.write().map_err(|_| Fault::damaged())?;
        let approval = ApprovalId::new(&*self.clock, &*self.random);
        let mut bytes = [0_u8; 32];
        self.random.fill(&mut bytes);
        let (choice, right) = numbers(&bytes);
        let (person, phone) = (row(asking.party.to_bytes()), held.device);
        let lifetime = i32::try_from(self.settings.approval_seconds).unwrap_or(0);
        let hash = sha256(text.as_bytes());
        let id = row(approval.to_bytes());
        self.boundaries.step_boundary(Boundary::new(
            "identity.web",
            "scan 1",
            Moment::BeforeChange,
        ));
        let named = (&browser.name, &browser.place);
        ctx.transaction_boxed(Cause::operation(operation), |tx| {
            let (text, name, hash) = (text.as_str(), approval.to_string(), &hash);
            Box::pin(async move {
                tx.lock::<LockAccess>(&[person]).await?;
                may_enter(tx, person).await?;
                let values = (
                    id,
                    name.as_str(),
                    "request",
                    "web_sign_in",
                    person,
                    "approve",
                    Some(text),
                    hash.as_slice(),
                    Some(web),
                    At(until),
                    lifetime,
                );
                let added = tx.optional::<AddApproval>(values).await?;
                added.ok_or_else(Fault::damaged)?;
                tx.run::<AddState>((id, "open")).await?;
                let shown = (
                    Some(named.0.reveal_for(&Shown).as_str()),
                    Some(named.1.reveal_for(&Shown).as_str()),
                );
                let values = (id, Some(phone), "browser", shown.0, shown.1);
                tx.run::<AddQuestion>(values).await?;
                let taken = tx
                    .optional::<ScanWeb>((web, person, phone, id, right))
                    .await?;
                taken.ok_or(FAILED)?;
                Ok::<_, Fault>(())
            })
        })
        .await?;
        let numbers = choice
            .iter()
            .map(|number| Token::parse(&number.to_string()).map_err(|_| Fault::damaged()))
            .collect::<Result<_, _>>()?;
        Ok(ScanWebCodeResponse {
            approval_id: approval,
            content: to_base64(text.as_bytes()).ok_or_else(Fault::damaged)?,
            browser: browser.name,
            place: Some(browser.place),
            asked_at: now,
            numbers,
            expires_at: until,
        })
    }

    /// The browser that asked with this approval, if it is one of a browser sign-in.
    pub(crate) async fn browser_question(
        &self,
        ctx: &mut Context,
        approval: ApprovalId,
    ) -> Result<Option<BrowserQuestion>, Fault> {
        let id = row(approval.to_bytes());
        ctx.read_boxed(|rx| {
            Box::pin(async move {
                rx.optional::<WebByApproval>((id,))
                    .await
                    .map_err(Fault::from)
            })
        })
        .await
    }

    /// The answer of the phone to a browser. An allow needs the right number and the signature
    /// of this phone; a wrong number ends the sign-in (`IDN-091`).
    pub(crate) async fn answer_browser(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::AnswerApproval>,
        request: &AnswerApprovalRequest,
        (web, scanner, phone, right): BrowserQuestion,
    ) -> Result<AnswerApprovalResponse, Fault> {
        let operation = "identity.AnswerApproval";
        let need = answer_need(request.answer);
        let principal = admitted.principal();
        let holder = self.holder(ctx, principal, (need, operation)).await?;
        if holder.person != scanner {
            return Err(Fault::General(GeneralError::NotFound));
        }
        if holder.phone != phone {
            return Err(UNAPPROVED);
        }
        let (answer, id) = (request.answer, row(request.approval_id.to_bytes()));
        let chosen = request.web_number.as_ref().map(Token::as_str);
        let matches = chosen == Some(right.to_string().as_str());
        let evidence = if answer == IdentityAnswer::Allow && matches {
            Some(
                self.yes(ctx, admitted, request.approval_id, (scanner, phone))
                    .await?,
            )
        } else {
            None
        };
        self.boundaries.step_boundary(Boundary::new(
            "identity.web",
            "answer_browser 1",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation(operation), |tx| {
            let evidence = evidence.as_deref();
            Box::pin(async move {
                if answer == IdentityAnswer::NotMe {
                    tx.lock::<LockAccessAlone>(&[scanner]).await?;
                } else {
                    tx.lock::<LockAccess>(&[scanner]).await?;
                }
                waiting(tx, id, scanner).await?;
                if let Some(evidence) = evidence {
                    tx.run::<AddState>((id, "granted")).await?;
                    tx.run::<AllowWeb>((web, evidence)).await?;
                } else {
                    tx.lock::<LockSession>(&[web]).await?;
                    tx.run::<AddState>((id, "refused")).await?;
                    tx.run::<EndSessions>((&[web], "failed")).await?;
                    if answer == IdentityAnswer::NotMe {
                        tx.run::<CloseAccess>((scanner, "customer", "not_me"))
                            .await?;
                    }
                    tell(tx).await?;
                }
                Ok::<_, Fault>(())
            })
        })
        .await?;
        let state = match (answer, evidence.is_some()) {
            (_, true) => IdentityApprovalState::Granted,
            (IdentityAnswer::Allow, false) => return Err(FAILED),
            _ => IdentityApprovalState::Refused,
        };
        Ok(AnswerApprovalResponse { state })
    }

    /// The signature of this phone over the content of this question.
    async fn yes(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::AnswerApproval>,
        approval: ApprovalId,
        (person, device): (RowId, RowId),
    ) -> Result<Vec<u8>, Fault> {
        let approved = admitted.evidence().approval().ok_or(UNAPPROVED)?;
        let id = row(approval.to_bytes());
        let party = PartyId::from_bytes(*person.as_bytes()).map_err(|_| Fault::damaged())?;
        let found = ctx
            .read_boxed(|rx| {
                Box::pin(async move {
                    let asked = rx.optional::<ApprovalById>((id,)).await?;
                    Ok::<_, Fault>((asked, rx.all::<UsableKeys>((device,)).await?))
                })
            })
            .await?;
        let (Some(asked), keys) = found else {
            return Err(UNAPPROVED);
        };
        if approved.id() != approval
            || approved.act().as_str() != "sign_in"
            || approved.content().as_str() != hex(&asked.6)
        {
            return Err(UNAPPROVED);
        }
        let proof = || Fault::Refused(IdentityError::ProofInvalid);
        let bytes = self.outside.approval_evidence(approval).await;
        let sent = Sent::read(&bytes.ok_or_else(proof)?)?;
        let text = asked.5.ok_or_else(Fault::damaged)?;
        let phone = kit_ids::DeviceId::from_bytes(*device.as_bytes());
        let phone = phone.map_err(|_| Fault::damaged())?.to_string();
        if sent.content != text || sent.device.as_str() != phone {
            return Err(proof());
        }
        let content = Content::read(text.as_bytes()).map_err(|_| Fault::damaged())?;
        let person = enrolled(&party.to_string(), &keys)?;
        let now = self.proof_now()?;
        sent.check(
            Entry::SignIn,
            content.binding(),
            (&person, &self.trust, now),
        )?;
        sent.write().ok_or_else(Fault::damaged)
    }

    fn proof_now(&self) -> Result<proofs::Instant, Fault> {
        u64::try_from(self.clock.now().unix_millis())
            .ok()
            .and_then(|millis| proofs::Instant::from_millis(millis).ok())
            .ok_or_else(Fault::damaged)
    }
}

/// The content that the app signs for a browser: the sign-in of that session.
fn sign_in_content(session: SessionId, until: i64) -> Result<Content, Fault> {
    let binding = Binding {
        reference: Reference::read(&session.to_string()).map_err(|_| Fault::damaged())?,
        until: u64::try_from(until)
            .ok()
            .and_then(|millis| proofs::Instant::from_millis(millis).ok())
            .ok_or_else(Fault::damaged)?,
    };
    proofs::content(&Entry::SignIn, &binding, Channel::App).map_err(|_| Fault::damaged())
}
