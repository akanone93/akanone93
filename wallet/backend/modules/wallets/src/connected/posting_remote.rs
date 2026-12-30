// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Postings, use and release of a hold and the answer about a key in connected mode.

use kit_contract::{Admitted, CommitWith, DbStore, Refusal};
use kit_db::{Context, IdempotencyKey, Tx};
use kit_errors::GeneralError;
use kit_ids::{LedgerAccountId, MovementId, PartyId, WalletId};
use kit_money::{Currency, Money};
use ledger::{LedgerPosting, LedgerPostingLine, LedgerSide};

use super::steps::{Outcome, Step};
use super::transfer::{line, row, run_row};
use super::{ExitInstruction, RemoteChange};
use crate::money::Use;
use crate::native::once::stop;
use crate::native::refusal;
use crate::provider::WalletProvider;
use crate::provider::{
    CaptureHoldRequest, GetPostingRequest, GetPostingResponse, PostRequest, ProviderBalance,
    ProviderLine, ProviderPlace, ProviderPosting, ProviderRelease, ProviderResult,
    ReleaseHoldRequest, ReleaseHoldResponse, confirmed, op,
};
use crate::queries::{HoldMove, KeyBusy, LastBalance, RemoteWallet};
use crate::{Fault, ModalProvider, Place, WalletError};

use super::remote::{ABSENT, Halted, Own, Sides, down, general, halt, unknown};

impl ModalProvider {
    /// The lines of a request as the provider and the own ledger book them.
    pub(super) async fn sides(
        &self,
        ctx: &mut Context,
        lines: &[ProviderLine],
    ) -> Result<Sides, Halted> {
        let (native, service) = (self.native.clone(), self.connected.clone());
        let lines = lines.to_vec();
        self.connected
            .commit(ctx, "lines", move |tx| {
                let (native, service, lines) = (native.clone(), service.clone(), lines.clone());
                Box::pin(async move {
                    let mut sides = Sides {
                        bank: Vec::new(),
                        own: Vec::new(),
                        pays: None,
                        gets: None,
                    };
                    let collecting = service.accounts.collecting_ref.clone();
                    let mut rest: i64 = 0;
                    let mut currency = None;
                    for one in &lines {
                        let account_id = match &one.place {
                            ProviderPlace::Wallet(wallet) => {
                                let found = tx.optional::<RemoteWallet>((row(*wallet),)).await?;
                                let (reference,) = found.ok_or_else(Fault::not_found)?;
                                let slot = if one.side == LedgerSide::Debit {
                                    &mut sides.pays
                                } else {
                                    &mut sides.gets
                                };
                                if slot.is_some() {
                                    return Err(Fault::invalid("lines"));
                                }
                                *slot = Some((*wallet, reference.clone(), one.amount));
                                sides.bank.push(line(&reference, one.side, one.amount));
                                service.accounts.mirror
                            }
                            ProviderPlace::Account(_) => {
                                let units = one.amount.minor_units();
                                let signed = if one.side == LedgerSide::Credit {
                                    Some(units)
                                } else {
                                    units.checked_neg()
                                };
                                rest = signed
                                    .and_then(|s| rest.checked_add(s))
                                    .ok_or_else(|| Fault::invalid("amount"))?;
                                currency = Some(one.amount.currency());
                                account_of(&native, tx, one).await?
                            }
                        };
                        sides.own.push(LedgerPostingLine {
                            account_id,
                            side: one.side,
                            amount: one.amount,
                        });
                    }
                    if let Some(currency) = currency.filter(|_| rest != 0) {
                        let side = if rest > 0 {
                            LedgerSide::Credit
                        } else {
                            LedgerSide::Debit
                        };
                        let units = rest.checked_abs().ok_or_else(|| Fault::invalid("amount"))?;
                        let amount = Money::new(currency, units);
                        sides.bank.push(line(&collecting, side, amount));
                    }
                    Ok(sides)
                })
            })
            .await
            .map_err(halt)
    }

    pub(super) fn instruction(
        &self,
        movement: MovementId,
        step: i32,
        sides: &Sides,
    ) -> Result<ExitInstruction, Halted> {
        let collecting = &self.connected.accounts.collecting_ref;
        let of = |side: &Option<(WalletId, String, Money)>| {
            side.as_ref()
                .map_or_else(|| collecting.clone(), |(_, r, _)| r.clone())
        };
        let amount = sides.gets.as_ref().or(sides.pays.as_ref());
        let (.., amount) =
            amount.ok_or_else(|| general(GeneralError::InvalidRequest { field: "lines" }))?;
        Ok(ExitInstruction {
            movement,
            step,
            from: of(&sides.pays),
            to: of(&sides.gets),
            amount: *amount,
        })
    }

    /// The checks of the wallets of a posting; the payer of a hold was checked with the hold.
    pub(super) async fn check_sides(
        &self,
        ctx: &mut Context,
        sides: &Sides,
        held: bool,
        people: Vec<PartyId>,
    ) -> Result<(), Halted> {
        let paying = sides.pays.as_ref().filter(|_| !held);
        let available = match paying {
            Some((wallet, _, amount)) => Some((self.present(ctx, *wallet).await?.1, *amount)),
            None => None,
        };
        let payer = paying.map(|(wallet, ..)| *wallet);
        let getter = sides.gets.as_ref().map(|(wallet, ..)| *wallet);
        let service = self.connected.clone();
        self.connected
            .commit(ctx, "check", move |tx| {
                let (service, people) = (service.clone(), people.clone());
                Box::pin(async move {
                    let mut uses = Vec::new();
                    if let Some(wallet) = payer {
                        service.wallets.wallet_not_stopped(tx, wallet).await?;
                        uses.push(Use {
                            wallet: row(wallet),
                            out: true,
                            into: false,
                        });
                    }
                    uses.extend(getter.map(|wallet| Use {
                        wallet: row(wallet),
                        out: false,
                        into: true,
                    }));
                    uses.sort_unstable_by_key(|one| *one.wallet.as_bytes());
                    service.wallets.check(tx, &uses, &people, true).await?;
                    if let Some((available, amount)) = available {
                        service.keep_live_minimum(available, amount)?;
                    }
                    Ok(())
                })
            })
            .await
            .map_err(halt)
    }

    /// Sends a posting with its permit, once.
    pub(super) async fn post_at_provider(
        &self,
        own: &mut Own,
        movement: MovementId,
        (no, operation): (i32, &'static str),
        change: &RemoteChange,
        sides: &Sides,
    ) -> Result<(), Halted> {
        let instruction = self.instruction(movement, no, sides)?;
        let step = Step {
            subject: own.key.row(),
            no,
            operation,
            content: change.content(),
        };
        let ctx = &mut own.context;
        let driven = self
            .connected
            .drive(ctx, &step, change, Some(&instruction))
            .await;
        match driven.map_err(halt)? {
            Outcome::Unknown => Err(unknown(movement)),
            Outcome::Denied => Err(general(GeneralError::NotAllowed)),
            Outcome::Refused => {
                let alerted = self.connected.alert(ctx, movement, "posting_refused");
                alerted.await.map_err(halt)?;
                Err(general(GeneralError::ChangedMeanwhile))
            }
            Outcome::Done(None) => Ok(()),
            Outcome::Done(Some(answer)) => {
                let known = [&sides.pays, &sides.gets]
                    .into_iter()
                    .flatten()
                    .map(|(wallet, r, _)| (r.clone(), *wallet))
                    .collect();
                let stored = self
                    .connected
                    .store_posting(ctx, (step.subject, no), answer, known);
                stored.await.map_err(halt)
            }
        }
    }

    /// Mirror journal, use of the hold, events and the posting that the caller reads.
    pub(super) async fn booked<W: CommitWith<DbStore, ProviderPosting>>(
        &self,
        own: Own,
        cause: &'static str,
        (movement, kind): (MovementId, kit_contract::Code),
        sides: Sides,
        hold_used: bool,
        with: &W,
    ) -> Result<ProviderPosting, Halted> {
        let rule = kit_contract::Code::parse(&format!("{kind}:1"))
            .map_err(|_| general(GeneralError::InvalidRequest { field: "type" }))?;
        let posting = LedgerPosting {
            source_key: own.intent.key.clone(),
            movement_id: movement,
            rule,
            kind,
            reverses: None,
            business_date: None,
            value_date: None,
            lines: sides.own.clone(),
            captures: Vec::new(),
        };
        let wallets: Vec<WalletId> = [&sides.pays, &sides.gets]
            .into_iter()
            .flatten()
            .map(|(wallet, ..)| *wallet)
            .collect();
        let service = self.connected.clone();
        self.finish(own, cause, with, move |tx| {
            let (service, posting, wallets) = (service.clone(), posting.clone(), wallets.clone());
            Box::pin(async move {
                let request = ledger::PostRequest { posting };
                let journal = service.wallets.ledger.post(tx, &request).await?;
                if hold_used {
                    tx.optional::<HoldMove>((run_row(movement), "used")).await?;
                }
                let mut balances = Vec::new();
                for wallet_id in wallets {
                    let origin = movement.to_string();
                    service.balance_changed(tx, wallet_id, &origin).await?;
                    let last = tx.optional::<LastBalance>((row(wallet_id),)).await?;
                    let (currency, booked, available, _) = last.ok_or(Fault::Damaged("balance"))?;
                    let currency =
                        Currency::parse(&currency).map_err(|_| Fault::Damaged("currency"))?;
                    balances.push(ProviderBalance {
                        wallet_id,
                        booked: Money::new(currency, booked),
                        available: Money::new(currency, available),
                    });
                }
                Ok(ProviderPosting {
                    posting_id: journal.id,
                    booked_at: journal.posted_at,
                    balances,
                })
            })
        })
        .await
    }

    pub(super) async fn connected_capture<W: CommitWith<DbStore, ProviderPosting>>(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::CaptureHold>,
        request: CaptureHoldRequest,
        with: &W,
    ) -> Result<ProviderPosting, Halted> {
        let mut own = self.own(ctx, admitted, &request).await?;
        let movement = request.movement_id;
        let sides = self.sides(&mut own.context, &request.lines).await?;
        if !own.stored {
            let hold = self.connected.hold(&mut own.context, movement).await;
            let hold = hold.map_err(halt)?;
            let of_hold = request.hold_id.to_bytes() == movement.to_bytes();
            // The provider gives back what is left, so a hold is used whole.
            let whole = sides.pays.as_ref().is_some_and(|(wallet, _, amount)| {
                row(*wallet) == hold.wallet && amount.minor_units() == hold.amount
            });
            if !of_hold || !whole {
                return Err(general(GeneralError::InvalidRequest { field: "lines" }));
            }
            self.check_sides(&mut own.context, &sides, true, Vec::new())
                .await?;
            let change = RemoteChange::Capture {
                hold_ref: hold.reference,
                lines: sides.bank.clone(),
            };
            self.post_at_provider(&mut own, movement, (3, "capture"), &change, &sides)
                .await?;
        }
        let asked = (movement, request.r#type.clone());
        self.booked(own, "wallet.CaptureHold", asked, sides, true, with)
            .await
    }

    pub(super) async fn connected_post<W: CommitWith<DbStore, ProviderPosting>>(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::Post>,
        request: PostRequest,
        with: &W,
    ) -> Result<ProviderPosting, Halted> {
        let mut own = self.own(ctx, admitted, &request).await?;
        let movement = request.movement_id;
        let sides = self.sides(&mut own.context, &request.lines).await?;
        if !own.stored {
            let people = confirmed(admitted);
            self.check_sides(&mut own.context, &sides, false, people)
                .await?;
            let change = RemoteChange::Post {
                lines: sides.bank.clone(),
            };
            self.post_at_provider(&mut own, movement, (20, "post"), &change, &sides)
                .await?;
        }
        let asked = (movement, request.r#type.clone());
        self.booked(own, "wallet.Post", asked, sides, false, with)
            .await
    }

    pub(super) async fn connected_release<W: CommitWith<DbStore, ReleaseHoldResponse>>(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::ReleaseHold>,
        request: ReleaseHoldRequest,
        with: &W,
    ) -> Result<ReleaseHoldResponse, Halted> {
        if request.part != ProviderRelease::All(true) {
            return Err(general(ABSENT));
        }
        let mut own = self.own(ctx, admitted, &request).await?;
        let movement = MovementId::from_bytes(request.hold_id.to_bytes())
            .map_err(|_| general(GeneralError::NotFound))?;
        let hold = self.connected.hold(&mut own.context, movement).await;
        let hold = hold.map_err(halt)?;
        let wallet = WalletId::from_bytes(*hold.wallet.as_bytes())
            .map_err(|_| general(GeneralError::NotFound))?;
        if !own.stored {
            if hold.state != "active" {
                return Err(general(GeneralError::ChangedMeanwhile));
            }
            let change = RemoteChange::Release {
                hold_ref: hold.reference,
            };
            let step = Step {
                subject: own.key.row(),
                no: 2,
                operation: "release",
                content: change.content(),
            };
            let ctx = &mut own.context;
            let driven = self.connected.drive(ctx, &step, &change, None).await;
            match driven.map_err(halt)? {
                Outcome::Unknown => return Err(unknown(movement)),
                Outcome::Refused | Outcome::Denied => {
                    return Err(general(GeneralError::ChangedMeanwhile));
                }
                Outcome::Done(None) => {}
                Outcome::Done(Some(answer)) => {
                    let known = Vec::new();
                    let stored =
                        self.connected
                            .store_posting(ctx, (step.subject, 2), answer, known);
                    stored.await.map_err(halt)?;
                }
            }
            self.connected.balance(ctx, wallet).await.map_err(halt)?;
        }
        self.finish(own, "wallet.ReleaseHold", with, move |tx| {
            Box::pin(async move {
                tx.optional::<HoldMove>((run_row(movement), "released"))
                    .await?;
                let last = tx.optional::<LastBalance>((row(wallet),)).await?;
                let (currency, _, available, _) = last.ok_or(Fault::Damaged("balance"))?;
                let currency =
                    Currency::parse(&currency).map_err(|_| Fault::Damaged("currency"))?;
                Ok(ReleaseHoldResponse {
                    available: Money::new(currency, available),
                })
            })
        })
        .await
    }

    /// A change that may have reached the provider is not said to be unknown to it.
    pub(super) async fn connected_outcome(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::GetPosting>,
        request: GetPostingRequest,
    ) -> Result<GetPostingResponse, Refusal<WalletError>> {
        let key = IdempotencyKey::parse(request.key.as_str())
            .map_err(|_| GeneralError::InvalidRequest { field: "key" })?;
        let answer = self.native.get_posting(ctx, admitted, request).await?;
        if answer.result != ProviderResult::NotKnown(true) {
            return Ok(answer);
        }
        let subject = key.row();
        let busy = self.connected.commit(ctx, "busy", move |tx| {
            Box::pin(async move { Ok(tx.optional::<KeyBusy>((subject,)).await?) })
        });
        match busy.await {
            Ok(Some((0,))) => Ok(answer),
            Ok(_) => Err(Refusal::Passed(down().into())),
            Err(fault) => Err(refusal(stop(fault))),
        }
    }
}

async fn account_of(
    native: &crate::NativeProvider,
    tx: &mut Tx<'_>,
    line: &ProviderLine,
) -> Result<LedgerAccountId, Fault> {
    match native.line(tx, line).await?.place {
        Place::Account(id) => Ok(id),
        Place::Wallet(_) => Err(Fault::invalid("lines")),
    }
}
