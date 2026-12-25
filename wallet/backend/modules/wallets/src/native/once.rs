// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! One change for each key, with its stored answer.
//!
//! The answers stand under the calling module, not under the person or job whose request it
//! works on, and their content is that of the request to the provider. So a resumed movement
//! finds its answer, and other content under its key is refused.

use core::fmt::Write as _;

use kit_contract::{Admitted, CommitWith, DbStore, Declared, Evidence, Halt, Refused, Wire};
use kit_db::{Cause, Context, Digest, IdempotencyKey, Intention, Principal, Request, Tx};
use kit_errors::{Failure, GeneralError, UnknownCode, Unresolved};
use kit_ids::PartyId;
use ledger::{Intent, ModuleName};

use super::NativeProvider;
use super::changes::Change;
use crate::provider::{FirstPart, FirstStop};
use crate::queries::Content;
use crate::{Fault, WalletError};

kit_db::module!(
    /// The module whose schema keeps the answers and the inbox.
    pub(crate) WalletModule = "wallet"
);

/// An answer as it is stored.
struct Stored<A>(A);

impl<A: Wire> kit_db::Answer for Stored<A> {
    fn keep(&self) -> Vec<u8> {
        self.0.write().to_string().into_bytes()
    }

    fn read(kept: &[u8]) -> Option<Self> {
        A::read(serde_json::from_slice(kept).ok()?).ok().map(Self)
    }
}

/// Why nothing was stored.
pub(crate) enum Stop {
    Refused(Box<Refused>),
    Database(kit_db::DbError),
    /// The first part has refused: the code, a line end and the bytes of the caller.
    First(Vec<u8>),
}

impl From<kit_db::DbError> for Stop {
    fn from(error: kit_db::DbError) -> Self {
        Self::Database(error)
    }
}

impl kit_db::Refusal for Stop {
    fn keep(&self) -> Option<Vec<u8>> {
        match self {
            Self::First(kept) => Some(kept.clone()),
            Self::Refused(_) | Self::Database(_) => None,
        }
    }

    fn read(kept: &[u8]) -> Option<Self> {
        Some(Self::First(kept.to_vec()))
    }
}

pub(crate) fn stop(fault: Fault) -> Stop {
    let refused = match fault {
        Fault::Database(error) | Fault::Ledger(ledger::Fault::Database(error)) => {
            return Stop::Database(error);
        }
        Fault::Refused(error) => Refused::of(error),
        Fault::Ledger(ledger::Fault::Refused(error)) => Refused::of(error),
        Fault::Ledger(ledger::Fault::General(error)) | Fault::General(error) => error.into(),
        other => Failure::internal(other).into(),
    };
    Stop::Refused(Box::new(refused))
}

/// The code and the bytes of the caller in a kept refusal of a first part.
pub(crate) fn split(kept: &[u8]) -> Option<(&str, &[u8])> {
    let end = kept.iter().position(|byte| *byte == b'\n')?;
    let (code, rest) = kept.split_at_checked(end)?;
    Some((core::str::from_utf8(code).ok()?, rest.get(1..)?))
}

async fn run_first<R, F>(tx: &mut Tx<'_>, first: &F, request: &R) -> Result<(), Stop>
where
    F: FirstPart<DbStore, R>,
{
    match first.run(tx, request).await {
        Ok(()) => Ok(()),
        Err(FirstStop::Database(error)) => Err(Stop::Database(error)),
        Err(FirstStop::Refused(bytes)) => {
            let code = first.refusal(&bytes).failure.code().to_string();
            let mut kept = code.into_bytes();
            kept.push(b'\n');
            kept.extend(bytes);
            Err(Stop::First(kept))
        }
    }
}

/// The failure for a fault of the database after which nothing was changed.
pub(crate) fn passed(error: kit_db::DbError) -> Failure {
    match error.general() {
        Some(general) => general.into(),
        None => Failure::internal(error),
    }
}

/// The key of the ledger for a key of a caller. A code takes no long run of digits, so the
/// sixteen bytes stand in groups.
fn ledger_key(key: &IdempotencyKey) -> Result<kit_contract::Code, GeneralError> {
    let invalid = GeneralError::InvalidRequest {
        field: "idempotency_key",
    };
    let mut text = String::from("k");
    for pair in key.row().as_bytes().chunks(2) {
        text.push('.');
        for byte in pair {
            write!(text, "{byte:02x}").map_err(|_| invalid)?;
        }
    }
    kit_contract::Code::parse(&text).map_err(|_| invalid)
}

impl NativeProvider {
    /// Carries out a change once. The first part of the caller, the change, its answer and the
    /// last part of the caller become final together.
    pub(super) async fn change<O, C, F, W>(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<O>,
        cause: Cause,
        request: C,
        (first, with): (&F, &W),
    ) -> Result<C::Answer, Halt<WalletError>>
    where
        O: Declared,
        C: Change,
        F: FirstPart<DbStore, C>,
        W: CommitWith<DbStore, C::Answer>,
    {
        let (mut own, key, intent) = self.prepared(ctx, admitted, &request).await?;
        let cause = match first.proof() {
            Some((class, hash)) => cause.with_proof(class, hash),
            None => cause,
        };
        // Who has confirmed comes from the evidence of the call, never from the request.
        let confirmed: Vec<PartyId> = match admitted.evidence() {
            Evidence::HandedOn(person, _) => vec![*person],
            _ => Vec::new(),
        };
        let confirmed = &confirmed;
        let intention = Intention::new(WalletModule, key).kept_for_ever();
        let (request, intent) = (&request, &intent);
        let done = own.once_boxed(intention, cause, |tx| {
            Box::pin(async move {
                run_first(tx, first, request).await?;
                let answer = request
                    .carry(self, tx, intent, confirmed)
                    .await
                    .map_err(stop)?;
                let taken = with.commit(tx, &answer).await;
                taken.map_err(|failure| Stop::Refused(Box::new(failure.into())))?;
                Ok::<_, Stop>(Stored(answer))
            })
        });
        let refuse = |failure: Failure| Halt::Passed(failure.into());
        match done.await {
            Ok(once) => Ok(once.answer().0),
            Err(Stop::Refused(refused)) => Err(Halt::Passed(*refused)),
            Err(Stop::First(kept)) => Err(Halt::Passed(match split(&kept) {
                Some((_, bytes)) => first.refusal(bytes),
                None => Failure::internal(Fault::Damaged("refusal")).into(),
            })),
            Err(Stop::Database(error @ kit_db::DbError::OutcomeUnknown { .. })) => {
                Err(match request.to_read() {
                    Some(read) => Halt::Unknown(
                        Unresolved::new(UnknownCode::DEADLINE_EXCEEDED, read).with_cause(error),
                    ),
                    None => refuse(Failure::internal(error)),
                })
            }
            Err(Stop::Database(error)) => Err(refuse(passed(error))),
        }
    }

    /// The context under which the answer of this request stands, with its key and the key
    /// of the ledger.
    async fn prepared<O: Declared, C: Change>(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<O>,
        request: &C,
    ) -> Result<(Context, IdempotencyKey, Intent), Halt<WalletError>> {
        let refuse = |failure: Failure| Halt::Passed(failure.into());
        let module = admitted.principal().calling_module();
        let module = module.ok_or_else(|| refuse(GeneralError::NotAllowed.into()))?;
        let key = admitted.key().map(kit_contract::UuidText::as_str);
        let key = IdempotencyKey::parse(key.unwrap_or_default()).map_err(|e| refuse(e.into()))?;
        let intent = Intent {
            module: ModuleName::parse(module.name())
                .map_err(|_| refuse(GeneralError::NotAllowed.into()))?,
            key: ledger_key(&key).map_err(|e| refuse(e.into()))?,
        };
        let bytes = request.write().to_string().into_bytes();
        let reading = ctx.read_boxed(|tx| {
            let bytes = &bytes;
            Box::pin(async move { tx.optional::<Content>((bytes,)).await })
        });
        let found = reading.await.map_err(|error| refuse(passed(error)))?;
        let hash = found.and_then(|(hash,)| <[u8; 32]>::try_from(hash).ok());
        let hash = hash.ok_or_else(|| refuse(Failure::internal(Fault::Damaged("hash"))))?;
        let asked = Request {
            trace: ctx.request().trace,
            hash: Digest::new(hash),
            principal: Principal::parse(module.name()).map_err(|e| refuse(passed(e)))?,
        };
        let own = Context::new(&self.database, ctx.deadline(), asked);
        Ok((own, key, intent))
    }
}
