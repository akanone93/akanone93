// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Statements that one part makes and another part checks.
//!
//! A statement is a JSON Web Signature in compact form over a payload in one canonical form. Both
//! sides of every check use this library, so there is one reader, one writer and one order of
//! checks. The library has no network, storage, clock or random source: `no_std` keeps them out,
//! and time, keys and the register of used statements are passed in.
//!
//! * [`Draft`] makes a statement: it gives the bytes to be signed, and the key service signs them.
//! * [`Statement<Unchecked>`] is text from outside. Nothing in it can be read.
//! * [`Statement<Checked<T>>`] is the same statement after every check. Only the check makes it.
//!
//! What a person confirms is no statement but a content of codes and values:
//!
//! * [`content`] makes it from the facts of an act. Nothing else does.
//! * [`Evidence`] is the word of the person as it was received; its check gives [`Approved`].
//! * [`Permitted`] is a request to an external system that fits its instruction and its permit.
//!
//! What was not checked cannot be read:
//!
//! ```compile_fail,E0599
//! fn amount(received: &proofs::Statement<proofs::Unchecked>) -> u64 {
//!     let permit: &proofs::Permit = received.body();
//!     permit.amount.minor_units()
//! }
//! ```
//!
//! A statement that still waits for the register of used statements cannot be read either:
//!
//! ```compile_fail,E0599
//! fn permit(waiting: &proofs::Statement<proofs::Unused<proofs::Permit>>) -> &proofs::Permit {
//!     waiting.body()
//! }
//! ```
//!
//! Nor can it be copied to be used twice:
//!
//! ```compile_fail,E0599
//! fn twice(waiting: proofs::Statement<proofs::Unused<proofs::Permit>>) {
//!     let copy = waiting.clone();
//! }
//! ```
//!
//! The answer of the register counts once. It can neither be copied nor made by hand:
//!
//! ```compile_fail,E0599
//! fn twice(answer: proofs::Usage<proofs::StatementName>) {
//!     let copy = answer.clone();
//! }
//! ```
//!
//! ```compile_fail,E0451
//! use proofs::{RegisterEntry, StatementName, Usage};
//! fn forge(entry: RegisterEntry<StatementName>) -> Usage<StatementName> {
//!     Usage { entry, answer: todo!() }
//! }
//! ```
//!
//! Only a token that is shown again by its nature is checked without the register, so a permit
//! cannot go past it:
//!
//! ```compile_fail,E0277
//! use proofs::{Expected, Keys, Permit, Refusal, Statement, Unchecked};
//! fn hurry(text: Statement<Unchecked>, keys: &Keys, expected: &Expected<'_>) -> Result<(), Refusal> {
//!     text.check_token::<Permit>(expected, keys).map(|_| ())
//! }
//! ```
//!
//! The checked state cannot be written by hand:
//!
//! ```compile_fail,E0451
//! use proofs::{Checked, Common, Hash, Key, Permit};
//! fn forge(common: Common, body: Permit, payload: Hash, key: Key) -> Checked<Permit> {
//!     Checked { common, body, text: String::new(), payload, key }
//! }
//! ```
//!
//! ```compile_fail,E0451
//! fn forge(state: proofs::Checked<proofs::Permit>) -> proofs::Statement<proofs::Checked<proofs::Permit>> {
//!     proofs::Statement { state }
//! }
//! ```
//!
//! A body such as [`Permit`] is a plain value that anybody can write. A function that moves money
//! therefore asks for `&Statement<Checked<Permit>>` or [`Permitted`], never for `&Permit`. No
//! other crate gets a body out of a payload that was not checked:
//!
//! ```compile_fail,E0061
//! fn read<T: proofs::Kind>(payload: &mut proofs::Object) -> Result<T, proofs::Refusal> {
//!     T::take(payload)
//! }
//! ```
//!
//! ```compile_fail,E0603
//! use proofs::members::Inside;
//! ```
//!
//! A statement of one type does not pass for another:
//!
//! ```compile_fail,E0308
//! use proofs::{Checked, Instruction, Permit, Statement};
//! fn send(_: &Statement<Checked<Permit>>) {}
//! fn swap(instruction: &Statement<Checked<Instruction>>) {
//!     send(instruction);
//! }
//! ```
//!
//! An order to lift a stop does not pass for one that acts at once:
//!
//! ```compile_fail,E0308
//! fn act(_: &proofs::Restrict) {}
//! fn hurry(lift: &proofs::UnprovenLift) {
//!     act(lift);
//! }
//! ```
//!
//! A text that may hold something of a person cannot be printed:
//!
//! ```compile_fail,E0277
//! fn log(to: &proofs::Text) -> String {
//!     format!("{to:?}")
//! }
//! ```
//!
//! Another crate cannot add a type of statement:
//!
//! ```compile_fail,E0277
//! struct Mine;
//! impl proofs::Kind for Mine {
//!     const TYP: &'static str = "wallet-mine";
//! }
//! ```
//!
//! A content cannot be written by hand, and neither can an approval:
//!
//! ```compile_fail,E0451
//! fn forge(act: proofs::ActCode, binding: proofs::Binding) -> proofs::Content {
//!     proofs::Content { act, rows: Vec::new(), binding, hash: None, party: None }
//! }
//! ```
//!
//! ```compile_fail,E0451
//! use proofs::{Approved, Content, Hash, PartyId, Payment, Shown};
//! fn forge(
//!     facts: Payment, content: Content, shown: Shown, person: PartyId, signed_hash: Hash,
//! ) -> Approved<Payment> {
//!     Approved { facts, content, shown, person, signed_hash }
//! }
//! ```
//!
//! A confirmation that still waits for the register of used ones does not pass for an approval,
//! and cannot be copied to be used twice:
//!
//! ```compile_fail,E0308
//! use proofs::{Approved, Payment, Unspent};
//! fn pay(_: &Approved<Payment>) {}
//! fn hurry(waiting: &Unspent<Payment>) {
//!     pay(waiting);
//! }
//! ```
//!
//! ```compile_fail,E0599
//! fn twice(waiting: proofs::Unspent<proofs::Payment>) {
//!     let copy = waiting.clone();
//! }
//! ```
//!
//! A request without its permit does not pass for a permitted one, and a permitted one cannot be
//! written by hand or used twice:
//!
//! ```compile_fail,E0451
//! use proofs::{Checked, Instruction, Permit, Permitted, Statement};
//! fn forge<C>(
//!     request: C, instruction: Statement<Checked<Instruction>>, permit: Statement<Checked<Permit>>,
//! ) -> Permitted<C> {
//!     Permitted { request, instruction, permit }
//! }
//! ```
//!
//! ```compile_fail,E0599
//! fn twice<C: Clone + proofs::Outgoing>(permitted: proofs::Permitted<C>) {
//!     let copy = permitted.clone();
//! }
//! ```
//!
//! An approval of one act does not pass for another:
//!
//! ```compile_fail,E0308
//! use proofs::{Approved, Mandate, Payment};
//! fn pay(_: &Approved<Payment>) {}
//! fn swap(mandate: &Approved<Mandate>) {
//!     pay(mandate);
//! }
//! ```
//!
//! The same uses are accepted once the check has been passed:
//!
//! ```
//! use proofs::{Checked, Permit, Statement};
//! fn amount(checked: &Statement<Checked<Permit>>) -> u64 {
//!     checked.body().amount.minor_units()
//! }
//! ```
//!
//! ```
//! use proofs::{Expected, Keys, Refusal, Session, Statement, Unchecked};
//! fn open(text: Statement<Unchecked>, keys: &Keys, expected: &Expected<'_>) -> Result<(), Refusal> {
//!     text.check_token::<Session>(expected, keys).map(|_| ())
//! }
//! ```
//!
//! ```
//! fn act(_: &proofs::Restrict) {}
//! fn obey(order: &proofs::Restrict) {
//!     act(order);
//! }
//! ```
//!
//! ```
//! use proofs::{Approved, Payment};
//! fn amount(approved: &Approved<Payment>) -> u64 {
//!     approved.facts().amount.minor_units()
//! }
//! ```

#![no_std]

extern crate alloc;

#[macro_use]
mod members;
#[macro_use]
mod words;
mod base64url;
mod canonical;
mod content;
mod curve;
mod draft;
mod evidence;
mod instant;
mod key;
mod kinds;
mod permitted;
mod refusal;
mod register;
mod staff;
mod statement;
mod value;

pub use canonical::{Object, Value};
pub use content::acts::{Act, ActCode};
pub use content::declared::{Document, Subject};
pub use content::facts::{
    Accept, CardOnline, Change, ConfirmedFor, Entry, LoanAccept, Mandate, PayerCode, PaymentFile,
    PayoutNow, PhoneAdd,
};
pub use content::movement::{MovementType, Step};
pub use content::payment::{Exchange, PayeeName, Payment};
pub use content::reference::Reference;
pub use content::row::{Code, Row, RowKey, RowType, RowValue};
pub use content::{Binding, Content, content};
pub use draft::Draft;
pub use evidence::keys::{Enrolled, PersonKey};
pub use evidence::proofs::{ProofKind, Proofs};
pub use evidence::sent::{PhoneSignature, SentEvidence, SentMethod};
pub use evidence::shown::{Language, Release, Releases, Shown};
pub use evidence::{Approved, Evidence, Known, Method, SignedBytes, Unspent};
pub use instant::Instant;
pub use key::{Algorithm, Key, Keys};
pub use kinds::connector::{
    CardAsk, CardSeen, Connector, DebitSeen, HoldSeen, InboundSeen, Match, OutcomeSeen, PayeeSeen,
    PersonSeen, PersonWay, Seen, SeenResult,
};
pub use kinds::exit::{
    Exit, Gate, GateAnswer, GateResult, Instruction, Ordered, Permit, ProofClass,
};
pub use kinds::person::{
    ActingFor, Channel, CompanyReference, PinChannel, PinProof, PinPurpose, PinWay, Role, Session,
    SignInWay, Software, StaffSession, UssdInput, UssdInputKind,
};
pub use kinds::staff_keys::{StaffKey, StaffKeys};
pub use kinds::stop::{
    LiftProof, Restrict, Restriction, Scope, ServiceLevel, Stop, StopAction, UnprovenLift,
};
pub use kinds::watch::{Cover, Covered, Root, Witness};
pub use kinds::{Common, Env, Kind, Paired, Single, Token};
pub use permitted::{Asked, Outgoing, Permitted};
pub use refusal::Refusal;
pub use register::{RegisterEntry, StatementName, Usage};
pub use staff::{Effect, StaffContent, StaffKind};
pub use statement::{Checked, Expected, Statement, Tolerance, Unchecked, Unused};
pub use value::calendar::{Date, Rhythm, Schedule};
pub use value::codes::{CodePurpose, Country, NameCheck};
pub use value::money::{Money, Percent, Rate};
pub use value::place::{Account, Destination, Held, Label, Payee, PaymentReference, Phone};
pub use value::text::{Line, Name};
pub use words::{
    AgentId, Amount, ApplicationId, ApprovalId, Balance, BillerId, CellId, Closed, ContainerId,
    Currency, GroupId, Hash, InstitutionId, InstructionId, LedgerAccountId, LoanId, MandateId,
    MerchantId, MovementId, Owner, PartnerId, PartyId, PermitId, QuoteId, SavingsId, SessionId,
    StaffId, StaffListId, StopId, Text, TillId, Word,
};
