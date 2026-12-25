// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What invoices, collections and statements share: the accounts that a right covers, the
//! payment reference, the secret of a link and the sums of lines.

use core::num::NonZeroU128;

use kit_contract::{Admitted, Declared, Token};
use kit_db::{Context, Tx};
use kit_money::{Currency, Money};
use serde_json::Value;

use crate::access::{Acting, Member, Touches, names_of};
use crate::module::acting;
use crate::{BusinessError, BusinessInvoiceLine, BusinessModule, Fault, Secrets};

const DIGITS: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";

/// Those accounts of the company that the right of the person covers.
pub(crate) fn covered(member: &Member, names: &[&str], changes: bool) -> Vec<String> {
    member
        .wallets
        .iter()
        .filter(|wallet| {
            let touches = Touches {
                wallet: Some(wallet),
                amount: None,
            };
            member.may(names, changes, touches)
        })
        .cloned()
        .collect()
}

/// Multiplies by the generator of the field of 32 elements (x^5 + x^2 + 1).
fn doubled(value: u8) -> u8 {
    let shifted = value << 1;
    if shifted & 32 == 0 {
        shifted
    } else {
        shifted ^ 0b10_0101
    }
}

/// The sum of the values with weight 1 for the last, doubling towards the first.
fn weighted(values: impl Iterator<Item = u8>) -> u8 {
    values.fold(0, |sum, value| doubled(sum) ^ value)
}

/// Eleven random characters and the check character, which finds one wrong character and any
/// swap of two.
pub(crate) fn reference_from(bytes: [u8; 11]) -> String {
    let values = bytes.map(|byte| byte & 31);
    let check = doubled(weighted(values.into_iter()));
    values
        .into_iter()
        .chain([check])
        .filter_map(|value| DIGITS.get(usize::from(value)))
        .map(|digit| char::from(*digit))
        .collect()
}

pub(crate) fn hex(bytes: &[u8]) -> String {
    let halves = bytes.iter().flat_map(|byte| [byte >> 4, byte & 15]);
    halves
        .filter_map(|half| char::from_digit(u32::from(half), 16))
        .collect()
}

/// The secret of a link and the hash of it that is stored. It follows from a key that the
/// database never sees and from who asked for what, so a repeat gives the same link.
pub(crate) fn link_of(keys: &Secrets, scope: &str) -> Result<(Token, [u8; 32]), Fault> {
    let secret = hex(&keys.hash("business.invoiceLink", &[scope.as_bytes()]));
    let token = Token::parse(&secret).map_err(|_| Fault::Damaged("link"))?;
    Ok((token, link_hash(keys, &secret)))
}

pub(crate) fn link_hash(keys: &Secrets, token: &str) -> [u8; 32] {
    keys.hash("business.invoiceHash", &[token.as_bytes()])
}

/// Net, tax and gross of the lines in one currency; each line is rounded by itself.
pub(crate) fn totals(
    currency: Currency,
    lines: &[BusinessInvoiceLine],
) -> Result<(i64, i64, i64), Fault> {
    let invalid = || Fault::invalid("lines");
    let thousand = NonZeroU128::new(1000).ok_or_else(invalid)?;
    let mut net = Money::new(currency, 0);
    let mut tax = Money::new(currency, 0);
    for line in lines {
        let price = line.unit_price;
        let fits = price.currency() == currency && price.minor_units() > 0;
        if !fits || line.quantity_milli == 0 || line.tax.parts() < 0 {
            return Err(invalid());
        }
        let product = i128::from(price.minor_units()).checked_mul(line.quantity_milli.into());
        let value = Money::from_fraction(currency, product.ok_or_else(invalid)?, thousand);
        let value = value.map_err(|_| invalid())?;
        let share = value.percentage(line.tax).map_err(|_| invalid())?;
        net = net.checked_add(value).map_err(|_| invalid())?;
        tax = tax.checked_add(share).map_err(|_| invalid())?;
    }
    let gross = net.checked_add(tax).map_err(|_| invalid())?;
    if lines.is_empty() || gross.minor_units() <= 0 {
        return Err(invalid());
    }
    Ok((net.minor_units(), tax.minor_units(), gross.minor_units()))
}

pub(crate) fn json_of(text: &str) -> Result<Value, Fault> {
    serde_json::from_str(text).map_err(|_| Fault::Damaged("answer"))
}

pub(crate) fn number_of(value: &Value, key: &str) -> Result<i64, Fault> {
    value
        .get(key)
        .and_then(Value::as_i64)
        .ok_or(Fault::Damaged("number"))
}

impl BusinessModule {
    pub(crate) fn keys(&self) -> Result<&Secrets, Fault> {
        self.keys.as_deref().ok_or(Fault::unavailable())
    }

    pub(crate) fn random_reference(&self) -> String {
        let mut bytes = [0_u8; 11];
        self.random.fill(&mut bytes);
        reference_from(bytes)
    }

    /// A reader: who it is, and the accounts that the right covers.
    pub(crate) async fn reader<O: Declared>(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<O>,
    ) -> Result<(Member, Vec<String>), Fault> {
        let names = names_of::<O>();
        let member = self.require(ctx, acting(admitted)?, &names).await?;
        let wallets = covered(&member, &names, false);
        Ok((member, wallets))
    }

    /// A writer before it looks at an object: the right by name and the accounts it covers.
    pub(crate) async fn writer(
        &self,
        tx: &mut Tx<'_>,
        who: Acting,
        names: &[&str],
    ) -> Result<(Member, Vec<String>), Fault> {
        let member = self.require_in(tx, who, names, Touches::default()).await?;
        let wallets = covered(&member, names, true);
        if wallets.is_empty() {
            return Err(BusinessError::RightMissing.into());
        }
        Ok((member, wallets))
    }

    /// The account and the amount of what is touched, against scope and ceiling.
    pub(crate) async fn touching(
        &self,
        tx: &mut Tx<'_>,
        who: Acting,
        names: &[&str],
        wallet: &str,
        amount: Money,
    ) -> Result<(), Fault> {
        let touches = Touches {
            wallet: Some(wallet),
            amount: Some(amount),
        };
        self.require_in(tx, who, names, touches).await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::reference_from;

    // Verifies: BUS-073.
    #[test]
    fn a_reference_has_twelve_characters_and_finds_a_swap() {
        let first = reference_from([1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11]);
        assert_eq!(first.len(), 12);
        let other = reference_from([2, 1, 3, 4, 5, 6, 7, 8, 9, 10, 11]);
        assert_ne!(first.get(11..), other.get(11..));
    }
}
