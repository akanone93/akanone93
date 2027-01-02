// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Payments to merchants and their refunds (movement.md §15.4, MOV-044).

use std::sync::Arc;

use kit_contract::EntityRef;
use kit_db::{DbError, RowId, Tx, Work};
use kit_flow::{Boundary, Moment};
use kit_ids::{MerchantId, MovementId, PartyId, WalletId};
use kit_money::Money;
use ledger::LedgerSide;

use crate::engine::{Engine, Receiver};
use crate::queries::{ChargesLeft, PutShop, RefundBack, RefundRoom, Refunded, ReversalState};
use crate::queries::{MerchantWallet, UnsettledOf};
use crate::quote::Priced;
use crate::stored::{Stored, load};
use crate::taxes::{Taxes, cut, tax_lines, taxes};
use crate::{
    Fault, MovementEndpoint, MovementEndpointKind, MovementError, MovementRelation, MovementState,
    QuoteRequest,
};
use kit_db::{Cause, Context};
use wallets::provider::{ProviderAccount, ProviderLine, ProviderPlace};

/// The type of a payment to a merchant.
pub(crate) const PAYMENT: &str = "merchant_payment";

/// The type of money given back by a merchant.
pub(crate) const REFUND: &str = "refund";

/// The account of a merchant that counts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MerchantAccount {
    /// The merchant wallet, `2200`.
    Wallet,
    /// The unsettled money, `2210`.
    Unsettled,
}

impl MerchantAccount {
    fn code(self) -> &'static str {
        match self {
            Self::Wallet => "2200",
            Self::Unsettled => "2210",
        }
    }
}

/// What `merchants` answers about one merchant.
#[derive(Clone, Copy, Debug)]
pub struct Merchant {
    /// The merchant that was asked about.
    pub merchant: MerchantId,
    /// Who the merchant is.
    pub party: PartyId,
    /// Whether the merchant takes and refunds payments now.
    pub active: bool,
    /// The account that counts.
    pub account: MerchantAccount,
    /// The wallet of the merchant.
    pub wallet: WalletId,
}

/// The merchants of `merchants`. No answer is no.
pub trait Merchants: Send + Sync {
    /// Who the merchant is; nothing for one that is not known.
    fn merchant<'t>(
        &'t self,
        tx: &'t mut Tx<'_>,
        merchant: MerchantId,
    ) -> Work<'t, Option<Merchant>, DbError>;
}

/// The merchant side of a stored movement.
#[derive(Clone, Debug)]
pub(crate) struct Shop {
    pub(crate) merchant: MerchantId,
    pub(crate) account: MerchantAccount,
}

impl Shop {
    pub(crate) fn read(merchant: RowId, account: &str) -> Result<Self, Fault> {
        let merchant =
            MerchantId::from_bytes(*merchant.as_bytes()).map_err(|_| Fault::Damaged("merchant"))?;
        let account = match account {
            "2200" => MerchantAccount::Wallet,
            "2210" => MerchantAccount::Unsettled,
            _ => return Err(Fault::Damaged("account")),
        };
        Ok(Self { merchant, account })
    }
}

/// The merchant side of a quote.
pub(crate) struct ShopTerms {
    shop: Shop,
    /// Of a refund: the payment, and the last instant of refunds.
    refund: Option<(Box<Stored>, i64)>,
    /// The fee and the tax that a refund gives back, and the tax that went back before it.
    pub(crate) back: (i64, i64, i64),
}

impl ShopTerms {
    /// Whether the money of a refund comes from the unsettled account, not from the wallet.
    pub(crate) fn refunds(&self) -> Option<MerchantId> {
        self.refund.is_some().then_some(self.shop.merchant)
    }

    /// The merchant pays the charges of a payment, and a refund has none (§15.4). The payer of a
    /// refunded payment gets the charges back on top of the amount.
    pub(crate) fn agree(&self, priced: &mut Priced, asked: Money) -> Result<(), Fault> {
        let sums = &priced.sums;
        let charged = sums.fee.minor_units() != 0 || sums.tax.minor_units() != 0;
        if priced.price.source_pays != asked || (self.refund.is_some() && charged) {
            return Err(MovementError::TypeNotAvailable.into());
        }
        let (fee, tax, _) = self.back;
        let back = Money::new(asked.currency(), fee.saturating_add(tax));
        priced.price.receiver_gets = priced.price.receiver_gets.checked_add(back)?;
        Ok(())
    }

    /// A refund is shown as going to the origin, never to the number of the payer.
    pub(crate) fn show(&self, to: &mut Receiver) {
        if let Some((original, _)) = &self.refund {
            to.account = original.movement.reference.to_string();
        }
    }
}

/// The merchant that an endpoint names, without any other field.
pub(crate) fn named(endpoint: &MovementEndpoint) -> Result<MerchantId, Fault> {
    let reference: Option<&EntityRef> = endpoint.reference.as_ref();
    let plain = endpoint.kind == MovementEndpointKind::Merchant
        && endpoint.account_id.is_none()
        && endpoint.account_code.is_none();
    reference
        .filter(|_| plain)
        .and_then(|reference| MerchantId::parse(&reference.to_string()).ok())
        .ok_or_else(|| MovementError::DestinationNotUsable.into())
}

impl Engine {
    /// What the unsettled account of the merchant holds now.
    pub(crate) async fn unsettled(
        tx: &mut Tx<'_>,
        merchant: MerchantId,
        like: Money,
    ) -> Result<Money, Fault> {
        let owner = merchant.to_string();
        let found = tx
            .optional::<UnsettledOf>((owner.as_str(), like.currency().code()))
            .await?;
        let (units,) = found.ok_or(Fault::Damaged("balance"))?;
        Ok(Money::new(like.currency(), units))
    }

    /// What a refund takes from the unsettled account; nothing for any other movement.
    pub(crate) async fn unsettled_drawn(
        &self,
        ctx: &mut Context,
        stored: &Stored,
    ) -> Result<i64, Fault> {
        let shop = stored.shop.as_ref();
        let Some(merchant) = shop
            .filter(|_| stored.movement.movement_type.as_str() == REFUND)
            .map(|shop| shop.merchant)
        else {
            return Ok(0);
        };
        let amount = stored.movement.amount;
        let cause = Cause::operation("movement.Submit");
        self.boundaries.step_boundary(Boundary::new(
            "movement.Submit",
            "unsettled_drawn",
            Moment::BeforeChange,
        ));
        let held =
            ctx.transaction_boxed(cause, |tx| Box::pin(Self::unsettled(tx, merchant, amount)));
        Ok(held.await?.minor_units())
    }

    /// The same engine that can take payments for merchants and refund them.
    #[must_use]
    pub fn with_merchants(mut self, merchants: Arc<dyn Merchants>) -> Self {
        self.merchants = Some(merchants);
        self
    }

    /// The answer of the port, only if it is of this merchant, active, and its wallet is the
    /// merchant's own.
    async fn merchant_now(
        &self,
        tx: &mut Tx<'_>,
        id: MerchantId,
    ) -> Result<Option<Merchant>, Fault> {
        let Some(port) = &self.merchants else {
            return Ok(None);
        };
        let answer = port.merchant(tx, id).await?;
        let Some(found) = answer.filter(|found| found.merchant == id && found.active) else {
            return Ok(None);
        };
        let kind = tx
            .optional::<MerchantWallet>((crate::engine::row(found.wallet.to_bytes()),))
            .await?;
        if kind != Some((true,)) {
            return Ok(None);
        }
        let wallet = self.parts.directory.wallet(tx, found.wallet).await?;
        Ok(wallet
            .filter(|wallet| wallet.owner == found.party)
            .map(|_| found))
    }

    /// Who is paid, and by which account. A refund names no destination: it goes to the origin.
    pub(crate) async fn shop_terms(
        &self,
        tx: &mut Tx<'_>,
        party: PartyId,
        source: WalletId,
        request: &QuoteRequest,
    ) -> Result<(WalletId, ShopTerms), Fault> {
        if request.movement_type.as_str() == PAYMENT {
            let id = named(&request.destination)?;
            let merchant = self.merchant_now(tx, id).await?;
            let merchant = merchant.ok_or(MovementError::DestinationNotUsable)?;
            let shop = Shop {
                merchant: id,
                account: merchant.account,
            };
            return Ok((
                merchant.wallet,
                ShopTerms {
                    shop,
                    refund: None,
                    back: (0, 0, 0),
                },
            ));
        }
        self.refund_terms(tx, party, source, request).await
    }

    async fn refund_terms(
        &self,
        tx: &mut Tx<'_>,
        party: PartyId,
        source: WalletId,
        request: &QuoteRequest,
    ) -> Result<(WalletId, ShopTerms), Fault> {
        let destination = &request.destination;
        if request.relation != Some(MovementRelation::Refunds)
            || destination.kind != MovementEndpointKind::Wallet
            || destination.reference.is_some()
        {
            return Err(MovementError::DestinationNotUsable.into());
        }
        // Unknown, unfinished and another merchant's payment are all answered the same way.
        let parent = request
            .parent_id
            .ok_or(MovementError::DestinationNotUsable)?;
        let original = load(tx, parent).await?.filter(|original| {
            original.movement.movement_type.as_str() == PAYMENT
                && original.movement.state == MovementState::Completed
                && original.destination_party == party
                && original.movement.amount.currency() == request.amount.currency()
        });
        let original = original.ok_or(MovementError::DestinationNotUsable)?;
        let paid = original.shop.as_ref().ok_or(Fault::Damaged("merchant"))?;
        let merchant = self.merchant_now(tx, paid.merchant).await?;
        let merchant = merchant
            .filter(|merchant| merchant.party == party && merchant.wallet == source)
            .ok_or(MovementError::SourceNotUsable)?;
        let until = self
            .parts
            .configuration
            .refund_period_ms(request.amount.currency())
            .zip(original.movement.final_at)
            .map(|(period, paid_at)| paid_at.unix_millis().saturating_add(period))
            .filter(|until| *until > self.now())
            .ok_or(MovementError::TypeNotAvailable)?;
        let largest = refund_room(tx, parent, request.amount).await?;
        if largest.checked_cmp(request.amount)?.is_lt() {
            return Err(MovementError::RefundExceedsPayment { largest }.into());
        }
        let shop = Shop {
            merchant: paid.merchant,
            account: merchant.account,
        };
        let back = refund_back(tx, &original, largest, request.amount).await?;
        let payer = original.source;
        let refund = Some((Box::new(original), until));
        Ok((payer, ShopTerms { shop, refund, back }))
    }

    pub(crate) async fn keep_shop(
        tx: &mut Tx<'_>,
        quote: RowId,
        terms: &ShopTerms,
    ) -> Result<(), Fault> {
        let merchant = crate::engine::row(terms.shop.merchant.to_bytes());
        let (original, until) = match &terms.refund {
            Some((original, until)) => (
                Some(crate::engine::row(original.movement.movement_id.to_bytes())),
                Some(*until),
            ),
            None => (None, None),
        };
        let account = terms.shop.account.code();
        let back = [terms.back.0, terms.back.1, terms.back.2];
        let refund = (original, until);
        tx.optional::<PutShop>((quote, merchant, account, refund.0, refund.1, &back))
            .await?;
        Ok(())
    }

    /// What the quote of a refund gives back; nothing for any other movement.
    pub(crate) async fn refund_charges(
        &self,
        ctx: &mut Context,
        stored: &Stored,
    ) -> Result<(i64, Taxes), Fault> {
        if stored.movement.movement_type.as_str() != REFUND {
            return Ok((0, Taxes::new()));
        }
        let quote = stored.movement.quote_id.ok_or(Fault::Damaged("quote"))?;
        let id = crate::engine::row(quote.to_bytes());
        let cause = Cause::operation("movement.Submit");
        self.boundaries.step_boundary(Boundary::new(
            "movement.Submit",
            "refund_charges",
            Moment::BeforeChange,
        ));
        let found = ctx.transaction_boxed(cause, |tx| {
            Box::pin(async move { Ok::<_, Fault>(tx.optional::<RefundBack>((id,)).await?) })
        });
        let (fee, tax, first, codes, amounts) = found.await?.ok_or(Fault::Damaged("refund"))?;
        let last = first.checked_add(tax).ok_or(Fault::Damaged("tax"))?;
        Ok((fee, cut(&taxes(&codes, &amounts)?, first, last)?))
    }

    /// Before the booking: the merchant is still active, with the same account and the same
    /// wallet. Shows a refund as going to the origin.
    pub(crate) async fn still_shop(
        &self,
        tx: &mut Tx<'_>,
        stored: &Stored,
        to: &mut Receiver,
    ) -> Result<(), Fault> {
        let Some(shop) = &stored.shop else {
            return Ok(());
        };
        let refund = stored.movement.movement_type.as_str() == REFUND;
        let (party, wallet) = if refund {
            (stored.party, stored.source)
        } else {
            let wallet = crate::stored::wallet(stored.destination)?;
            (stored.destination_party, wallet)
        };
        let now = self.merchant_now(tx, shop.merchant).await?;
        now.filter(|now| now.account == shop.account)
            .filter(|now| now.party == party && now.wallet == wallet)
            .ok_or(MovementError::DestinationNotUsable)?;
        if refund {
            let quote = stored.movement.quote_id.ok_or(Fault::Damaged("quote"))?;
            let query = crate::engine::row(quote.to_bytes());
            let found = tx.optional::<Refunded>((query,)).await?;
            let (original,) = found.ok_or(Fault::Damaged("refund"))?;
            let original = MovementId::from_bytes(*original.as_bytes())
                .map_err(|_| Fault::Damaged("movement"))?;
            let original = load(tx, original).await?;
            let original = original.ok_or(Fault::Damaged("movement"))?;
            to.account = original.movement.reference.to_string();
        }
        Ok(())
    }

    /// The refusal of the sum row for a quote that was just refused by the database.
    pub(crate) async fn refund_refused(
        tx: &mut Tx<'_>,
        quote: RowId,
    ) -> Result<MovementError, Fault> {
        let found = tx.optional::<Refunded>((quote,)).await?;
        let (original,) = found.ok_or(Fault::Damaged("refund"))?;
        let original =
            MovementId::from_bytes(*original.as_bytes()).map_err(|_| Fault::Damaged("movement"))?;
        let paid = load(tx, original)
            .await?
            .ok_or(Fault::Damaged("movement"))?;
        let largest = refund_room(tx, original, paid.movement.amount).await?;
        Ok(MovementError::RefundExceedsPayment { largest })
    }
}

/// A refund takes the unsettled money first and the merchant wallet for the rest, in one
/// journal (§15.4).
pub(crate) fn split_refund(
    stored: &Stored,
    unsettled: i64,
    lines: &mut Vec<ProviderLine>,
) -> Result<(), Fault> {
    let Some(shop) = stored.shop.as_ref().filter(|_| unsettled > 0) else {
        return Ok(());
    };
    let amount = stored.movement.amount;
    let first = Money::new(amount.currency(), unsettled.min(amount.minor_units()));
    let rest = amount.checked_sub(first)?;
    let from = ProviderPlace::Wallet(stored.source);
    let at = lines
        .iter()
        .position(|line| line.place == from)
        .ok_or(Fault::Damaged("refund"))?;
    let owner = EntityRef::parse(&shop.merchant.to_string()).map_err(|_| Fault::Damaged("id"))?;
    let account = ProviderPlace::Account(ProviderAccount {
        account_code: crate::quote::code("2210")?,
        owner_ref: Some(owner),
    });
    let line = lines.get_mut(at).ok_or(Fault::Damaged("refund"))?;
    let side = line.side;
    if rest.minor_units() == 0 {
        line.place = account;
    } else {
        line.amount = rest;
        lines.insert(
            at,
            ProviderLine {
                place: account,
                side,
                amount: first,
            },
        );
    }
    Ok(())
}

/// The fee and the tax that go back with `amount`, as the fee rule of the quote of the payment
/// says (`MOV-044`), and no more than has not gone back yet.
#[expect(clippy::similar_names, reason = "the fee and the tax of one charge")]
async fn refund_back(
    tx: &mut Tx<'_>,
    original: &Stored,
    room: Money,
    amount: Money,
) -> Result<(i64, i64, i64), Fault> {
    let charged = original.fee.minor_units() != 0 || original.tax.minor_units() != 0;
    if !charged || amount.minor_units() <= 0 {
        return Ok((0, 0, 0));
    }
    let id = crate::engine::row(original.movement.movement_id.to_bytes());
    let state = tx.optional::<ReversalState>((id,)).await?;
    let (_, _, rule) = state.ok_or(Fault::Damaged("movement"))?;
    let left = tx.optional::<ChargesLeft>((id,)).await?;
    let (open_fee, open_tax) = left.ok_or(Fault::Damaged("movement"))?;
    let got = original.movement.received;
    let before = got.checked_sub(room)?.minor_units();
    let charges = (original.fee, original.tax);
    let (back_fee, back_tax) =
        crate::reversal::charges_back(&rule, charges, got, (before, amount))?;
    let gone = original.tax.minor_units().checked_sub(open_tax);
    Ok((
        back_fee.minor_units().min(open_fee.max(0)),
        back_tax.minor_units().min(open_tax.max(0)),
        gone.ok_or(Fault::Damaged("tax"))?,
    ))
}

/// The charge accounts give back what the quote of a refund names, and the payer gets it on
/// top of the amount.
pub(crate) fn give_charges_back(
    stored: &Stored,
    (fee, taxes): &(i64, Taxes),
    lines: &mut Vec<ProviderLine>,
) -> Result<(), Fault> {
    let currency = stored.movement.amount.currency();
    let zero = Money::new(currency, 0);
    let mut tax = zero;
    for units in taxes.values() {
        tax = tax.checked_add(Money::new(currency, *units))?;
    }
    let fee = Money::new(currency, *fee);
    let back = fee.checked_add(tax)?;
    if back.minor_units() == 0 {
        return Ok(());
    }
    let payer = lines
        .iter_mut()
        .find(|line| line.side == LedgerSide::Credit)
        .ok_or(Fault::Damaged("refund"))?;
    payer.amount = payer.amount.checked_add(back)?;
    if fee.checked_cmp(zero)?.is_gt() {
        lines.push(ProviderLine {
            place: ProviderPlace::Account(ProviderAccount {
                account_code: crate::quote::code("4000")?,
                owner_ref: None,
            }),
            side: LedgerSide::Debit,
            amount: fee,
        });
    }
    lines.extend(tax_lines(taxes, tax, LedgerSide::Debit)?);
    Ok(())
}

/// What can still be refunded of a payment.
async fn refund_room(tx: &mut Tx<'_>, original: MovementId, like: Money) -> Result<Money, Fault> {
    let id = crate::engine::row(original.to_bytes());
    let found = tx.optional::<RefundRoom>((id,)).await?;
    let (room,) = found.ok_or(Fault::Damaged("refund"))?;
    Ok(Money::new(like.currency(), room))
}
