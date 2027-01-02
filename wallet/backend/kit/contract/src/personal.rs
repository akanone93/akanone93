// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The part of a module in a copy of a person's data (`CNS-045`, `CNS-047`).

use core::pin::Pin;

use kit_db::Context;
use kit_ids::PartyId;
use serde_json::Value;

/// What a module holds about one person.
pub trait PersonalData: Send + Sync {
    /// The rows of this person alone, as JSON; another person appears only as the person
    /// already sees them. Nothing if the module cannot give all of it: a part that is cut
    /// short is never a part.
    fn personal_part<'a>(
        &'a self,
        context: &'a mut Context,
        party: PartyId,
    ) -> Pin<Box<dyn Future<Output = Option<Value>> + Send + 'a>>;
}

/// The record of the file that holds the part of one request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PartFile {
    /// Its reference in the object store.
    pub reference: String,
    /// The store has confirmed it.
    pub stored: bool,
    /// No file may stand for the request any more.
    pub removed: bool,
}

/// An answer about the record of a part; nothing if it is not confirmed.
pub type PartAnswer<'a, T> = Pin<Box<dyn Future<Output = Option<T>> + Send + 'a>>;

/// The part of a module together with the record of its file.
pub trait PersonalParts: PersonalData {
    /// Writes down the reference of the part of a request, unless one stands there, and gives
    /// what stands. Nothing if the request is another person's.
    fn part_file<'a>(
        &'a self,
        context: &'a mut Context,
        request: &'a str,
        party: PartyId,
        fresh: &'a str,
    ) -> PartAnswer<'a, PartFile>;

    /// The reference of a file of the request that may still stand in the store.
    fn part_standing<'a>(
        &'a self,
        context: &'a mut Context,
        request: &'a str,
    ) -> PartAnswer<'a, Option<String>>;

    /// Records what the store has confirmed: the file is there, or it is gone.
    fn part_marked<'a>(
        &'a self,
        context: &'a mut Context,
        request: &'a str,
        gone: bool,
    ) -> PartAnswer<'a, ()>;

    /// Records that the request has ended, also where no part was asked for yet, so that a
    /// question that comes again stores nothing.
    fn part_closed<'a>(
        &'a self,
        context: &'a mut Context,
        request: &'a str,
        party: PartyId,
    ) -> PartAnswer<'a, ()>;
}

/// The row of a request, named by its identifier.
#[must_use]
pub fn request_row(request: &str) -> Option<kit_db::RowId> {
    let digits: String = request.chars().filter(|c| *c != '-').collect();
    let number = u128::from_str_radix(&digits, 16).ok()?;
    Some(kit_db::RowId::new(number.to_be_bytes()))
}

/// The record of the parts of a module, over its queries `PartReserve`, `PartOf`,
/// `PartStored`, `PartRemoved` and `PartClosed`, which the caller has in scope as `queries`. Every module keeps them in
/// its own table.
#[macro_export]
macro_rules! part_records {
    ($module:ty, $fault:ty, $purpose:literal) => {
        impl $crate::PersonalParts for $module {
            fn part_file<'a>(
                &'a self,
                context: &'a mut ::kit_db::Context,
                request: &'a str,
                party: ::kit_ids::PartyId,
                fresh: &'a str,
            ) -> $crate::PartAnswer<'a, $crate::PartFile> {
                Box::pin(async move {
                    let request = $crate::request_row(request)?;
                    let person = ::kit_db::RowId::new(party.to_bytes());
                    let cause = ::kit_db::Cause::operation($purpose);
                    let found = context
                        .transaction_boxed::<_, $fault, _>(cause, |tx| {
                            let fresh = fresh.to_owned();
                            Box::pin(async move {
                                tx.run::<queries::PartReserve>((request, person, &*fresh))
                                    .await?;
                                Ok(tx.optional::<queries::PartOf>((request,)).await?)
                            })
                        })
                        .await
                        .ok()??;
                    let (whose, reference, stored, removed) = found;
                    (whose == person).then_some($crate::PartFile {
                        reference,
                        stored,
                        removed,
                    })
                })
            }

            fn part_standing<'a>(
                &'a self,
                context: &'a mut ::kit_db::Context,
                request: &'a str,
            ) -> $crate::PartAnswer<'a, Option<String>> {
                Box::pin(async move {
                    let request = $crate::request_row(request)?;
                    let found = context
                        .read_boxed::<_, $fault, _>(|tx| {
                            Box::pin(async move {
                                Ok(tx.optional::<queries::PartOf>((request,)).await?)
                            })
                        })
                        .await
                        .ok()?;
                    Some(found.filter(|row| !row.3).map(|row| row.1))
                })
            }

            fn part_marked<'a>(
                &'a self,
                context: &'a mut ::kit_db::Context,
                request: &'a str,
                gone: bool,
            ) -> $crate::PartAnswer<'a, ()> {
                Box::pin(async move {
                    let request = $crate::request_row(request)?;
                    let cause = ::kit_db::Cause::operation($purpose);
                    context
                        .transaction_boxed::<_, $fault, _>(cause, |tx| {
                            Box::pin(async move {
                                if gone {
                                    tx.run::<queries::PartRemoved>((request,)).await?;
                                } else {
                                    tx.run::<queries::PartStored>((request,)).await?;
                                }
                                Ok(())
                            })
                        })
                        .await
                        .ok()
                })
            }

            fn part_closed<'a>(
                &'a self,
                context: &'a mut ::kit_db::Context,
                request: &'a str,
                party: ::kit_ids::PartyId,
            ) -> $crate::PartAnswer<'a, ()> {
                Box::pin(async move {
                    let request = $crate::request_row(request)?;
                    let person = ::kit_db::RowId::new(party.to_bytes());
                    let cause = ::kit_db::Cause::operation($purpose);
                    context
                        .transaction_boxed::<_, $fault, _>(cause, |tx| {
                            Box::pin(async move {
                                tx.run::<queries::PartClosed>((request, person)).await?;
                                Ok(())
                            })
                        })
                        .await
                        .ok()
                })
            }
        }
    };
}
