// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! One answer for each key of a caller and an operation (contracts/types.md §6, `ARC-030`).
//!
//! The key is taken before the function of a change runs and ended after it: with its answer,
//! sealed, or free again after a refusal. A key stays bound to its content. A run that did not
//! end holds its key for 30 s; then the same content may run again. The database holds these
//! rules; it sees keyed hashes and sealed bytes only.

use core::time::Duration;
use kit_flow::{Boundary, Moment};

use kit_contract::{Admitted, Declared, Halt, Value, Wire};
use kit_db::{Cause, Context, DbError, RowId, Tx};
use kit_errors::GeneralError;

use crate::IdentityError;
use crate::module::{Fault, SignIn};
use crate::queries::{ClaimRequest, EndRequest, EndRunning, ForgetRequests, RequestState};
use crate::secrets::Secrets;

/// What a repeat gets after the end of an operation whose answer is not kept.
#[derive(Clone, Copy, PartialEq, Eq)]
enum After {
    /// Nothing is carried out a second time: `WLT-0008`.
    Nothing,
    /// The function runs and decides, because identity.md says what a repeat gets.
    Decides,
}

/// The operations whose answers are never stored, also not sealed, each with the reason. The
/// database refuses a stored answer for each of them.
const UNKEPT: &[(&str, After, &str)] = &[
    ("identity.GetCodeOwner", After::Nothing, "name of a person"),
    (
        "identity.StartSignIn",
        After::Nothing,
        "web code; ID of a sign-in of a public caller",
    ),
    (
        "identity.AddProof",
        After::Nothing,
        "code to show to staff, number of the browser",
    ),
    ("identity.CompleteSignIn", After::Nothing, "token"),
    ("identity.GetChallenge", After::Nothing, "challenge"),
    ("identity.SwitchRole", After::Nothing, "token"),
    ("identity.RegisterDevice", After::Nothing, "content to sign"),
    (
        "identity.PrepareApproval",
        After::Nothing,
        "content to sign",
    ),
    (
        "identity.ScanWebCode",
        After::Nothing,
        "content to sign, numbers to choose from",
    ),
    ("identity.StartUssdSession", After::Nothing, "token"),
    ("identity.VerifyUssdPin", After::Nothing, "token"),
    ("identity.StartRecovery", After::Nothing, "content to sign"),
    ("identity.StopRecovery", After::Nothing, "content to sign"),
    (
        "identity.CompleteRecovery",
        After::Nothing,
        "content to sign",
    ),
    (
        "identity.RenewToken",
        After::Decides,
        "token; the next token while the session is active",
    ),
    (
        "identity.CreatePayerCode",
        After::Decides,
        "payer code; a repeat shows the same",
    ),
    (
        "identity.RedeemPayerCode",
        After::Decides,
        "evidence; the same request, the same answer",
    ),
    (
        "identity.VerifyApproval",
        After::Decides,
        "checked against access and approval each time",
    ),
    (
        "identity.GetEvidence",
        After::Decides,
        "evidence; given again after a crash",
    ),
];

/// How long a repeat pauses between two looks, and how often: 5 s together.
const PAUSE: Duration = Duration::from_millis(100);
const LOOKS: u32 = 50;

/// One change that a caller asks for under a key.
#[derive(Clone)]
pub(crate) struct Intention {
    caller: [u8; 32],
    operation: &'static str,
    key: RowId,
    content: [u8; 32],
}

/// What a claimed key allows.
pub(crate) enum Step<A> {
    /// The function runs; the number names this run.
    Run(i32),
    /// The first answer.
    Answer(A),
}

/// What the database says about a key.
type Found = (String, i32, Option<Vec<u8>>);

/// The first request has not ended, or its answer is not kept.
pub(crate) const fn still_running() -> Fault {
    Fault::General(GeneralError::StillRunning {
        after: Duration::from_secs(1),
    })
}

fn unkept(operation: &str) -> Option<After> {
    let found = UNKEPT.iter().find(|(name, ..)| *name == operation);
    found.map(|(_, after, _)| *after)
}

fn key_row(uuid: &str) -> Option<RowId> {
    let digits: String = uuid.chars().filter(|c| *c != '-').collect();
    let number = u128::from_str_radix(&digits, 16).ok()?;
    Some(RowId::new(number.to_be_bytes()))
}

impl Intention {
    /// Takes the key for one run, or says what stands under it.
    pub(crate) async fn take(&self, tx: &mut Tx<'_>) -> Result<Found, Fault> {
        let again = unkept(self.operation) == Some(After::Decides);
        let params = (
            &self.caller[..],
            self.operation,
            self.key,
            &self.content[..],
            again,
        );
        let found = tx.optional::<ClaimRequest>(params).await?;
        found.ok_or_else(Fault::damaged)
    }

    /// Ends the run with this number, if it still holds the key.
    pub(crate) async fn end(
        &self,
        tx: &mut Tx<'_>,
        turn: i32,
        state: &str,
        answer: Option<&[u8]>,
    ) -> Result<(), Fault> {
        let params = (
            &self.caller[..],
            self.operation,
            self.key,
            turn,
            state,
            answer,
        );
        tx.run::<EndRequest>(params).await?;
        Ok(())
    }
}

impl Intention {
    /// Ends the key inside the transaction of its act, so that a stop after the commit cannot
    /// carry the act out again. A key that another run has ended takes this act back. Without a
    /// claim there is no key to end.
    pub(crate) async fn ends_with(
        &self,
        tx: &mut Tx<'_>,
        answer: Option<&[u8]>,
    ) -> Result<(), Fault> {
        let (caller, content) = (&self.caller[..], &self.content[..]);
        let values = (caller, self.operation, self.key, content, answer);
        if tx.run::<EndRunning>(values).await? == 0 {
            let values = (caller, self.operation, self.key);
            if tx.optional::<RequestState>(values).await?.is_some() {
                return Err(still_running());
            }
        }
        Ok(())
    }

    /// The code that this request sends: a repeat after a stop sends the same one.
    pub(crate) fn code(&self, secrets: &Secrets) -> String {
        let hash = secrets.hash("code-of", &[&self.content]);
        let value = hash
            .iter()
            .take(8)
            .fold(0_u64, |sum, byte| (sum << 8) | u64::from(*byte));
        format!("{:06}", value % 1_000_000)
    }
}

impl<P, O> SignIn<P, O> {
    /// Caller, operation, key and content as keyed hashes. A caller that is `public` is known
    /// by nothing but cell and channel; the request then has to name its sign-in or object.
    pub(crate) fn intention<Op: Declared>(
        &self,
        admitted: &Admitted<Op>,
        request: &Op::Request,
    ) -> Result<Intention, Fault> {
        let principal = admitted.principal();
        let key = admitted.key().and_then(|key| key_row(key.as_str()));
        let key = key.ok_or(Fault::invalid("idempotency_key"))?;
        let operation = Op::OPERATION.full_name;
        let acting = principal.acting_for();
        let acting = acting.map_or_else(String::new, |who| who.whom().to_string());
        let caller = self.secrets.hash(
            "request-caller",
            &[
                principal.cell().to_string().as_bytes(),
                principal.caller().word().as_bytes(),
                principal.name().as_bytes(),
                acting.as_bytes(),
            ],
        );
        // Another session or channel of the same person does not ask the same.
        let session = principal.evidence().session();
        let session = session.map_or_else(String::new, |s| s.id().to_string());
        let content = self.secrets.hash(
            "request-content",
            &[
                &caller,
                operation.as_bytes(),
                key.as_bytes(),
                format!("{:?}", principal.channel()).as_bytes(),
                session.as_bytes(),
                request.write().to_string().as_bytes(),
            ],
        );
        Ok(Intention {
            caller,
            operation,
            key,
            content,
        })
    }

    /// What the sealed answer of this intention is bound to.
    fn bound(&self, of: &Intention) -> [u8; 32] {
        let parts: [&[u8]; 3] = [&of.caller, of.operation.as_bytes(), of.key.as_bytes()];
        self.secrets.hash("request-answer", &parts)
    }

    /// The answer as it is stored; nothing where it may not be.
    pub(crate) fn kept(&self, of: &Intention, answer: &impl Wire) -> Option<Vec<u8>> {
        if unkept(of.operation).is_some() {
            return None;
        }
        let text = answer.write().to_string();
        self.secrets.seal(self.bound(of), text.as_bytes())
    }

    /// The step for what was found; nothing while the first request still runs.
    pub(crate) fn judge<A: Wire>(
        &self,
        of: &Intention,
        found: Found,
    ) -> Result<Option<Step<A>>, Fault> {
        let (word, turn, answer) = found;
        match (word.as_str(), answer) {
            ("run", None) => Ok(Some(Step::Run(turn))),
            ("busy", None) => Ok(None),
            ("reused", None) => Err(GeneralError::KeyReused.into()),
            // It was carried out, and its answer is not one that is kept.
            ("done", None) => Err(still_running()),
            ("done", Some(sealed)) => {
                let text = self.secrets.open(self.bound(of), &sealed);
                let value = text.and_then(|text| serde_json::from_slice::<Value>(&text).ok());
                let answer = value.and_then(|value| A::accept(value).ok());
                Ok(Some(Step::Answer(answer.ok_or_else(Fault::damaged)?)))
            }
            _ => Err(Fault::damaged()),
        }
    }

    /// Takes the key in a transaction of its own, and waits up to 5 s for a first request.
    pub(crate) async fn claim<A: Wire>(
        &self,
        ctx: &mut Context,
        intention: &Intention,
    ) -> Result<Step<A>, Fault> {
        for _ in 0..LOOKS {
            self.boundaries.step_boundary(Boundary::new(
                "identity.once",
                "claim 1",
                Moment::BeforeChange,
            ));
            let found = ctx
                .transaction_boxed(Cause::operation(intention.operation), |tx| {
                    Box::pin(async move { intention.take(tx).await })
                })
                .await;
            match found {
                Ok(found) => {
                    if let Some(step) = self.judge(intention, found)? {
                        return Ok(step);
                    }
                }
                // The first request holds the row in its own transaction.
                Err(Fault::Database(DbError::Locked)) => {}
                Err(fault) => return Err(fault),
            }
            tokio::time::sleep(PAUSE).await;
        }
        Err(still_running())
    }

    /// Keeps the answer, or frees the key after a refusal. Where nobody knows the end, the key
    /// stays held. A failure here changes no answer: the key then runs out after 30 s.
    pub(crate) async fn conclude<A: Wire + Sync>(
        &self,
        ctx: &mut Context,
        intention: &Intention,
        turn: i32,
        done: &Result<A, Halt<IdentityError>>,
    ) {
        let (state, answer) = match done {
            Ok(answer) => ("done", self.kept(intention, answer)),
            Err(Halt::Unknown(_)) => return,
            Err(_) => ("free", None),
        };
        self.boundaries.step_boundary(Boundary::new(
            "identity.once",
            "conclude 1",
            Moment::BeforeChange,
        ));
        let ended = ctx
            .transaction_boxed(Cause::operation(intention.operation), |tx| {
                let answer = answer.as_deref();
                Box::pin(async move { intention.end(tx, turn, state, answer).await })
            })
            .await;
        if let Err(fault) = ended {
            eprintln!("{fault:?}");
        }
    }

    /// Forgets keys and answers older than 7 days and returns how many; 1000 mean that there
    /// may be others. The program calls it for as long as it runs.
    ///
    /// # Errors
    /// Every `DbError` of the transaction.
    pub async fn forget_requests(&self, ctx: &mut Context) -> Result<usize, DbError> {
        self.boundaries.step_boundary(Boundary::new(
            "identity.once",
            "forget_requests 1",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::job("identity.ForgetRequests"), |tx| {
            Box::pin(async move { Ok(tx.take::<ForgetRequests>(()).await?.len()) })
        })
        .await
    }
}
