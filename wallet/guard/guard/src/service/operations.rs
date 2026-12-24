// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Who may call what, and the operations of the watch.

use proofs::{Hash, Stop, StopAction};

use super::{Clock, Guard, Signed, Signer, within};
use crate::decision::order::{self, Order};
use crate::home::{Desk, Home};
use crate::refusal::GuardError;
use crate::store::alarms::{self, Alarm, Notice};
use crate::store::{record, watch};

/// The operations that this program serves.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Operation {
    /// `guard.RequestPermit`.
    RequestPermit,
    /// `guard.GetPermit`.
    GetPermit,
    /// `guard.PutCover`.
    PutCover,
    /// `guard.PutStop`.
    PutStop,
    /// The records of the permits, for the watch.
    ReadRecords,
    /// `guard.RegisterKey`.
    RegisterKey,
    /// `guard.EndKey`.
    EndKey,
    /// `guard.ReportPinSet`.
    ReportPinSet,
    /// `guard.ReportPhoneChange`.
    ReportPhoneChange,
    /// `guard.ApplyStaffKeys`.
    ApplyStaffKeys,
    /// `guard.ProposePolicy`.
    ProposePolicy,
    /// `guard.SignPolicy`.
    SignPolicy,
    /// `guard.ObjectPolicy`.
    ObjectPolicy,
    /// `guard.ApplyReleases`.
    ApplyReleases,
    /// `guard.RegisterMandate`.
    RegisterMandate,
    /// `guard.EndMandate`.
    EndMandate,
    /// `guard.RegisterDestination`.
    RegisterDestination,
    /// `guard.EndDestination`.
    EndDestination,
}

impl Operation {
    /// Whether the table of callers names this identity for the operation.
    fn allows(self, home: &Home, caller: &str) -> bool {
        let named: &str = match self {
            Self::RequestPermit | Self::GetPermit | Self::RegisterMandate | Self::EndMandate => {
                &home.engine.identity
            }
            // The engine for an owner, or the part that serves the staff.
            Self::RegisterDestination | Self::EndDestination => {
                if caller == home.engine.identity {
                    &home.engine.identity
                } else {
                    &home.staff_part
                }
            }
            Self::PutCover | Self::PutStop | Self::ReadRecords => &home.watch.identity,
            Self::ReportPinSet => &home.pin.identity,
            Self::RegisterKey | Self::EndKey | Self::ReportPhoneChange => &home.identity_part,
            Self::ApplyStaffKeys
            | Self::ProposePolicy
            | Self::SignPolicy
            | Self::ObjectPolicy
            | Self::ApplyReleases => &home.staff_part,
        };
        !named.is_empty() && caller == named
    }
}

/// One record of the chain.
#[derive(Clone, PartialEq, Eq)]
pub struct Record {
    /// Its number, without gaps.
    pub n: u64,
    /// Hash of the instruction.
    pub instruction: Hash,
    /// `granted`, or the reason of the refusal.
    pub result: String,
    /// Hash of the record before.
    pub prev: Hash,
    /// Hash of this record.
    pub hash: Hash,
}

impl<S: Signer, C: Clock> Guard<S, C> {
    /// The table of callers: the transport hands over the identity that it has proven.
    pub(super) fn may(&self, operation: Operation, caller: &str) -> Result<(), GuardError> {
        if operation.allows(&self.home, caller) {
            Ok(())
        } else {
            Err(GuardError::EvidenceInvalid)
        }
    }

    /// The instruction of a caller that may ask for this.
    pub(super) fn opened(
        &self,
        operation: Operation,
        caller: &str,
        instruction: &str,
    ) -> Result<Order, GuardError> {
        self.may(operation, caller)?;
        let mut desk = Desk::new(&self.home, self.clock.now());
        order::open(&mut desk, instruction)
    }

    /// The signed permit that was given for this instruction, if there is one.
    ///
    /// # Errors
    /// The stored refusal, or `GUARD_UNAVAILABLE` where no answer can be given.
    pub async fn get_permit(
        &self,
        caller: &str,
        instruction: &str,
    ) -> Result<Option<Signed>, GuardError> {
        let order = self.opened(Operation::GetPermit, caller, instruction);
        let order = self.watched(caller, order).await?;
        within(async move {
            let client = self.pool.get().await?;
            let Some(stored) = record::stored(&**client, &order).await? else {
                return Ok(None);
            };
            if stored.result != "granted" {
                let error = GuardError::stored(&stored.result, stored.again);
                return Err(error.unwrap_or(GuardError::GuardUnavailable));
            }
            Ok(stored.id.zip(stored.statement).map(|(id, statement)| {
                let hash = Hash::of(statement.as_bytes());
                Signed {
                    id,
                    statement,
                    hash,
                }
            }))
        })
        .await
    }

    /// Takes a cover statement of the watch. An older one changes nothing.
    ///
    /// # Errors
    /// `EVIDENCE_INVALID` for what the watch has not signed; `GUARD_UNAVAILABLE`.
    pub async fn put_cover(&self, caller: &str, statement: &str) -> Result<(), GuardError> {
        self.serve(caller, async move {
            self.may(Operation::PutCover, caller)?;
            let now = self.clock.now();
            let mut desk = Desk::new(&self.home, now);
            let cover = desk
                .open::<proofs::Cover>(statement, &self.home.watch, false)
                .ok_or(GuardError::EvidenceInvalid)?;
            let mut client = self.pool.get().await?;
            let transaction = client.transaction().await?;
            // No permit is stored while the cover changes.
            crate::store::hold(&*transaction).await?;
            let times = (cover.common().iat, now);
            watch::put_cover(&*transaction, cover.body(), times).await?;
            transaction.commit().await?;
            Ok(())
        })
        .await
    }

    /// Takes a stop order of the watch. An order that lifts is refused here: it needs the
    /// signatures of [`Guard::lift_stop`].
    ///
    /// # Errors
    /// `EVIDENCE_INVALID`; `GUARD_UNAVAILABLE`.
    pub async fn put_stop(&self, caller: &str, statement: &str) -> Result<(), GuardError> {
        self.serve(caller, async move {
            self.may(Operation::PutStop, caller)?;
            let now = self.clock.now();
            let mut desk = Desk::new(&self.home, now);
            let stop = desk
                .open::<Stop>(statement, &self.home.watch, false)
                .ok_or(GuardError::EvidenceInvalid)?;
            let body = stop.body();
            let StopAction::Restrict(restrict) = &body.action else {
                return Err(GuardError::EvidenceInvalid);
            };
            let mut client = self.pool.get().await?;
            let transaction = client.transaction().await?;
            crate::store::hold(&*transaction).await?;
            let order = (body.n, body.until, statement);
            watch::put_stop(&*transaction, order, restrict, (stop.common().iat, now)).await?;
            self.seal(&*transaction, false).await?;
            transaction.commit().await?;
            Ok(())
        })
        .await
    }

    /// The alarms after a number, at most so many.
    ///
    /// # Errors
    /// `GUARD_UNAVAILABLE`.
    pub async fn alarms(
        &self,
        caller: &str,
        after: u64,
        most: u32,
    ) -> Result<Vec<Alarm>, GuardError> {
        self.serve(caller, async move {
            self.may(Operation::ReadRecords, caller)?;
            let client = self.pool.get().await?;
            Ok(alarms::alarms(&**client, after, most).await?)
        })
        .await
    }

    /// The notices to the owners of destinations after a number, at most so many.
    ///
    /// # Errors
    /// `GUARD_UNAVAILABLE`.
    pub async fn notices(
        &self,
        caller: &str,
        after: u64,
        most: u32,
    ) -> Result<Vec<Notice>, GuardError> {
        self.serve(caller, async move {
            self.may(Operation::ReadRecords, caller)?;
            let client = self.pool.get().await?;
            Ok(alarms::notices(&**client, after, most).await?)
        })
        .await
    }

    /// The records after a number, at most so many.
    ///
    /// # Errors
    /// `GUARD_UNAVAILABLE`.
    pub async fn records(
        &self,
        caller: &str,
        after: u64,
        most: u32,
    ) -> Result<Vec<Record>, GuardError> {
        self.serve(caller, async move {
            self.may(Operation::ReadRecords, caller)?;
            let client = self.pool.get().await?;
            Ok(watch::records(&**client, after, most).await?)
        })
        .await
    }
}
