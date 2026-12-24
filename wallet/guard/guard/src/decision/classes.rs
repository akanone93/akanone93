// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Steps 4 and 5 for the classes in which a person confirms a payment (`modules/guard.md` §4.2).

use std::collections::BTreeSet;

use proofs::{
    Act, ConfirmedFor, Exit, Hash, Line, LoanAccept, Money, MovementType, Owner, PartyId,
    PayeeName, Payment, PaymentFile, ProofClass, Reference, RowKey, RowValue, Step, Word as _,
};

use super::facts::{CompanyRule, Registers};
use super::order::Order;
use super::payee::{amount, compare_name, is_due, open_payee, payment};
use super::{Backed, Use};
use crate::canonical::{leaf, root};
use crate::home::Desk;
use crate::people::{Proven, Register, Who, confirm, confirm_all, read};
use crate::refusal::GuardError;
use crate::request::{Confirmation, Evidence, Item, PermitRequest};
use crate::table::Mode;

/// Checks the evidence of every class that is needed together.
pub(super) fn prove(
    desk: &mut Desk<'_>,
    order: &Order,
    request: &PermitRequest,
    registers: &Registers,
    classes: &[ProofClass],
    backed: &mut Backed,
) -> Result<(), GuardError> {
    let mut bench = Bench {
        desk,
        order,
        request,
        registers,
        backed,
    };
    if bench.is_second() {
        return bench.second();
    }
    for evidence in &request.evidence {
        match evidence {
            Evidence::Person(confirmations) => bench.person(confirmations)?,
            Evidence::Company {
                confirmations,
                software: None,
                item,
            } => bench.company(confirmations, item.as_ref())?,
            Evidence::Company {
                confirmations,
                software: Some(software),
                item: None,
            } if confirmations.is_empty() && order.act != MovementType::BulkPayment => {
                bench.software(software)?;
            }
            Evidence::Company { .. } => return Err(GuardError::EvidenceInvalid),
            Evidence::Mandate { id, execution } => bench.mandate(id, *execution)?,
            Evidence::Code { code, hand_over } => bench.code(code, hand_over.as_deref())?,
            Evidence::Card(statement) => bench.card(statement)?,
            Evidence::Debit(statement) => bench.debit(statement)?,
            Evidence::Origin(statement) => bench.origin(statement)?,
            Evidence::Staff { signatures, item } => bench.staff(signatures, item.as_ref())?,
            Evidence::Inbound(statement) => bench.inbound(statement)?,
        }
    }
    if classes.contains(&ProofClass::Rule) {
        bench.rule()?;
    }
    // Where the balances lie in the bank's system, the money of a customer leaves only with its
    // hold, at every exit.
    if order.exit == Exit::Wallet || bench.desk.home.mode == Mode::Connected {
        bench.posting()?;
    }
    Ok(())
}

/// One instruction on the bench, with what was proven for it so far.
pub(super) struct Bench<'a, 'd> {
    pub(super) desk: &'a mut Desk<'d>,
    pub(super) order: &'a Order,
    pub(super) request: &'a PermitRequest,
    pub(super) registers: &'a Registers,
    pub(super) backed: &'a mut Backed,
}

impl Bench<'_, '_> {
    pub(super) fn confirm<A: Act>(
        &mut self,
        confirmation: &Confirmation,
        who: Who<'_>,
        facts: A,
    ) -> Result<Proven, GuardError> {
        let register = Register {
            keys: &self.registers.keys,
            releases: &self.registers.releases,
        };
        let proven = confirm(self.desk, register, confirmation, who, facts)?;
        self.backed.note(&proven, self.registers);
        Ok(proven)
    }

    /// As [`Self::confirm`], for all who have confirmed one act (see [`confirm_all`]).
    pub(super) fn confirm_all<A: Act>(
        &mut self,
        who: Who<'_>,
        given: Vec<(&Confirmation, A)>,
    ) -> Result<Vec<Proven>, GuardError> {
        let register = Register {
            keys: &self.registers.keys,
            releases: &self.registers.releases,
        };
        let proven = confirm_all(self.desk, register, who, given)?;
        for one in &proven {
            self.backed.note(one, self.registers);
        }
        Ok(proven)
    }

    /// From the amount `two_proofs_from` of the own policy, two different proofs are demanded.
    /// Where the policy names no amount for this class and currency, they are demanded always.
    pub(super) fn enough_proofs(
        &self,
        class: ProofClass,
        amount: &Money,
        given: usize,
    ) -> Result<(), GuardError> {
        let amounts = &self.registers.policy.content.two_proofs_from;
        let from = amounts
            .iter()
            .find(|(of, money)| *of == class && money.currency() == amount.currency())
            .map(|(_, money)| money.minor_units());
        let whole = amount.minor_units().saturating_add(self.backed.charges);
        if given >= 2 || from.is_some_and(|from| whole < from) {
            Ok(())
        } else {
            Err(GuardError::EvidenceInvalid)
        }
    }

    /// The person or organisation that pays. The institution cannot confirm as a person.
    pub(super) fn payer(&self) -> Result<PartyId, GuardError> {
        self.order.party().cloned().ok_or(GuardError::NotOwner)
    }

    /// Puts a confirmation down that is used up as a whole.
    pub(super) fn once(&mut self, proven: &Proven) {
        self.backed.uses.push(Use {
            reference: proven.reference.write(),
            kind: "confirmation",
            hash: proven.hash,
            party: proven.person.write(),
            items: vec!["-".into()],
            most_amount: None,
            most_count: None,
        });
    }

    fn person(&mut self, confirmations: &[Confirmation]) -> Result<(), GuardError> {
        let (first, others) = confirmations
            .split_first()
            .ok_or(GuardError::EvidenceInvalid)?;
        if others.len() > 1 {
            return Err(GuardError::EvidenceInvalid);
        }
        if self.order.act == MovementType::LoanDisbursement {
            self.loan(confirmations)?;
        } else if self.order.act == MovementType::OnlineApproval {
            self.approves_online(confirmations)?;
        } else {
            let payer = self.payer()?;
            let mut given = vec![(first, self.payment_of(first, None)?)];
            for other in others {
                given.push((other, self.payment_of(other, None)?));
            }
            let proven = self.confirm_all(Who::Only(&payer), given)?;
            self.once(proven.first().ok_or(GuardError::EvidenceInvalid)?);
        }
        let leaves = self.backed.leaves.clone();
        self.enough_proofs(ProofClass::Person, &leaves, confirmations.len())
    }

    /// The facts that a confirmation of this payment must show: content, name, day, and for which
    /// company it speaks. Only an agent acts for an outlet without being a company of the
    /// register.
    fn payment_of(
        &mut self,
        confirmation: &Confirmation,
        company: Option<&Line>,
    ) -> Result<Payment, GuardError> {
        let content = read(confirmation)?;
        let facts = payment(
            (self.order, Step::Order),
            self.order.act,
            &self.registers.labels,
            (&content, confirmation),
        )?;
        let outlet = matches!(
            self.order.act,
            MovementType::CashIn
                | MovementType::ClaimTransfer
                | MovementType::FloatTransfer
                | MovementType::FloatWithdrawal
        );
        let speaks_for = match company {
            Some(name) => facts.from.as_ref() == Some(name),
            None => facts.from.is_none() || outlet,
        };
        if !speaks_for {
            return Err(GuardError::ContentDiffers);
        }
        self.backed.charges = facts.charges.minor_units();
        self.name(&facts.name)?;
        is_due(&facts, self.desk)?;
        Ok(facts)
    }

    /// Outside the cell the name must be the one that the connector has given.
    pub(super) fn name(&mut self, name: &PayeeName) -> Result<(), GuardError> {
        if !self.order.is_outside() {
            return Ok(());
        }
        let statement = self.request.payee_statement.as_ref();
        let connector = self.order.connector.as_ref();
        let seen = open_payee(self.desk, statement, self.order.to_hash, connector)?;
        compare_name(name, seen.as_ref())
    }

    fn company(
        &mut self,
        confirmations: &[Confirmation],
        item: Option<&Item>,
    ) -> Result<(), GuardError> {
        let payer = self.payer()?;
        let rule = rule_of(self.registers, &payer)?;
        let first = confirmations.first().ok_or(GuardError::EvidenceInvalid)?;
        let content = read(first)?;
        let bulk = self.order.act == MovementType::BulkPayment;
        if bulk != item.is_some() || confirmations.iter().any(|one| one.content != first.content) {
            return Err(GuardError::EvidenceInvalid);
        }
        let file = match item {
            Some(item) => Some(self.item_of(&content, item)?),
            None => None,
        };
        let approved = file
            .as_ref()
            .map_or(&self.order.amount, |file| &file.total)
            .clone();
        let needed = step(rule, &approved).ok_or(GuardError::EvidenceInvalid)?;
        // Where several approvers sign, each names in `for` the company for whom it is.
        let several = needed.1 > 1 || confirmations.len() > 1;
        let company = several.then_some(&payer);
        let proven = if let Some(file) = &file {
            let given = confirmations.iter().map(|one| (one, file.clone()));
            self.approvals(company, given.collect())?
        } else {
            let mut given = Vec::new();
            for one in confirmations {
                given.push((one, self.payment_of(one, Some(&rule.name))?));
            }
            self.approvals(company, given)?
        };
        let mut signed = BTreeSet::new();
        for one in &proven {
            signed.insert(approver(rule, one, &approved)?);
        }
        let first = proven.first().ok_or(GuardError::EvidenceInvalid)?;
        match (&file, item) {
            (Some(file), Some(item)) => self.container(first, file, item)?,
            _ => self.once(first),
        }
        if signed.len() < usize::try_from(needed.1.max(1)).unwrap_or(usize::MAX) {
            return Err(GuardError::EvidenceInvalid);
        }
        self.enough_proofs(ProofClass::Company, &approved, confirmations.len())
    }

    /// The confirmations of the approvers, for whom they are confirmed where there are several.
    fn approvals<A: Act>(
        &mut self,
        company: Option<&PartyId>,
        given: Vec<(&Confirmation, A)>,
    ) -> Result<Vec<Proven>, GuardError> {
        let Some(company) = company else {
            return self.confirm_all(Who::Known, given);
        };
        let named = given.into_iter().map(|(confirmation, facts)| {
            let party = company.clone();
            (confirmation, ConfirmedFor { facts, party })
        });
        self.confirm_all(Who::Known, named.collect())
    }

    /// The container that was approved, if this item belongs to it and says what the instruction
    /// says.
    fn item_of(
        &mut self,
        content: &proofs::Content,
        item: &Item,
    ) -> Result<PaymentFile, GuardError> {
        let differs = GuardError::ContentDiffers;
        let (Some(RowValue::Number(count)), Some(RowValue::Text(file)), Some(total), Some(tree)) = (
            content.row(RowKey::Count),
            content.row(RowKey::File),
            amount(content, RowKey::Total)?,
            content.hash(),
        ) else {
            return Err(GuardError::EvidenceInvalid);
        };
        if !matches!(content.binding().reference, Reference::Container(_)) {
            return Err(GuardError::EvidenceInvalid);
        }
        self.leads_to(item, tree)?;
        if u64::from(item.n) > *count || *total.currency() != item.currency {
            return Err(differs);
        }
        if self.request.payee_statement.is_some() {
            // The approvers have seen the file and no mark for each name: a name that the
            // connector knows as another one is refused.
            let connector = self.order.connector.as_ref();
            let statement = self.request.payee_statement.as_ref();
            let seen = open_payee(self.desk, statement, self.order.to_hash, connector)?;
            let name = Hash::of(item.name.as_str().as_bytes());
            if seen.is_some_and(|seen| seen.name_hash != name) {
                return Err(differs);
            }
        }
        Ok(PaymentFile {
            count: *count,
            total,
            file: file.clone(),
            root: tree,
        })
    }

    /// Whether the item is exactly this payment and its path leads to this root.
    pub(super) fn leads_to(&self, item: &Item, tree: Hash) -> Result<(), GuardError> {
        let same = item.amount.minor_units() == self.order.amount.minor_units()
            && item.currency == *self.order.amount.currency()
            && item.to == self.order.to_text;
        let found = leaf(item)
            .ok()
            .zip(item.n.checked_sub(1))
            .and_then(|(leaf, place)| root(leaf, place, &item.path));
        if found != Some(tree) {
            return Err(GuardError::EvidenceInvalid);
        }
        if same {
            Ok(())
        } else {
            Err(GuardError::ContentDiffers)
        }
    }

    fn container(
        &mut self,
        proven: &Proven,
        file: &PaymentFile,
        item: &Item,
    ) -> Result<(), GuardError> {
        let count = u32::try_from(file.count).map_err(|_| GuardError::EvidenceInvalid)?;
        self.backed.item = Some(item.n);
        self.backed.uses.push(Use {
            reference: proven.reference.write(),
            kind: "container",
            hash: file.root,
            party: self.payer()?.write(),
            items: vec![format!("item {}", item.n)],
            most_amount: Some(file.total.minor_units()),
            most_count: Some(count),
        });
        Ok(())
    }

    /// The person has accepted the contract of a loan; the decision is that of the rule or of
    /// staff, and the money reaches only a registered account of this person.
    fn loan(&mut self, confirmations: &[Confirmation]) -> Result<(), GuardError> {
        let registered = self.registered()?;
        let Owner::Party(borrower) = registered.owner.clone() else {
            return Err(GuardError::NotOwner);
        };
        let mut given = Vec::new();
        for confirmation in confirmations {
            let content = read(confirmation)?;
            let (Some(total), Some(RowValue::Date(last_day)), Some(contract)) = (
                amount(&content, RowKey::Total)?,
                content.row(RowKey::LastDay),
                content.hash(),
            ) else {
                return Err(GuardError::ContentDiffers);
            };
            let facts = LoanAccept {
                amount: self.order.amount.clone(),
                total,
                last_day: *last_day,
                contract,
            };
            given.push((confirmation, facts));
        }
        let proven = self.confirm_all(Who::Only(&borrower), given)?;
        self.once(proven.first().ok_or(GuardError::EvidenceInvalid)?);
        Ok(())
    }
}

/// The person must stand in the group of this step, and the key among those of the rule.
fn approver(
    rule: &CompanyRule,
    proven: &Proven,
    approved: &proofs::Money,
) -> Result<String, GuardError> {
    let key = proven.key.ok_or(GuardError::EvidenceInvalid)?.write();
    let (group, _) = step(rule, approved).ok_or(GuardError::EvidenceInvalid)?;
    let listed = rule
        .approvers
        .iter()
        .any(|one| one.party == proven.person && one.group == group && one.keys.contains(&key));
    if listed {
        Ok(proven.person.write())
    } else {
        Err(GuardError::EvidenceInvalid)
    }
}

/// The rule of this company in the register.
pub(super) fn rule_of<'r>(
    registers: &'r Registers,
    payer: &PartyId,
) -> Result<&'r CompanyRule, GuardError> {
    let rule = registers.rule.as_ref();
    rule.filter(|rule| rule.party == *payer)
        .ok_or(GuardError::EvidenceInvalid)
}

/// The group and number of approvers for an amount: the lowest step that reaches it. Without a
/// step in this currency nobody can approve it.
fn step(rule: &CompanyRule, amount: &proofs::Money) -> Option<(String, u32)> {
    rule.steps
        .iter()
        .filter(|step| step.up_to.currency() == amount.currency())
        .filter(|step| step.up_to.minor_units() >= amount.minor_units())
        .min_by_key(|step| step.up_to.minor_units())
        .map(|step| (step.group.clone(), step.approvers))
}
