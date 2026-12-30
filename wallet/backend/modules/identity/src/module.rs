// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The sign-in: what it needs from outside, its settings and why it does not do something.

use core::future::Future;
use core::time::Duration;
use kit_flow::Boundaries;
use std::sync::Arc;

use kit_contract::{EntityRef, Halt, Halted, PersonalText, Refusal, SessionToken};
use kit_db::{Context, DbError, RowId};
use kit_errors::{GeneralError, RecordId, UnknownCode, Unresolved};
use kit_ids::{ApprovalId, Clock, DeviceId, Instant, PartyId, Random, SessionId, StaffId};

use crate::KeyEnrolment;
use crate::pace::Pace;
use crate::queries::SigningKey;
use crate::risk::{RiskFallbacks, RiskMoment, RiskQuestion};
use crate::secrets::Secrets;
use crate::stops::StopState;
use crate::{IdentityChannel, IdentityWay};
use crate::{IdentityError, IdentityLevel, IdentityPinState, IdentityRole};

/// The settings of identity.md §9 that the built operations use, at their defaults.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Settings {
    /// `identity.signInLifetime`.
    pub sign_in_seconds: u32,
    /// `identity.sessionLifetime`.
    pub session_seconds: u32,
    /// `identity.sessionIdle`.
    pub idle_seconds: u32,
    /// `identity.smsCodeLifetime`.
    pub code_seconds: u32,
    /// `identity.smsCodeTries`.
    pub code_tries: u8,
    /// `identity.maxDevices`.
    pub max_devices: u8,
    /// `identity.maxPersonsPerDevice`.
    pub max_persons_per_device: u8,
    /// `identity.approvalLifetime`.
    pub approval_seconds: u32,
    /// `identity.requestLifetime`: how long a question to a guardian waits and its yes counts.
    pub request_seconds: u32,
    /// `authentication.factorsForbidden` of the pack, as `check_factors` has accepted it.
    pub factors_forbidden: crate::Forbidden,
    /// `identity.keyOverlap`, in seconds.
    pub key_overlap_seconds: u32,
    /// `identity.coolingOff`.
    pub cooling_off_seconds: u32,
    /// `identity.simChangeWindow`.
    pub sim_change_window: Duration,
    /// Whether `identity.simCheckMissing` is `stronger`.
    pub sim_answer_needed: bool,
    /// `identity.attemptLimits` for one phone number in an hour.
    pub number_attempts: i32,
    /// `identity.attemptLimits` for one phone in an hour.
    pub phone_attempts: i32,
    /// `identity.attemptLimits` for one network address in an hour.
    pub address_attempts: i32,
    /// `identity.tokenRate`: the most tokens of one minute.
    pub token_rate: u32,
    /// `identity.minAssurance` as a level of 1 to 3.
    pub min_assurance: u8,
    /// Sign-ins of phones that are not known, which the cell usually sees in an hour.
    pub cell_usual_attempts: i32,
    /// `identity.attemptLimits` for the cell: this many times its usual number.
    pub cell_attempt_factor: i32,
    /// `sim.phoneChangeMaxLifetime` of the country pack.
    pub phone_changes: u8,
    /// `identity.payerCodeLifetime`.
    pub payer_code_seconds: u32,
    /// `identity.payerCodeTries`.
    pub payer_code_tries: u8,
    /// `identity.payerCodeLength`.
    pub payer_code_digits: u8,
    /// `identity.recoveryWait`; `None` when it cannot be read, and then nothing completes.
    pub recovery_wait_seconds: Option<u32>,
    /// `identity.recoveryLifetime`.
    pub recovery_seconds: u32,
    /// `identity.confirmationLifetime`.
    pub confirmation_seconds: u32,
    /// Whether `identity.confirmers` is `staff_and_agent`.
    pub agents_confirm: bool,
    /// `identity.agentConfirmationsPerDay`.
    pub agent_confirmations_a_day: u8,
    /// `identity.passkeys` is `portal`.
    pub passkeys: bool,
    /// `identity.challengeLifetime`.
    pub challenge_seconds: u32,
    /// `identity.webSignInLifetime`.
    pub web_sign_in_seconds: u32,
    /// `identity.webSessionLifetime`.
    pub web_session_seconds: u32,
    /// `business.sessionIdle`.
    pub web_idle_seconds: u32,
    /// `reach.ussdSessionLimit`.
    pub ussd_session_seconds: u32,
    /// `risk.decisionDeadline`: a later answer is no answer.
    pub risk_deadline: Duration,
    /// `risk.missingAnswer`.
    pub missing_answer: RiskFallbacks,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            sign_in_seconds: 30 * 60,
            session_seconds: 30 * 24 * 3600,
            idle_seconds: 5 * 60,
            code_seconds: 5 * 60,
            code_tries: 3,
            max_devices: 3,
            max_persons_per_device: 2,
            approval_seconds: 2 * 60,
            request_seconds: 86_400,
            factors_forbidden: crate::Forbidden::default(),
            key_overlap_seconds: 7 * 24 * 3600,
            cooling_off_seconds: 24 * 3600,
            sim_change_window: Duration::from_hours(7 * 24),
            sim_answer_needed: true,
            number_attempts: 10,
            phone_attempts: 20,
            cell_usual_attempts: 1000,
            cell_attempt_factor: 5,
            address_attempts: 300,
            token_rate: 1000,
            min_assurance: 2,
            phone_changes: 1,
            payer_code_seconds: 10 * 60,
            payer_code_tries: 3,
            payer_code_digits: 6,
            recovery_wait_seconds: Some(24 * 3600),
            recovery_seconds: 14 * 24 * 3600,
            confirmation_seconds: 30 * 60,
            agents_confirm: false,
            agent_confirmations_a_day: 5,
            passkeys: true,
            challenge_seconds: 2 * 60,
            web_sign_in_seconds: 60,
            web_session_seconds: 12 * 3600,
            web_idle_seconds: 15 * 60,
            ussd_session_seconds: 120,
            risk_deadline: Duration::from_millis(80),
            missing_answer: RiskFallbacks::default(),
        }
    }
}

impl Settings {
    /// The waiting time, if it can be read: 12 h to 14 d and at most half of the lifetime of a
    /// recovery (identity.md §9).
    pub(crate) fn recovery_wait(&self) -> Option<i32> {
        let lifetime = self.recovery_seconds;
        let wait = self.recovery_wait_seconds.filter(|wait| {
            (12 * 3600..=14 * 24 * 3600).contains(wait) && wait.saturating_mul(2) <= lifetime
        })?;
        i32::try_from(wait).ok()
    }
}

/// The web origin of the institution, to which its passkeys belong.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Web {
    /// The origin as the browser names it, `https://` and the host.
    pub origin: String,
    /// The site of the passkeys: the host of the origin or a parent of it.
    pub site: String,
}

/// The key under which the USSD gateway signs what it has seen.
#[derive(Clone)]
pub struct Gateway {
    /// The issuer of its statements.
    pub issuer: String,
    /// Its keys.
    pub keys: proofs::Keys,
}

/// A browser as a person is shown it.
#[derive(Clone, PartialEq, Eq)]
pub struct Browser {
    /// The browser.
    pub name: PersonalText,
    /// City and country.
    pub place: PersonalText,
}

/// What the sign-in trusts when it checks a confirmation itself.
pub struct Trust {
    /// Its own cell.
    pub cell: kit_ids::CellId,
    /// The environment of the cell.
    pub env: proofs::Env,
    /// The name under which the PIN service signs.
    pub pin_issuer: String,
    /// The name under which this part receives.
    pub audience: String,
    /// The public keys of the PIN service.
    pub pin_keys: proofs::Keys,
    /// The approved releases.
    pub releases: Vec<proofs::Release>,
    /// The public proof key of the watch, to which evidence is sealed: a point on P-256.
    pub watch_key: Vec<u8>,
    /// The web origin of the business portal; without it there is no passkey and no sign-in
    /// in a browser.
    pub web: Option<Web>,
    /// The USSD gateway of the cell; without it there is no session on USSD.
    pub gateway: Option<Gateway>,
    /// The bank's own sign-in, where `identity.mode` is `external`.
    pub bank: Option<crate::Bank>,
}

/// What the SIM check of the operator said.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sim {
    /// When the SIM or the operator last changed, if it ever did.
    pub changed_at: Option<Instant>,
}

/// What a token has to say; the key service signs it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TokenClaims {
    /// The session.
    pub session: SessionId,
    /// The person.
    pub party: PartyId,
    /// The phone.
    pub device: Option<DeviceId>,
    /// Thumbprint of the phone key, without which the token is worth nothing.
    pub key: String,
    /// How the person signed in.
    pub way: IdentityWay,
    /// Where the session is.
    pub channel: IdentityChannel,
    /// The session ends then, where that is sooner than the token would.
    pub until: Option<Instant>,
    /// When it was made; it ends 5 min later.
    pub at: Instant,
    /// In which role the person acts.
    pub role: IdentityRole,
    /// The outlet, shop, company or child for whom; only after a check of `party`.
    pub acting_for: Option<EntityRef>,
}

/// What the module of an operation declares about its change.
pub struct Declaration {
    /// The content that the person confirms, made with the function `content`.
    pub content: proofs::Content,
    /// The least level.
    pub level: IdentityLevel,
    /// The question for `risk`, if the change has one.
    pub question: Option<RiskMoment>,
}

/// The parts that the sign-in asks. Every `None` means: no clear answer.
pub trait Outside: Send + Sync {
    /// The stop orders for this person or key, directly or by a wider scope, and the service
    /// level, as they are now. The key is its thumbprint.
    fn stops(
        &self,
        party: Option<PartyId>,
        key: Option<&str>,
    ) -> impl Future<Output = Option<StopState>> + Send;
    /// `reach.CheckUssdAccess`: whether country, institution and customer allow USSD.
    fn ussd_access(&self, party: PartyId) -> impl Future<Output = Option<bool>> + Send {
        let _ = party;
        async { None }
    }
    /// The browser of a sign-in and where it is, as the request layer saw them.
    fn browser_of(&self, session: SessionId) -> impl Future<Output = Option<Browser>> + Send {
        let _ = session;
        async { None }
    }
    /// The person who uses this number, as `party` knows it.
    fn person_of(&self, phone: &PersonalText) -> impl Future<Output = Option<PartyId>> + Send;
    /// Whether the statement of the secure hardware holds for this key.
    fn attested(&self, key: &[u8], proof: &[u8]) -> impl Future<Output = Option<bool>> + Send;
    /// The signed statement of the connector for face checks: the person of this number, alive
    /// and equal to the reference. No statement for every other case.
    fn face(
        &self,
        phone: &PersonalText,
        check: &str,
    ) -> impl Future<Output = Option<Vec<u8>>> + Send;
    /// The state of the PIN, as `pin.GetState` gives it.
    fn pin_state(&self, party: PartyId) -> impl Future<Output = Option<IdentityPinState>> + Send;
    /// `sim_status`.
    fn sim(&self, phone: &PersonalText) -> impl Future<Output = Option<Sim>> + Send;
    /// Sends a code by SMS, which says what it is for (`MSG-023`).
    fn send_code(
        &self,
        phone: &PersonalText,
        code: &str,
        purpose: crate::IdentityCodePurpose,
    ) -> impl Future<Output = Option<()>> + Send;
    /// `risk.Decide`: its word `allow`, `challenge`, `hold` or `refuse`.
    fn decide(&self, question: &RiskQuestion) -> impl Future<Output = Option<String>> + Send;
    /// The signed `wallet-session` statement of these claims, under the key of this name,
    /// which the module has chosen (`IDN-051`).
    fn token(
        &self,
        claims: &TokenClaims,
        signer: &str,
    ) -> impl Future<Output = Option<SessionToken>> + Send;
    /// `guard.RegisterKey`: whether the guard has entered the key.
    fn register_key(
        &self,
        party: PartyId,
        device: DeviceId,
        enrolment: &KeyEnrolment,
    ) -> impl Future<Output = Option<bool>> + Send;
    /// The declaration of an operation (`ARC-036`): what its module makes from the request.
    /// `None` without a declaration.
    fn declared(
        &self,
        operation: &str,
        request: &[u8],
        binding: &proofs::Binding,
    ) -> impl Future<Output = Option<Declaration>> + Send;
    /// `guard.EndKey`: whether the guard has ended the key.
    fn end_key(
        &self,
        party: PartyId,
        device: DeviceId,
        thumbprint: &str,
    ) -> impl Future<Output = Option<bool>> + Send;
    /// The identifier that the platform asserts for the physical phone with this key. `None`
    /// when it names none. It can only take away (`IDN-028`).
    fn platform_device(&self, phone_key: &[u8]) -> impl Future<Output = Option<String>> + Send;
    /// `party.CheckRight`: whether the person may act in this role for this party now.
    fn check_right(
        &self,
        party: PartyId,
        role: IdentityRole,
        acting_for: &EntityRef,
    ) -> impl Future<Output = Option<bool>> + Send;
    /// Whether this outlet or merchant exists, as the part that owns it says.
    fn receives(&self, who: &EntityRef) -> impl Future<Output = Option<bool>> + Send;
    /// `party.ChangePhone` for the number that was just proven; when it takes effect. A repeat
    /// with the same key has one effect.
    fn change_phone(
        &self,
        party: PartyId,
        number: &PersonalText,
        key: &str,
    ) -> impl Future<Output = Option<Instant>> + Send;
    /// Whether the person of the staff is this person or a declared relative; `None` if not
    /// known.
    fn related_to(
        &self,
        staff: StaffId,
        party: PartyId,
    ) -> impl Future<Output = Option<bool>> + Send;

    /// The name of this person as `parties` masks it; `None` if not known.
    fn masked_name(&self, party: PartyId) -> impl Future<Output = Option<PersonalText>> + Send;

    /// The ID token of the bank's token endpoint for this code and value of PKCE. `None`
    /// while the bank gives no clear answer.
    fn bank_token(
        &self,
        code: &str,
        verifier: &str,
    ) -> impl Future<Output = Option<PersonalText>> + Send {
        let _ = (code, verifier);
        async { None }
    }

    /// The evidence that was stored with this approval of the person.
    fn approval_evidence(&self, id: ApprovalId) -> impl Future<Output = Option<Vec<u8>>> + Send;
}

/// The sign-in over its database, the PIN service and the parts outside.
pub struct SignIn<P, O> {
    pub(crate) pin: P,
    pub(crate) outside: O,
    pub(crate) secrets: Secrets,
    pub(crate) trust: Trust,
    pub(crate) settings: Settings,
    pub(crate) clock: Arc<dyn Clock>,
    pub(crate) random: Arc<dyn Random>,
    pub(crate) boundaries: Boundaries,
}

impl<P: Send + Sync, O: Outside> SignIn<P, O> {
    /// The token of these claims, signed by a key that every part knows.
    pub(crate) async fn signed_token(
        &self,
        ctx: &mut Context,
        claims: &TokenClaims,
        pace: Pace,
    ) -> Result<SessionToken, Fault> {
        let overlap = self.overlap()?;
        let session = row(claims.session.to_bytes());
        let name = ctx
            .read_boxed(move |rx| {
                Box::pin(async move {
                    let found = rx.optional::<SigningKey>((overlap, session)).await?;
                    Ok::<_, Fault>(found)
                })
            })
            .await?;
        let (name,) = name.ok_or_else(unanswered)?;
        self.count_token(ctx, claims, pace).await?;
        let token = self.outside.token(claims, &name).await;
        token.ok_or_else(unanswered)
    }
}

impl<P, O> SignIn<P, O> {
    /// Tells this register of each step boundary from now on (`VER-050`).
    pub fn watched_by(&mut self, boundaries: Boundaries) {
        self.boundaries = boundaries;
    }

    /// The sign-in with these parts.
    #[must_use]
    pub fn new(
        (pin, outside): (P, O),
        secrets: Secrets,
        trust: Trust,
        settings: Settings,
        (clock, random): (Arc<dyn Clock>, Arc<dyn Random>),
    ) -> Self {
        Self {
            pin,
            outside,
            secrets,
            trust,
            settings,
            clock,
            random,
            boundaries: Boundaries::default(),
        }
    }
}

/// Why something was not done.
#[derive(Debug)]
pub(crate) enum Fault {
    Refused(IdentityError),
    General(GeneralError),
    Below(Halted),
    Database(DbError),
}

impl From<DbError> for Fault {
    fn from(error: DbError) -> Self {
        Self::Database(error)
    }
}

impl From<IdentityError> for Fault {
    fn from(error: IdentityError) -> Self {
        Self::Refused(error)
    }
}

impl From<GeneralError> for Fault {
    fn from(error: GeneralError) -> Self {
        Self::General(error)
    }
}

impl Fault {
    /// A value that does not have the form this program writes.
    pub(crate) const fn damaged() -> Self {
        Self::General(GeneralError::StoppedForSafety)
    }

    pub(crate) const fn invalid(field: &'static str) -> Self {
        Self::General(GeneralError::InvalidRequest { field })
    }

    /// The end of an operation that has steps outside. `session` names what to read if it is
    /// not known whether the change stands.
    pub(crate) fn halt(self, session: SessionId) -> Halt<IdentityError> {
        match self {
            Self::Refused(error) => error.into(),
            Self::General(error) => error.into(),
            Self::Below(halted) => halted.into(),
            Self::Database(error) => match (&error, RecordId::parse(&session.to_string())) {
                (DbError::OutcomeUnknown { .. }, Some(record)) => {
                    Unresolved::new(UnknownCode::DEADLINE_EXCEEDED, record).into()
                }
                _ => error
                    .general()
                    .unwrap_or(GeneralError::StoppedForSafety)
                    .into(),
            },
        }
    }

    /// The end of an operation that writes inside the transaction of its caller.
    pub(crate) fn refusal(self) -> Refusal<IdentityError> {
        match self {
            Self::Refused(error) => error.into(),
            Self::General(error) => error.into(),
            Self::Below(_) => GeneralError::StoppedForSafety.into(),
            Self::Database(error) => error
                .general()
                .unwrap_or(GeneralError::StoppedForSafety)
                .into(),
        }
    }
}

pub(crate) fn row<const N: usize>(bytes: [u8; N]) -> RowId
where
    [u8; 16]: From<[u8; N]>,
{
    RowId::new(bytes.into())
}

/// An answer of another part that did not come.
pub(crate) const fn unanswered() -> Fault {
    Fault::General(GeneralError::DependencyUnavailable {
        after: Duration::from_secs(30),
    })
}

#[cfg(test)]
mod tests {
    use super::Settings;

    // Verifies: IDN-101.
    #[test]
    fn a_waiting_time_that_cannot_be_read_is_none() {
        let with = |wait| {
            let settings = Settings {
                recovery_wait_seconds: wait,
                ..Settings::default()
            };
            settings.recovery_wait()
        };
        assert_eq!(with(Some(24 * 3600)), Some(24 * 3600));
        assert_eq!(with(Some(12 * 3600)), Some(12 * 3600));
        for wrong in [None, Some(0), Some(12 * 3600 - 1), Some(8 * 24 * 3600)] {
            assert_eq!(with(wrong), None, "{wrong:?}");
        }
    }
}
