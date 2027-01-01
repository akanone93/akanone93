// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Payments by a program of a person (PMT-100 to PMT-106). The person approves one mandate with
//! the key of the program, the largest payment, the largest sum of a period, the last day and
//! the shops. The program signs every payment with its own key, and the engine compares both
//! itself: the module that asks is not believed. The sum and the use of each order are counted
//! in the database under the lock of the mandate.

use aws_lc_rs::signature::{ECDSA_P256_SHA256_FIXED, UnparsedPublicKey};
use kit_contract::ProgramOrder;
use kit_db::{RowId, Tx};
use kit_ids::{Instant, MandateId, MerchantId, PartyId};
use kit_money::Money;

use crate::containers::Confirming;
use crate::content::{Row, Whom, canonical_for, is_name, value};
use crate::debit::Receiving;
use crate::engine::{Engine, Fault, row};
use crate::mandate::{Held, Shape};
use crate::queries::{ProgramOf, PutProgram, PutProgramOrder};
use crate::shop::{PAYMENT, named};
use crate::submit::key_of;
use crate::{
    MovementEndpointKind, MovementError, MovementMandateTerms, MovementProgram,
    MovementProgramOrder, MovementRhythm, QuoteRequest,
};

/// How many shops a mandate names at most.
const SHOPS: usize = 20;

/// The program of a mandate as the person is asked to confirm it.
pub(crate) struct Allowed {
    name: String,
    key: Vec<u8>,
    print: String,
    period: MovementRhythm,
    period_most: Money,
    ask_above: Option<Money>,
    /// Sorted, each once.
    shops: Vec<MerchantId>,
}

/// The name that the person has given the program.
fn name(program: &MovementProgram) -> Result<String, Fault> {
    let name = program.name.reveal_for(&Confirming).as_str();
    let fits = is_name(name) && name.chars().count() <= 60;
    fits.then(|| name.to_owned())
        .ok_or_else(|| Fault::invalid("program.name"))
}

/// Whether this key, an uncompressed point on P-256, has signed exactly these bytes.
fn signed(key: &[u8], statement: &str, signature: &[u8]) -> bool {
    signature.len() == 64
        && UnparsedPublicKey::new(&ECDSA_P256_SHA256_FIXED, key)
            .verify(statement.as_bytes(), signature)
            .is_ok()
}

impl Allowed {
    /// The rows that the person confirms beside the hash over the shops.
    fn rows(&self, shape: &Shape) -> Vec<Row> {
        let last = shape
            .last_day
            .map_or_else(|| "-".to_owned(), |day| day.to_string());
        let schedule = format!("{};-;{last}", self.period.code());
        let mut rows = vec![
            ("purpose", "text", "program".to_owned()),
            ("to_name", "name", self.name.clone()),
            ("approval_key", "code", self.print.clone()),
            ("most", "amount", value(shape.most)),
            ("total", "amount", value(self.period_most)),
            ("schedule", "schedule", schedule),
            ("count", "number", self.shops.len().to_string()),
        ];
        if let Some(above) = self.ask_above {
            rows.push(("amount", "amount", value(above)));
        }
        rows
    }

    /// The content of the mandate with the shops in its hash.
    pub(crate) fn content(
        &self,
        id: MandateId,
        shape: &Shape,
        until: Instant,
        hash: &str,
    ) -> String {
        let whom = Whom {
            party: None,
            hash: Some(hash),
        };
        let rows = self.rows(shape);
        canonical_for(whom, "mandate", &id.to_string(), &rows, &until.to_string())
    }

    /// The shops as the text over which the hash of the content goes.
    pub(crate) fn list(&self) -> String {
        let all: Vec<String> = self.shops.iter().map(ToString::to_string).collect();
        all.join("\n")
    }

    /// The mandate itself stands where another one names its receiver: no wallet has its
    /// number, so nothing else can be paid with it.
    pub(crate) fn receiving(&self, id: MandateId, payer: PartyId) -> Receiving {
        Receiving {
            destination: row(id.to_bytes()),
            party: payer,
            number: String::new(),
            name: self.name.clone(),
            outside: false,
        }
    }
}

impl Engine {
    /// The program of these terms; nothing for the mandate of one receiver.
    ///
    /// # Errors
    /// A field that is missing, is twice there or does not fit to the others.
    pub(crate) fn program_asked(
        terms: &MovementMandateTerms,
        owner: &str,
        company: bool,
    ) -> Result<Option<Allowed>, Fault> {
        let Some(program) = &terms.program else {
            return Ok(None);
        };
        let period = matches!(
            program.period,
            MovementRhythm::Daily | MovementRhythm::Weekly | MovementRhythm::Monthly
        );
        let whole = owner == "payments"
            && !company
            && terms.destination.kind == MovementEndpointKind::Merchant
            && terms.destination.reference.is_none()
            && terms.rhythm == MovementRhythm::Any
            && terms.executions.is_none()
            && terms.last_day.is_some()
            && period;
        if !whole {
            return Err(Fault::invalid("program"));
        }
        let currency = terms.most.currency();
        let most = program.period_most;
        let above = program.ask_above;
        let sums = most.currency() == currency
            && most.minor_units() >= terms.most.minor_units()
            && above.is_none_or(|above| {
                above.currency() == currency
                    && above.minor_units() > 0
                    && above.minor_units() <= terms.most.minor_units()
            });
        if !sums {
            return Err(Fault::invalid("program.periodMost"));
        }
        let mut shops = program.shops.clone();
        shops.sort_unstable();
        shops.dedup();
        if shops.is_empty() || shops.len() > SHOPS || shops.len() != program.shops.len() {
            return Err(Fault::invalid("program.shops"));
        }
        let wrong = || Fault::invalid("program.publicKey");
        let key = program.public_key.bytes();
        let print = proofs::PersonKey::new(&key).map_err(|_| wrong())?;
        let print = proofs::Word::write(&print.thumbprint());
        Ok(Some(Allowed {
            name: name(program)?,
            key,
            print,
            period: program.period,
            period_most: most,
            ask_above: above,
            shops,
        }))
    }

    /// Keeps what the program may do beside its mandate.
    pub(crate) async fn keep_program(
        tx: &mut Tx<'_>,
        id: MandateId,
        program: &Allowed,
    ) -> Result<(), Fault> {
        let shops: Vec<RowId> = program.shops.iter().map(|id| row(id.to_bytes())).collect();
        let kept = tx
            .optional::<PutProgram>((
                row(id.to_bytes()),
                &program.key,
                program.period.code(),
                program.period_most.minor_units(),
                program.ask_above.map(Money::minor_units),
                &shops,
            ))
            .await?;
        match kept {
            Some((true,)) => Ok(()),
            _ => Err(Fault::General(kit_errors::GeneralError::KeyReused)),
        }
    }

    /// Whether the mandate is one of a program. Then the payment is one to a shop of its list,
    /// within its amounts, and signed by the program for exactly this.
    ///
    /// # Errors
    /// `MandateNotValid` for everything that the person has not allowed.
    pub(crate) async fn program_may(
        &self,
        tx: &mut Tx<'_>,
        (id, mandate): (MandateId, &Held),
        request: &QuoteRequest,
    ) -> Result<Option<RowId>, Fault> {
        let order = request
            .mandate
            .as_ref()
            .and_then(|used| used.order.as_ref());
        let refused = || Fault::from(MovementError::MandateNotValid);
        if !mandate.of_program(id) {
            return if order.is_some() {
                Err(refused())
            } else {
                Ok(None)
            };
        }
        let order: &MovementProgramOrder = order.ok_or_else(refused)?;
        let found = tx.optional::<ProgramOf>((row(id.to_bytes()),)).await?;
        let (key, above, shops) = found.ok_or(Fault::Damaged("program"))?;
        if request.movement_type.as_str() != PAYMENT {
            return Err(refused());
        }
        let shop = named(&request.destination)?;
        let amount = request.amount;
        let signed_order = ProgramOrder {
            mandate: id,
            merchant: shop,
            amount,
            order: &order.order_id,
            until: order.until,
        };
        let fits = shops.contains(&row(shop.to_bytes()))
            && above.is_none_or(|above| amount.minor_units() <= above)
            && amount.currency() == mandate.most.currency()
            && amount.minor_units() <= mandate.most.minor_units()
            && signed_order.counts(self.parts.clock.now());
        if !fits {
            return Err(refused());
        }
        let signature = order.signature.bytes();
        if !signed(&key, &signed_order.statement(), &signature) {
            return Err(refused());
        }
        key_of(Some(&order.order_id))
            .map(Some)
            .map_err(|_| refused())
    }

    /// Ties the order of the program to the quote that was made for it.
    pub(crate) async fn keep_order(
        tx: &mut Tx<'_>,
        quote: RowId,
        mandate: MandateId,
        order: RowId,
    ) -> Result<(), Fault> {
        tx.optional::<PutProgramOrder>((quote, row(mandate.to_bytes()), order))
            .await?;
        Ok(())
    }
}
