// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The questions to `risk` at the moments of identity.md §4.9 (`IDN-122`). Silence, a late
//! answer and an unknown word take `risk.missingAnswer`, which has no way to say `allow`.

use core::time::Duration;
use kit_flow::{Boundary, Moment};

use kit_db::{At, Cause, Context};
use kit_ids::{DeviceId, Instant, PartyId, SessionId};

use crate::module::{Fault, Outside, SignIn, row};
use crate::queries::{AddRiskChallenge, AddSignal, DropPending, EndSessions};
use crate::queries::{FindRiskChallenge, LockAccess, LockSession, RiskFacts};
use crate::tell::tell;
use crate::{IdentityChannel, IdentityError, IdentityWay};

/// When `risk` is asked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RiskMoment {
    /// After the credentials of a sign-in were checked.
    SignIn,
    /// Before a phone is tied to a person.
    NewDevice,
    /// At the start and before the end of a recovery.
    Recovery,
    /// When the approval of a new payee is prepared.
    NewPayee,
    /// When the approval of an online card payment is prepared.
    CardOnline,
    /// When the approval of a change of the phone number is prepared.
    PhoneChange,
    /// When the approval of a step to less protection is prepared.
    LimitChange,
}

impl RiskMoment {
    /// The word under which `risk` knows the kind of decision.
    #[must_use]
    pub const fn code(self) -> &'static str {
        match self {
            Self::SignIn => "sign_in",
            Self::NewDevice => "new_device",
            Self::Recovery => "recovery",
            Self::NewPayee => "new_payee",
            Self::CardOnline => "card_online",
            Self::PhoneChange => "phone_change",
            Self::LimitChange => "limit_change",
        }
    }

    const fn offers_hold(self) -> bool {
        !matches!(self, Self::SignIn | Self::NewPayee | Self::CardOnline)
    }
}

/// What holds when no answer comes (`risk.missingAnswer`). There is no `allow`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RiskFallback {
    /// One more proof, or `approve+`.
    Challenge,
    /// Staff look at it.
    Hold,
    /// Not done.
    Refuse,
}

/// `risk.missingAnswer` for each moment, at the defaults of risk.md §4.1.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RiskFallbacks {
    /// For a sign-in.
    pub sign_in: RiskFallback,
    /// For a new phone.
    pub new_device: RiskFallback,
    /// For a recovery.
    pub recovery: RiskFallback,
    /// For a new payee.
    pub new_payee: RiskFallback,
    /// For an online card payment.
    pub card_online: RiskFallback,
    /// For a change of the phone number.
    pub phone_change: RiskFallback,
    /// For a step to less protection.
    pub limit_change: RiskFallback,
}

impl Default for RiskFallbacks {
    fn default() -> Self {
        use RiskFallback::{Challenge, Hold};
        Self {
            sign_in: Challenge,
            new_device: Challenge,
            recovery: Hold,
            new_payee: Challenge,
            card_online: Challenge,
            phone_change: Hold,
            limit_change: Hold,
        }
    }
}

impl RiskFallbacks {
    const fn of(self, moment: RiskMoment) -> RiskFallback {
        match moment {
            RiskMoment::SignIn => self.sign_in,
            RiskMoment::NewDevice => self.new_device,
            RiskMoment::Recovery => self.recovery,
            RiskMoment::NewPayee => self.new_payee,
            RiskMoment::CardOnline => self.card_online,
            RiskMoment::PhoneChange => self.phone_change,
            RiskMoment::LimitChange => self.limit_change,
        }
    }
}

/// The question to `risk.Decide`. It holds IDs and codes only.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RiskQuestion {
    /// The kind of decision.
    pub moment: RiskMoment,
    /// The person.
    pub party: PartyId,
    /// The session, recovery or approval that is decided.
    pub subject: String,
    /// The phone.
    pub device: Option<DeviceId>,
    /// Where the act happens.
    pub channel: IdentityChannel,
    /// The proofs that were shown.
    pub methods: Vec<&'static str>,
    /// Level of the phone.
    pub assurance: Option<i16>,
    /// Since when the phone is trusted.
    pub phone_since: Option<Instant>,
    /// The latest security event of the person.
    pub last_event: Option<String>,
}

/// What the question is about.
pub(crate) struct About {
    pub(crate) subject: String,
    pub(crate) device: Option<DeviceId>,
    pub(crate) channel: IdentityChannel,
    pub(crate) methods: Vec<&'static str>,
}

/// The answer as it counts at this moment.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Verdict {
    Allow,
    Challenge,
    Hold,
    Refuse,
}

#[derive(Clone, Copy)]
pub(crate) struct Judged {
    pub(crate) verdict: Verdict,
    /// Whether `risk` itself has said it.
    pub(crate) answered: bool,
}

/// Only these four words are answers.
fn read(word: &str) -> Option<Verdict> {
    match word {
        "allow" => Some(Verdict::Allow),
        "challenge" => Some(Verdict::Challenge),
        "hold" => Some(Verdict::Hold),
        "refuse" => Some(Verdict::Refuse),
        _ => None,
    }
}

/// A sign-in of which the credentials were just checked.
#[derive(Clone, Copy)]
pub(crate) struct SigningIn {
    pub(crate) session: SessionId,
    pub(crate) party: PartyId,
    pub(crate) device: Option<DeviceId>,
    pub(crate) channel: IdentityChannel,
    pub(crate) way: IdentityWay,
}

impl<P: Send + Sync, O: Outside> SignIn<P, O> {
    /// Asks and waits at most `risk.decisionDeadline`. An outcome that the moment does not
    /// offer is replaced by the next stricter one (risk.md §4.1).
    pub(crate) async fn ask_risk(
        &self,
        ctx: &mut Context,
        moment: RiskMoment,
        party: PartyId,
        about: About,
    ) -> Result<Judged, Fault> {
        let person = row(party.to_bytes());
        let phone = about.device.map(|device| row(device.to_bytes()));
        let facts = ctx
            .read_boxed(|rx| {
                Box::pin(async move {
                    let found = rx.optional::<RiskFacts>((person, phone)).await;
                    found.map_err(Fault::from)
                })
            })
            .await?;
        let (assurance, since, last_event) = facts.ok_or_else(Fault::damaged)?;
        let question = RiskQuestion {
            moment,
            party,
            subject: about.subject,
            device: about.device,
            channel: about.channel,
            methods: about.methods,
            assurance,
            phone_since: since.map(|At(at)| at),
            last_event,
        };
        let wait: Duration = self.settings.risk_deadline;
        let said = tokio::time::timeout(wait, self.outside.decide(&question)).await;
        let said = said.ok().flatten().and_then(|word| read(&word));
        let verdict = said.unwrap_or(match self.settings.missing_answer.of(moment) {
            RiskFallback::Challenge => Verdict::Challenge,
            RiskFallback::Hold => Verdict::Hold,
            RiskFallback::Refuse => Verdict::Refuse,
        });
        let verdict = match verdict {
            Verdict::Hold if !moment.offers_hold() => Verdict::Refuse,
            other => other,
        };
        Ok(Judged {
            verdict,
            answered: said.is_some(),
        })
    }
}

impl<P: Send + Sync, O: Outside> SignIn<P, O> {
    /// The effect of `sign_in` (§4.9). A challenge asks for one more proof that this sign-in
    /// has not used; a second challenge counts as `allow`. Where no further proof can be
    /// given, on USSD and in a browser, a challenge is not met and nothing opens.
    pub(crate) async fn sign_in_allowed(
        &self,
        ctx: &mut Context,
        of: SigningIn,
    ) -> Result<(), Fault> {
        let about = About {
            subject: of.session.to_string(),
            device: of.device,
            channel: of.channel,
            methods: vec![of.way.code()],
        };
        let moment = RiskMoment::SignIn;
        let judged = self.ask_risk(ctx, moment, of.party, about).await?;
        if judged.verdict == Verdict::Refuse {
            self.end_refused(ctx, of.session, of.party).await?;
            return Err(IdentityError::RefusedByCheck.into());
        }
        if of.channel != IdentityChannel::App {
            return match judged.verdict {
                Verdict::Allow => Ok(()),
                _ => Err(IdentityError::RefusedByCheck.into()),
            };
        }
        let id = row(of.session.to_bytes());
        let first = ctx
            .read_boxed(|rx| {
                Box::pin(async move {
                    let found = rx.optional::<FindRiskChallenge>((id,)).await;
                    found.map_err(Fault::from)
                })
            })
            .await?;
        let way = of.way.code();
        match first {
            Some((first,)) if first != way => return Ok(()),
            Some(_) => {}
            None if judged.verdict == Verdict::Allow => return Ok(()),
            None => {
                self.boundaries.step_boundary(Boundary::new(
                    "identity.risk",
                    "sign_in_allowed 1",
                    Moment::BeforeChange,
                ));
                ctx.transaction_boxed(Cause::operation("identity.CompleteSignIn"), |tx| {
                    Box::pin(async move {
                        tx.run::<AddRiskChallenge>((id, way)).await?;
                        Ok::<_, Fault>(())
                    })
                })
                .await?;
            }
        }
        let other = if of.way == IdentityWay::Pin {
            "approval_key"
        } else {
            "pin"
        };
        let other = kit_contract::Code::parse(other).map_err(|_| Fault::damaged())?;
        Err(IdentityError::MoreProofNeeded { kinds: vec![other] }.into())
    }

    /// Ends a sign-in that `risk` has refused, with what waited for it.
    pub(crate) async fn end_refused(
        &self,
        ctx: &mut Context,
        session: SessionId,
        party: PartyId,
    ) -> Result<(), Fault> {
        let (id, person) = (row(session.to_bytes()), row(party.to_bytes()));
        self.boundaries.step_boundary(Boundary::new(
            "identity.risk",
            "end_refused 1",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation("identity.CompleteSignIn"), |tx| {
            Box::pin(async move {
                tx.lock::<LockAccess>(&[person]).await?;
                tx.lock::<LockSession>(&[id]).await?;
                tx.run::<DropPending>((id,)).await?;
                tx.run::<EndSessions>((&[id], "risk")).await?;
                let code = Some("WLT-1351");
                let values = ("sign_in_failed", person, Some(id), None, code);
                tx.run::<AddSignal>(values).await?;
                tell(tx).await
            })
        })
        .await
    }
}
