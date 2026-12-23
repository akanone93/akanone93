// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Amounts, percentages, rates and splitting.
//!
//! Every calculation is checked: it refuses to overflow and to mix currencies, and it returns a
//! [`MoneyError`]. There are no operators, because an operator could not refuse:
//!
//! ```
//! // Verifies: ARC-050.
//! use kit_money::{Currency, Money};
//! let birr = Currency::parse("ETB")?;
//! let sum = Money::new(birr, 150).checked_add(Money::new(birr, 50))?;
//! assert_eq!(sum.minor_units(), 200);
//! # Ok::<(), kit_money::MoneyError>(())
//! ```
//!
//! ```compile_fail
//! // Verifies: ARC-050.
//! use kit_money::{Currency, Money};
//! let birr = Currency::parse("ETB")?;
//! let sum = Money::new(birr, 150) + Money::new(birr, 50);
//! # Ok::<(), kit_money::MoneyError>(())
//! ```
//!
//! An amount has no order without its currency, so `<` does not compile. `checked_cmp` does:
//!
//! ```compile_fail
//! // Verifies: ARC-050.
//! use kit_money::{Currency, Money};
//! let birr = Currency::parse("ETB")?;
//! let less = Money::new(birr, 150) < Money::new(birr, 50);
//! # Ok::<(), kit_money::MoneyError>(())
//! ```
//!
//! A function that moves money asks for an amount above zero. One that was not checked does not
//! compile there:
//!
//! ```
//! // Verifies: ARC-050.
//! use kit_money::{Currency, Money, PositiveMoney};
//! fn transfer(amount: PositiveMoney) {}
//! let birr = Currency::parse("ETB")?;
//! transfer(Money::new(birr, 150).require_positive()?);
//! # Ok::<(), kit_money::MoneyError>(())
//! ```
//!
//! ```compile_fail,E0308
//! // Verifies: ARC-050.
//! use kit_money::{Currency, Money, PositiveMoney};
//! fn transfer(amount: PositiveMoney) {}
//! let birr = Currency::parse("ETB")?;
//! transfer(Money::new(birr, -150));
//! # Ok::<(), kit_money::MoneyError>(())
//! ```
//!
//! A floating-point number never becomes an amount or a percentage:
//!
//! ```compile_fail
//! // Verifies: ARC-050.
//! use kit_money::{Currency, Money};
//! let birr = Currency::parse("ETB")?;
//! let amount = Money::new(birr, 1.5);
//! # Ok::<(), kit_money::MoneyError>(())
//! ```
//!
//! ```compile_fail
//! // Verifies: ARC-050.
//! let percentage = kit_money::Ppm::new(1.5)?;
//! # Ok::<(), kit_money::MoneyError>(())
//! ```

mod currency;
mod decimal;
mod error;
mod iso4217;
mod money;
mod positive;
mod ppm;
mod rate;
mod rounding;
mod split;

pub use currency::Currency;
pub use error::MoneyError;
pub use money::Money;
pub use positive::PositiveMoney;
pub use ppm::Ppm;
pub use rate::Rate;
