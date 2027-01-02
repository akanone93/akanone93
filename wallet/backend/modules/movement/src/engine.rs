// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The engine, what it is made of and how it fails.

use std::sync::Arc;

use kit_contract::{Caller, Channel, Declared, Module};
use kit_db::{DbError, RowId};
use kit_errors::codes::settlement::Settlement;
use kit_errors::{Class, GeneralError, ModuleError, Retry, Statement};
use kit_ids::{
    BusinessZone, CellId, Clock, ClosingTime, DeviceId, OutsideAccountId, PartyId, Random,
    SessionId, WalletId,
};
use kit_money::{Money, MoneyError};
use pricing_limits::{PricingFault, PricingLimits};
use wallets::{NativeProvider, WalletKind, Wallets};

use crate::counter::Counter;
use crate::ports::{Configuration, Directory, MandateGuard, PinCheck, Screening, WalletFacts};
use crate::{MovementEndpoint, MovementEndpointKind, MovementError};

/// The refusal of `settlement` for a counterparty whose position has reached its cap.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
#[error("the counterparty is cut off")]
pub struct CutOff;

impl ModuleError for CutOff {
    type Code = Settlement;

    fn statement(&self) -> Statement<Settlement> {
        Statement {
            code: Settlement::COUNTERPARTY_CUT_OFF,
            class: Class::FailedPrecondition,
            retry: Retry::No,
            next_step: None,
        }
    }
}

/// Why the engine did not do what was asked.
#[derive(Debug, thiserror::Error)]
pub enum Fault {
    /// The engine refuses.
    #[error("{0}")]
    Refused(#[from] MovementError),
    /// The request is refused with a general code.
    #[error("{0}")]
    General(GeneralError),
    /// A wallet or the ledger behind it refuses or fails.
    #[error("{0}")]
    Wallet(#[from] wallets::Fault),
    /// Fees or limits refuse or fail.
    #[error("{0}")]
    Pricing(#[from] PricingFault),
    /// The PIN service refuses or does not answer.
    #[error("the PIN was not accepted")]
    Pin(Box<kit_contract::Refused>),
    /// The provider of balances did not carry out the booking.
    #[error("the booking was not carried out")]
    Booking(Box<kit_contract::Refused>),
    /// Nobody knows whether the booking was carried out; a repeat under its key finds out.
    #[error("the outcome of the booking is not known")]
    Unresolved,
    /// A confirmer of the movement has ended, with the code of `identity` for it (`IDN-054`).
    #[error("a confirmer of the movement has ended")]
    Ended(kit_errors::Code),
    /// Every counterparty that could carry it has reached its cap (`STL-041`).
    #[error("{0}")]
    CutOff(#[from] CutOff),
    /// Nobody can say what has ended; the movement waits.
    #[error("it is not known what has ended")]
    EndsUnknown,
    /// The database did not do the work.
    #[error("the database did not do the work")]
    Database(#[from] DbError),
    /// The movement may be stored; nobody knows yet how it ends.
    #[error("the outcome of a movement is not known")]
    Unsettled(kit_ids::MovementId, #[source] Box<Fault>),
    /// A stored value does not have the form that this program writes.
    #[error("the stored value {0} does not have its form")]
    Damaged(&'static str),
    /// The test build stopped the program here.
    #[cfg(feature = "crash")]
    #[error("stopped by the test")]
    Stopped,
}

impl Fault {
    pub(crate) const fn invalid(field: &'static str) -> Self {
        Self::General(GeneralError::InvalidRequest { field })
    }
}

impl From<MoneyError> for Fault {
    fn from(error: MoneyError) -> Self {
        Self::Pricing(error.into())
    }
}

/// The parts from which an engine is made.
#[derive(Clone)]
pub struct Parts {
    /// Wallets, as far as the engine reads them.
    pub wallets: Wallets,
    /// The provider of balances, the only way on which the engine moves money.
    pub provider: NativeProvider,
    /// The cell in which the engine runs.
    pub cell: CellId,
    /// The time zone of the institution, for the business date of a movement.
    pub zone: BusinessZone,
    /// The closing time of its business day (`ledger.dayClosingTime`).
    pub closing: ClosingTime,
    /// Fees and limits.
    pub pricing: PricingLimits,
    /// Rules of the institution.
    pub configuration: Arc<dyn Configuration>,
    /// Facts of wallets.
    pub directory: Arc<dyn Directory>,
    /// Risk and screening.
    pub screening: Arc<dyn Screening>,
    /// The check of a sealed PIN.
    pub pins: Arc<dyn PinCheck>,
    /// The guard of mandates.
    pub guard: Arc<dyn MandateGuard>,
    /// What has ended (`IDN-054`).
    pub ends: Arc<dyn crate::Ends>,
    /// Time.
    pub clock: Arc<dyn Clock>,
    /// Randomness for IDs.
    pub random: Arc<dyn Random>,
}

/// The engine of movements. It keeps nothing in memory.
#[derive(Clone)]
pub struct Engine {
    pub(crate) parts: Parts,
    pub(crate) outbound: Option<crate::Outbound>,
    pub(crate) exceptions: Option<Arc<dyn crate::Exceptions>>,
    pub(crate) arrivals: Option<Arc<dyn crate::Arrivals>>,
    pub(crate) confirmers: Option<Arc<dyn crate::Confirmers>>,
    /// Who the claimant of a phone number is, as `transfers` says.
    pub(crate) merchants: Option<std::sync::Arc<dyn crate::Merchants>>,
    pub(crate) claims: Option<Arc<dyn crate::Claims>>,
    /// What an adult may pay for another adult.
    pub(crate) helpers: Option<Arc<dyn crate::Helpers>>,
    /// The port of each module that owns a service, given once.
    pub(crate) services: Arc<[std::sync::OnceLock<Arc<dyn crate::Service>>; 4]>,
    #[cfg(feature = "crash")]
    pub(crate) stop_after: Arc<std::sync::atomic::AtomicU32>,
    pub(crate) boundaries: kit_flow::Boundaries,
}

impl Engine {
    /// An engine of these parts.
    #[must_use]
    pub fn new(parts: Parts) -> Self {
        Self {
            parts,
            outbound: None,
            exceptions: None,
            arrivals: None,
            confirmers: None,
            claims: None,
            helpers: None,
            merchants: None,
            services: Arc::default(),
            boundaries: kit_flow::Boundaries::default(),
            #[cfg(feature = "crash")]
            stop_after: Arc::default(),
        }
    }

    /// Tells this register of each step boundary from now on.
    #[must_use]
    pub fn watched_by(mut self, boundaries: kit_flow::Boundaries) -> Self {
        self.boundaries = boundaries;
        self
    }

    /// The same engine that can also send money out.
    #[must_use]
    pub fn with_outbound(mut self, outbound: crate::Outbound) -> Self {
        self.outbound = Some(outbound);
        self
    }

    /// The same engine that opens reconciliation exceptions (`MOV-026`).
    #[must_use]
    pub fn with_exceptions(mut self, exceptions: Arc<dyn crate::Exceptions>) -> Self {
        self.exceptions = Some(exceptions);
        self
    }

    /// The same engine that can have further persons of a company checked (`MOV-051`, `MOV-056`).
    #[must_use]
    pub fn with_confirmers(mut self, confirmers: Arc<dyn crate::Confirmers>) -> Self {
        self.confirmers = Some(confirmers);
        self
    }

    /// Lets the program end at the `nth` of the following step boundaries; 0 for never.
    #[cfg(feature = "crash")]
    pub fn stop_at(&self, nth: u32) {
        self.stop_after
            .store(nth, std::sync::atomic::Ordering::SeqCst);
    }

    /// A step boundary. Without the test feature it is nothing.
    #[cfg_attr(
        not(feature = "crash"),
        expect(clippy::unused_self, clippy::unnecessary_wraps, reason = "test hook")
    )]
    pub(crate) fn point(&self) -> Result<(), Fault> {
        #[cfg(feature = "crash")]
        {
            use std::sync::atomic::Ordering::SeqCst;
            let before = self
                .stop_after
                .try_update(SeqCst, SeqCst, |left| left.checked_sub(1));
            if before == Ok(1) {
                return Err(Fault::Stopped);
            }
        }
        Ok(())
    }

    pub(crate) fn now(&self) -> i64 {
        self.parts.clock.now().unix_millis()
    }
}

/// The signed-in customer of a call, in the app.
pub(crate) struct Customer {
    /// Whose money it is.
    pub(crate) party: PartyId,
    /// The signed-in person, if that is an adult who acts for `party`.
    pub(crate) acting: Option<PartyId>,
    pub(crate) session: SessionId,
    pub(crate) device: DeviceId,
    pub(crate) phone_key: String,
    /// The module that asks on behalf of the customer.
    pub(crate) via: Option<&'static str>,
}

impl Customer {
    /// Only a customer in the app, acting for nobody else, can pay here; every other caller
    /// is refused until its own rules are built.
    pub(crate) fn of<O: Declared>(admitted: &kit_contract::Admitted<O>) -> Result<Self, Fault> {
        if admitted.principal().calling_module().is_some() {
            return Err(MovementError::TypeNotAvailable.into());
        }
        if admitted.principal().acting_for().is_some() {
            return Err(MovementError::TypeNotAvailable.into());
        }
        Self::behind(admitted)
    }

    /// The same, also for an adult who pays for another adult (PTY-123).
    pub(crate) fn or_helper<O: Declared>(
        admitted: &kit_contract::Admitted<O>,
    ) -> Result<Self, Fault> {
        if admitted.principal().calling_module().is_some() {
            return Err(MovementError::TypeNotAvailable.into());
        }
        Self::behind(admitted)
    }

    /// The same, also where a module such as `transfers` asks on behalf of the customer whose
    /// pass this part has checked itself. Only for what changes nothing for the customer: an
    /// offer, which the one who asked for it alone can accept.
    pub(crate) fn behind<O: Declared>(admitted: &kit_contract::Admitted<O>) -> Result<Self, Fault> {
        let owner = crate::help::helped(admitted)?;
        let person = Self::signed(admitted, Caller::Customer)?;
        Ok(Self {
            party: owner.unwrap_or(person.party),
            acting: owner.map(|_| person.party),
            ..person
        })
    }

    /// The signed-in person of this role in the app, with the phone, for nobody else.
    pub(crate) fn signed<O: Declared>(
        admitted: &kit_contract::Admitted<O>,
        role: Caller,
    ) -> Result<Self, Fault> {
        let principal = admitted.principal();
        if principal.person_role().unwrap_or(principal.caller()) != role {
            return Err(MovementError::TypeNotAvailable.into());
        }
        if principal.person_channel() != Some(Channel::App) {
            return Err(MovementError::TypeNotAvailable.into());
        }
        let session = admitted.evidence().session();
        let session = session.ok_or(Fault::General(GeneralError::NotAuthenticated))?;
        let device = principal.device().ok_or(Fault::invalid("device"))?;
        Ok(Self {
            party: session.party(),
            acting: None,
            session: session.id(),
            device: device.id,
            phone_key: session.phone_key().as_str().to_owned(),
            via: principal.calling_module().map(Module::name),
        })
    }
}

/// For whom a quote is made and a movement is stored: a customer in the app, or a module
/// that executes a mandate of that person.
pub(crate) struct Asker {
    pub(crate) party: PartyId,
    /// The session, or for a module the mandate.
    pub(crate) session: RowId,
    /// The phone, or the name of the module.
    pub(crate) device: String,
    pub(crate) channel: &'static str,
    pub(crate) principal: String,
    /// The phone key of a customer's session; nothing for a module.
    pub(crate) key: Option<String>,
    /// The module that asks, by itself or on behalf of the customer.
    pub(crate) via: Option<&'static str>,
    /// The adult who acts for `party`; before a payment it is asked what this one may do.
    pub(crate) acting: Option<PartyId>,
    pub(crate) helper: Option<crate::help::Helper>,
    /// Whether a program of the payer pays with its mandate.
    pub(crate) program: bool,
    /// The outlet of an agent at which the person stands.
    pub(crate) counter: Option<Counter>,
}

impl Customer {
    pub(crate) fn asker(&self) -> Asker {
        Asker {
            party: self.party,
            session: row(self.session.to_bytes()),
            device: self.device.to_string(),
            channel: "app",
            // A key names one intention of one person for one owner.
            principal: match self.acting {
                Some(person) => format!("customer:{person}:{}", self.party),
                None => format!("customer:{}", self.party),
            },
            key: Some(self.phone_key.clone()),
            via: self.via,
            acting: self.acting,
            helper: None,
            program: false,
            counter: None,
        }
    }
}

/// The wallet that an endpoint names.
pub(crate) fn wallet_of(
    endpoint: &MovementEndpoint,
    field: &'static str,
) -> Result<WalletId, Fault> {
    let other = endpoint.account_id.is_some() || endpoint.account_code.is_some();
    if endpoint.kind != MovementEndpointKind::Wallet || other {
        return Err(Fault::invalid(field));
    }
    let reference = endpoint.reference.as_ref().ok_or(Fault::invalid(field))?;
    WalletId::parse(&reference.to_string()).map_err(|_| Fault::invalid(field))
}

pub(crate) fn row(bytes: [u8; 16]) -> RowId {
    RowId::new(bytes)
}

impl Engine {
    /// What a merchant wallet may pay.
    async fn merchant_funds(
        &self,
        tx: &mut kit_db::Tx<'_>,
        wallet: WalletId,
    ) -> Result<Money, Fault> {
        let balance = self.parts.wallets.balance(tx, wallet).await?;
        match balance.blocked_sides {
            wallets::WalletSides::Both | wallets::WalletSides::Outgoing => {
                Err(MovementError::SourceNotUsable.into())
            }
            wallets::WalletSides::Incoming | wallets::WalletSides::None => Ok(balance.available),
        }
    }

    /// The source must be a wallet that this person holds and that may pay (MOV-013).
    pub(crate) async fn held(
        &self,
        tx: &mut kit_db::Tx<'_>,
        party: PartyId,
        wallet: WalletId,
        out: bool,
    ) -> Result<Money, Fault> {
        let found = self.holding(tx, party, wallet, out).await?;
        Ok(found.available)
    }

    /// The same with kind and number of the wallet.
    pub(crate) async fn holding(
        &self,
        tx: &mut kit_db::Tx<'_>,
        party: PartyId,
        wallet: WalletId,
        out: bool,
    ) -> Result<wallets::Balance, Fault> {
        let found = match self.parts.wallets.balance_for(tx, party, wallet).await {
            Err(wallets::Fault::General(_)) => return Err(unusable(out)),
            other => other?,
        };
        // A float moves at a counter only.
        if found.kind == WalletKind::AgentFloat || blocked(&found, out) {
            return Err(unusable(out));
        }
        Ok(found)
    }

    /// Source and destination of a payment, checked for the type. The destination is the ID
    /// of a wallet, or for money sent out of an account outside of the payer.
    pub(crate) async fn ends(
        &self,
        tx: &mut kit_db::Tx<'_>,
        movement_type: &str,
        party: PartyId,
        (source, destination): (WalletId, RowId),
        counter: Option<&Counter>,
    ) -> Result<(Money, WalletFacts, Receiver), Fault> {
        if let Some(into) = crate::goal::direction(movement_type) {
            let wallet = WalletId::from_bytes(*destination.as_bytes());
            let wallet = wallet.map_err(|_| Fault::Damaged("wallet"))?;
            return self.goal_ends(tx, into, party, (source, wallet)).await;
        }
        // A person holds no merchant wallet by `wallets`: `shop_terms` has asked `merchants`.
        let (available, from) =
            if let Some(outlet) = counter.and_then(|one| one.pays(movement_type)) {
                self.float(tx, (source, outlet), true).await?
            } else {
                let available = if movement_type == crate::shop::REFUND {
                    self.merchant_funds(tx, source).await?
                } else {
                    self.held(tx, party, source, true).await?
                };
                let from = self.parts.directory.wallet(tx, source).await?;
                (available, from.ok_or(MovementError::SourceNotUsable)?)
            };
        let to = if outbound(movement_type) || movement_type == CLAIM {
            self.outside_receiver(tx, movement_type, party, destination)
                .await?
        } else {
            let wallet = WalletId::from_bytes(*destination.as_bytes());
            let wallet = wallet.map_err(|_| Fault::Damaged("wallet"))?;
            if source == wallet {
                return Err(MovementError::SameEndpoint.into());
            }
            let to = if let Some(outlet) = counter.and_then(|one| one.receives(movement_type)) {
                self.float(tx, (wallet, outlet), false).await?.1
            } else {
                let to = self.parts.directory.wallet(tx, wallet).await?;
                to.ok_or(MovementError::DestinationNotUsable)?
            };
            if movement_type == "own_transfer" || movement_type == crate::exchange::EXCHANGE {
                self.held(tx, party, wallet, false).await?;
            } else if to.owner == party && counter.is_none() {
                // At a counter `agents` has judged a deal of somebody with themselves.
                return Err(MovementError::DestinationNotUsable.into());
            }
            crate::approval::receiver(to)
        };
        if !crate::content::is_name(&to.name) || !crate::content::is_name(&to.account) {
            return Err(Fault::Damaged("name"));
        }
        Ok((available, from, to))
    }

    /// The account outside, read from the vault, only if it is one of the payer.
    async fn outside_receiver(
        &self,
        tx: &mut kit_db::Tx<'_>,
        movement_type: &str,
        party: PartyId,
        destination: RowId,
    ) -> Result<Receiver, Fault> {
        let account = OutsideAccountId::from_bytes(*destination.as_bytes());
        let account = account.map_err(|_| Fault::Damaged("account"))?;
        let payee = self.payee_of(tx, movement_type, party, account).await?;
        let payee = payee.ok_or(MovementError::DestinationNotUsable)?;
        Ok(Receiver {
            owner: party,
            account: payee.account,
            name: payee.name,
            counterparty: account.to_string(),
            limits: None,
        })
    }
}

/// Whether a restriction stops this side of the wallet.
pub(crate) fn blocked(balance: &wallets::Balance, out: bool) -> bool {
    use wallets::WalletSides;
    match balance.blocked_sides {
        WalletSides::Both => true,
        WalletSides::Outgoing => out,
        WalletSides::Incoming => !out,
        WalletSides::None => false,
    }
}

/// The refusal of a wallet on the side on which it stands.
pub(crate) fn unusable(out: bool) -> Fault {
    if out {
        MovementError::SourceNotUsable.into()
    } else {
        MovementError::DestinationNotUsable.into()
    }
}

/// Who gets the money, as the content names them.
pub(crate) struct Receiver {
    /// The customer; for an account outside, the payer who saved it.
    pub(crate) owner: PartyId,
    /// The row `to_account`.
    pub(crate) account: String,
    /// The row `to_name`.
    pub(crate) name: String,
    /// What limits count payments to it by.
    pub(crate) counterparty: String,
    /// The limits of a receiving wallet.
    pub(crate) limits: Option<pricing_limits::LimitSide>,
}

/// The type of money for a phone number without a wallet.
pub(crate) const CLAIM: &str = "claim_transfer";

/// Whether the money is reserved first and booked later: it leaves, or a service is given.
pub(crate) fn held_first(stored: &crate::stored::Stored) -> bool {
    stored.service.is_some() || outbound(stored.movement.movement_type.as_str())
}

/// Whether the money of this type leaves the institution.
pub(crate) fn outbound(movement_type: &str) -> bool {
    crate::definitions::definition(movement_type)
        .is_some_and(|known| known.flow == crate::definitions::Flow::Outbound)
}
