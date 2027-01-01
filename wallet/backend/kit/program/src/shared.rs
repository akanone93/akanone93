// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The interfaces that many modules have, asked over the network (module-map.md §3.1): the
//! queue of staff, the end of a relationship and the uses of a wallet. No answer is never
//! "nothing": it is an error of its own.

use core::future::{Future, poll_fn};
use core::pin::Pin;
use core::task::Poll;
use core::time::Duration;

use kit_contract::shared::closure::{
    CloseRequest, ListObligationsRequest, ListObligationsResponse, Obligation,
};
use kit_contract::shared::queue::{PutRequest, QueueItem, WithdrawRequest};
use kit_contract::shared::wallet_use::{ListUsesRequest, ListUsesResponse, Use};
use kit_contract::{Code, Module, UuidText, Wire};
use kit_ids::{CaseId, PartyId, WalletId};

use crate::ask::{Asking, Called, NotDone, intention};

/// The longest time of a reading and of a change.
const READING: Duration = Duration::from_secs(3);
const CHANGE: Duration = Duration::from_secs(10);

const fn of(name: &'static str, of: Module, acts: bool) -> Called {
    Called { name, of, acts }
}

fn read<T: Wire>(answer: serde_json::Value) -> Result<T, NotDone> {
    T::accept(answer).map_err(|_| NotDone::Unknown(None))
}

impl Asking {
    /// Puts an item into the queue of staff. The same item again changes nothing.
    ///
    /// # Errors
    /// See [`NotDone`]: what puts it asks again.
    pub async fn queue_put(&self, item: QueueItem) -> Result<(), NotDone> {
        let body = PutRequest { item }.write();
        // A later deadline or another priority is another intention under the same ID.
        let key = intention(&["queue_put", &body.to_string()]).ok_or(NotDone::NotSent)?;
        let called = of("StaffQueue.Put", Module::Operations, true);
        let done = self.call(called, Some(&key), &body, CHANGE).await;
        done.map(drop)
    }

    /// Takes an item back whose subject is settled. One that is gone changes nothing.
    ///
    /// # Errors
    /// See [`NotDone`].
    pub async fn queue_withdraw(&self, id: Code) -> Result<(), NotDone> {
        let key = intention(&["queue_withdraw", id.as_str()]).ok_or(NotDone::NotSent)?;
        let body = WithdrawRequest { id }.write();
        let called = of("StaffQueue.Withdraw", Module::Operations, true);
        let done = self.call(called, Some(&key), &body, CHANGE).await;
        done.map(drop)
    }

    /// What keeps the customer at this module.
    ///
    /// # Errors
    /// See [`NotDone`]: nobody knows whether anything is open.
    pub async fn obligations(
        &self,
        to: Module,
        party_id: PartyId,
    ) -> Result<Vec<Obligation>, NotDone> {
        let body = ListObligationsRequest { party_id }.write();
        let called = of("ClosureParticipant.ListObligations", to, false);
        let answer = self.call(called, None, &body, READING).await?;
        read::<ListObligationsResponse>(answer).map(|answer| answer.obligations)
    }

    /// Ends what this module keeps for the customer. A repeat has the same key.
    ///
    /// # Errors
    /// See [`NotDone`]: the module may have ended a part of it.
    pub async fn end_party(
        &self,
        to: Module,
        party_id: PartyId,
        closure_id: CaseId,
        key: &UuidText,
    ) -> Result<(), NotDone> {
        let body = CloseRequest {
            party_id,
            closure_id,
        };
        let called = of("ClosureParticipant.Close", to, true);
        let done = self.call(called, Some(key), &body.write(), CHANGE).await;
        done.map(drop)
    }

    /// What this module has tied to a wallet.
    ///
    /// # Errors
    /// See [`NotDone`]: nobody knows whether the wallet is free.
    pub async fn uses(&self, to: Module, wallet_id: WalletId) -> Result<Vec<Use>, NotDone> {
        let body = ListUsesRequest { wallet_id }.write();
        let called = of("WalletUse.ListUses", to, false);
        let answer = self.call(called, None, &body, READING).await?;
        read::<ListUsesResponse>(answer).map(|answer| answer.uses)
    }
}

/// One that is carried together with others, and its answer once it has one.
type Carried<F> = (Pin<Box<F>>, Option<<F as Future>::Output>);

/// Carries all of it at the same time, so that the slowest decides the time and not the sum.
/// The answers keep the order.
pub async fn together<F: Future>(all: impl IntoIterator<Item = F>) -> Vec<F::Output> {
    let begun = all.into_iter().map(|one| (Box::pin(one), None));
    let mut open: Vec<Carried<F>> = begun.collect();
    poll_fn(|context| {
        let mut ended = true;
        for (one, answer) in &mut open {
            if answer.is_none() {
                match one.as_mut().poll(context) {
                    Poll::Ready(given) => *answer = Some(given),
                    Poll::Pending => ended = false,
                }
            }
        }
        if ended {
            Poll::Ready(())
        } else {
            Poll::Pending
        }
    })
    .await;
    open.into_iter().filter_map(|(_, answer)| answer).collect()
}

#[cfg(test)]
mod tests {
    use core::sync::atomic::{AtomicUsize, Ordering};

    use super::*;

    #[tokio::test]
    async fn what_is_carried_together_keeps_its_order_and_waits_for_nobody_twice() {
        let polled = AtomicUsize::new(0);
        let one = |waits: usize| {
            let (polled, mut left) = (&polled, waits);
            poll_fn(move |context| {
                polled.fetch_add(1, Ordering::Relaxed);
                if left == 0 {
                    return Poll::Ready(waits);
                }
                left -= 1;
                context.waker().wake_by_ref();
                Poll::Pending
            })
        };
        assert_eq!(together([one(3), one(0), one(1)]).await, [3, 0, 1]);
        // Nothing that has answered is asked again.
        assert_eq!(polled.load(Ordering::Relaxed), 4 + 1 + 2);
        let none: [core::future::Ready<u8>; 0] = [];
        assert_eq!(together(none).await, [0; 0]);
    }
}
