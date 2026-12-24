// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Events: written in the transaction of the change they are about, delivered at least once and
//! in order for each subject, and handled once.
//!
//! The defining module declares who gets which type ([`Published`]) and writes with [`write`]:
//!
//! ```text
//! kit_events::write(tx, journal.id(), &LedgerEvent::JournalPosted(journal.news())).await?;
//! ```
//!
//! Its part runs [`Dispatcher::deliver_next`] in several tasks. A receiver turns an envelope
//! into [`News`] with [`Sender::accept`] and changes its own data inside [`receive`].
//!
//! News is no order: it cannot take the place of an approval, so nothing that moves money can
//! be called with it. The receiver reads the fact from its owner first.
//!
//! ```compile_fail,E0308
//! // Verifies: ARC-077.
//! struct Approved<C>(C);
//! fn pay(_: Approved<kit_events::News>) {}
//! fn wrong(news: kit_events::News) {
//!     pay(news);
//! }
//! ```

mod deliver;
mod envelope;
mod failed;
mod publish;
mod queries;
mod receive;
mod settings;

pub use deliver::{Delivering, Delivery, Dispatcher, Subscriber, Undelivered};
pub use envelope::{Envelope, NotAnEnvelope};
pub use failed::{After, FailedDelivery, failed, repeat, repeat_all};
pub use publish::{Published, Subscription, Written, check_subscriptions, write};
pub use queries::shared_checks;
pub use receive::{Definer, Handled, News, NotAccepted, Sender, receive};
#[doc(no_inline)]
pub use serde_json::Value;
pub use settings::Settings;
