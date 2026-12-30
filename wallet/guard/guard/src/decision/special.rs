// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Steps 4 and 5 for the classes with a standing consent or a statement: mandate, software, code,
//! card, debit, origin and inbound money (`modules/guard.md` §4.2, §4.6 and §4.9).

use proofs::{
    Account, Algorithm, CardAsk, CardOnline, CodePurpose, ConfirmedFor, Connector, Country,
    Destination, Expected, Hash, Key, Keys, MandateId, MovementType, Name, Owner, PartyId,
    PayerCode, PersonKey, ProofClass, Reference, Rhythm, RowKey, RowValue, Seen, SignedBytes,
    Software, Statement, Step, Text, Word as _,
};

use super::Use;
use super::classes::{Bench, rule_of};
use super::payee::{amount, labelled, payee, payment};
use crate::home::put_down;
use crate::people::{Who, read};
use crate::policy::{CapKind, CapOf, CapValue};
use crate::refusal::GuardError::{self, ContentDiffers, EvidenceInvalid};
use crate::request::{Confirmation, Evidence};
use crate::time::{day_of, period};

impl Bench<'_, '_> {
    /// A mandate allows its destination, up to its amount, once in each period and number.
    pub(super) fn mandate(&mut self, id: &MandateId, execution: u32) -> Result<(), GuardError> {
        let known = self.registers.mandate.as_ref();
        let mandate = known.filter(|one| one.id == *id).ok_or(EvidenceInvalid)?;
        let begins = self.desk.home.day_begins();
        let today = day_of(self.desk.now, begins).ok_or(GuardError::GuardUnavailable)?;
        let last = match mandate.rhythm {
            Rhythm::Once => Some(1),
            _ => mandate.times,
        };
        let acts = !mandate.ended
            && mandate.party == self.payer()?
            && mandate.ends_on.is_none_or(|day| today <= day)
            && execution >= 1
            && last.is_none_or(|last| execution <= last);
        if !acts {
            return Err(EvidenceInvalid);
        }
        let amount = &self.order.amount;
        let fits = mandate.to_hash == self.order.to_hash
            && mandate.most.currency() == amount.currency()
            && amount.minor_units() <= mandate.most.minor_units();
        if !fits {
            return Err(ContentDiffers);
        }
        let mut items = vec![format!("number {execution}")];
        items.extend(period(mandate.rhythm, self.desk.now, begins));
        self.backed.evidence = Some(mandate.evidence);
        self.backed.uses.push(Use {
            reference: id.write(),
            kind: "mandate",
            hash: mandate.evidence,
            party: mandate.party.write(),
            items,
            most_amount: None,
            most_count: last,
        });
        Ok(())
    }

    /// Software of a company pays to a destination that the administrators have confirmed.
    pub(super) fn software(&mut self, text: &str) -> Result<(), GuardError> {
        let payer = self.payer()?;
        let rule = rule_of(self.registers, &payer)?;
        let home = self.desk.home;
        let cell = home.cell.write();
        let found = rule.technical_users.iter().find_map(|user| {
            let kid = PersonKey::new(&user.public_key).ok()?.thumbprint().write();
            let (kid, iss) = (Text::read(&kid).ok()?, Text::read(&user.id).ok()?);
            let place = (home.cell.clone(), home.env);
            let public = &user.public_key;
            let key = Key::new::<Software>(kid, Algorithm::Es256, iss, place.0, place.1, public);
            let keys = Keys::new(vec![key.ok()?]).ok()?;
            let expected = Expected {
                audience: &cell,
                ..self.desk.expected(&user.id)
            };
            let received = Statement::received(text.to_owned());
            let unused = received.verify::<Software>(&expected, &keys).ok()?;
            Some((user, unused))
        });
        let (user, unused) = found.ok_or(EvidenceInvalid)?;
        let entry = unused.entry();
        let spent = put_down(&entry, false);
        let statement = unused
            .use_once(entry.entered())
            .map_err(|_| EvidenceInvalid)?;
        let said = statement.body();
        let same = said.to.write() == self.order.to_text.as_str()
            && said.amount.minor_units() == self.order.amount.minor_units()
            && said.currency == *self.order.amount.currency();
        if !same {
            return Err(ContentDiffers);
        }
        if !user.destinations.contains(&self.order.to_hash.write()) {
            return Err(EvidenceInvalid);
        }
        self.desk.used.push(spent);
        self.backed.evidence = Some(statement.hash());
        self.backed.software = Some((format!("{}/{}", payer.write(), user.id), user.daily.clone()));
        Ok(())
    }

    /// The payer has made a code for a purpose and a ceiling; for cash the agent has confirmed the
    /// exact amount.
    pub(super) fn code(
        &mut self,
        code: &Confirmation,
        hand_over: Option<&Confirmation>,
    ) -> Result<(), GuardError> {
        let payer = self.payer()?;
        let purpose = match self.order.act {
            MovementType::CashOut => CodePurpose::CashOut,
            MovementType::MerchantPayment => CodePurpose::MerchantPayment,
            _ => return Err(EvidenceInvalid),
        };
        let content = read(code)?;
        let most = amount(&content, RowKey::Most)?.ok_or(ContentDiffers)?;
        let only = match content.row(RowKey::ToAccount) {
            Some(_) => Some(payee(&self.order.to, &self.registers.labels)?),
            None => None,
        };
        let within = most.currency() == self.order.amount.currency()
            && self.order.amount.minor_units() <= most.minor_units();
        if !within {
            return Err(ContentDiffers);
        }
        let facts = PayerCode {
            purpose,
            most,
            only,
        };
        let proven = self.confirm(code, Who::Only(&payer), facts)?;
        self.once(&proven);
        // A code carries one proof: from the amount of two proofs it cannot pay.
        self.enough_proofs(ProofClass::Code, &self.order.amount, 1)?;
        match (hand_over, purpose) {
            (Some(agent), CodePurpose::CashOut) => self.hand_over(agent, &payer),
            (None, CodePurpose::MerchantPayment) => Ok(()),
            _ => Err(EvidenceInvalid),
        }
    }

    /// Another person than the payer, one of the outlet that the money is for, has confirmed that
    /// exactly this amount is handed over.
    fn hand_over(&mut self, agent: &Confirmation, payer: &PartyId) -> Result<(), GuardError> {
        let content = read(agent)?;
        let facts = payment(
            (self.order, Step::HandOver),
            self.order.act,
            &self.registers.labels,
            (&content, agent),
        )?;
        let facts = ConfirmedFor {
            facts,
            party: payer.clone(),
        };
        let proven = self.confirm(agent, Who::Known, facts)?;
        let outlet = match &self.order.to {
            Destination::Agent(_) => labelled(&self.order.to),
            _ => None,
        };
        let outlet = outlet.and_then(|name| self.registers.labels.get(&name));
        let works_there =
            outlet.is_some_and(|outlet| outlet.persons.contains(&proven.person.write()));
        if proven.person == *payer || !works_there {
            return Err(EvidenceInvalid);
        }
        self.once(&proven);
        Ok(())
    }

    /// Opens a statement of the connector that this instruction names.
    fn connector_says(&mut self, text: &str, shared: bool) -> Result<Connector, GuardError> {
        let statement = self
            .desk
            .open_connector(text, shared)
            .ok_or(EvidenceInvalid)?;
        let body = statement.body().clone();
        if self.order.connector.as_ref() != Some(&body.connector) {
            return Err(EvidenceInvalid);
        }
        self.backed.evidence.get_or_insert(statement.hash());
        Ok(body)
    }

    /// The processor asks for exactly this payment, with a card of the payer.
    pub(super) fn card(&mut self, text: &str) -> Result<(), GuardError> {
        let Seen::Card(asked) = self.connector_says(text, false)?.seen else {
            return Err(EvidenceInvalid);
        };
        let online = self.order.act == MovementType::OnlineApproval;
        let known = format!("card:{}", asked.card.write());
        let known = self.registers.labels.get(&known).ok_or(EvidenceInvalid)?;
        if !known.persons.contains(&self.payer()?.write()) {
            return Err(GuardError::NotOwner);
        }
        if (asked.asks == CardAsk::Approval) != online {
            return Err(EvidenceInvalid);
        }
        let mut same = asked.amount.minor_units() == self.order.amount.minor_units()
            && asked.currency == *self.order.amount.currency()
            && self.order.to_text.as_str() == format!("card:{}", asked.card.write());
        if online {
            let content = self.person_content()?;
            let card = Account::card(&known.label).map_err(|_| EvidenceInvalid)?;
            let shop = content.row(RowKey::ToName).map(RowValue::write);
            let shop = shop.map(|name| Hash::of(name.as_bytes()));
            same &= content.row(RowKey::Card).map(RowValue::write) == Some(card.write())
                && shop == Some(asked.merchant_hash);
        }
        if same { Ok(()) } else { Err(ContentDiffers) }
    }

    fn person_content(&self) -> Result<proofs::Content, GuardError> {
        let first = self.request.evidence.iter().find_map(|one| match one {
            Evidence::Person(confirmations) => confirmations.first(),
            _ => None,
        });
        read(first.ok_or(EvidenceInvalid)?)
    }

    /// The holder has approved an online payment with a card: each confirmation shows the amount
    /// of the request, and names the approval of the instruction.
    pub(super) fn approves_online(
        &mut self,
        confirmations: &[Confirmation],
    ) -> Result<(), GuardError> {
        let payer = self.payer()?;
        let mut given = Vec::new();
        let mut leaves = None;
        for confirmation in confirmations {
            let content = read(confirmation)?;
            let text = |key| content.row(key).map(RowValue::write).ok_or(ContentDiffers);
            let total = amount(&content, RowKey::Total)?;
            // The caps count the total. No signed statement proves a rate, so a total in
            // another currency, or below the amount of the request, is not taken.
            let proven = total.as_ref().is_none_or(|total| {
                total.currency() == self.order.amount.currency()
                    && total.minor_units() >= self.order.amount.minor_units()
            });
            if !proven {
                return Err(ContentDiffers);
            }
            let facts = CardOnline {
                card: Account::read(&text(RowKey::Card)?).map_err(|_| ContentDiffers)?,
                amount: self.order.amount.clone(),
                shop: Name::read(&text(RowKey::ToName)?).map_err(|_| ContentDiffers)?,
                country: Country::read(&text(RowKey::Country)?).map_err(|_| ContentDiffers)?,
                total: total.clone(),
            };
            leaves = leaves.or(total);
            given.push((confirmation, facts));
        }
        let proven = self.confirm_all(Who::Only(&payer), given)?;
        let approval = self.order.approval.clone().map(Reference::Approval);
        let first = proven.first().ok_or(EvidenceInvalid)?;
        if proven
            .iter()
            .any(|one| approval.as_ref() != Some(&one.reference))
        {
            return Err(ContentDiffers);
        }
        self.once(first);
        if let Some(total) = leaves {
            self.backed.leaves = total;
        }
        Ok(())
    }

    /// A debit without a mandate: only where the policy switches the class on, for an account of
    /// this person, a payee who is not blocked, and to the settlement account of the network.
    pub(super) fn debit(&mut self, text: &str) -> Result<(), GuardError> {
        let currency = self.order.amount.currency();
        let content = &self.registers.policy.content;
        let on = content.caps(CapKind::DebitSingle, CapOf::All).any(|cap| {
            matches!(&cap.value, CapValue::Amount(most)
                if most.currency() == currency && most.minor_units() > 0)
        });
        if !on {
            return Err(GuardError::ClassNotAllowed);
        }
        let Seen::Debit(debit) = self.connector_says(text, false)?.seen else {
            return Err(EvidenceInvalid);
        };
        let will = self.registers.debits.as_ref().ok_or(EvidenceInvalid)?;
        if will.off || will.blocked.contains(&debit.payee_id_hash.write()) {
            return Err(EvidenceInvalid);
        }
        if !will.accounts.contains(&debit.account_hash.write()) {
            return Err(GuardError::NotOwner);
        }
        let today = day_of(self.desk.now, self.desk.home.day_begins());
        let same = debit.amount.minor_units() == self.order.amount.minor_units()
            && debit.currency == *self.order.amount.currency()
            && today.is_some_and(|today| debit.day <= today);
        if !same {
            return Err(ContentDiffers);
        }
        self.registered_of_institution()
    }

    /// Back to where the original payment came from, and all refunds together not above it.
    pub(super) fn origin(&mut self, text: &str) -> Result<(), GuardError> {
        let statement = self.connector_says(text, true)?;
        let Seen::Inbound(original) = &statement.seen else {
            return Err(EvidenceInvalid);
        };
        let reference = format!("origin:{}", statement.external_ref.as_str());
        let same = self.order.to_text.as_str() == reference
            && original.currency == *self.order.amount.currency();
        if !same {
            return Err(ContentDiffers);
        }
        self.backed.uses.push(Use {
            reference: format!("{} {reference}", statement.connector.as_str()),
            kind: "origin",
            hash: statement.raw_hash,
            party: self.payer()?.write(),
            items: vec![self.order.movement.clone()],
            most_amount: Some(original.amount.minor_units()),
            most_count: None,
        });
        Ok(())
    }

    /// Money that has come in goes from a collecting wallet to the wallet that the statement names.
    pub(super) fn inbound(&mut self, text: &str) -> Result<(), GuardError> {
        let Seen::Inbound(seen) = self.connector_says(text, false)?.seen else {
            return Err(EvidenceInvalid);
        };
        if self.order.party().is_some() {
            return Err(GuardError::NotOwner);
        }
        let same = seen.to == self.order.to_text
            && seen.amount.minor_units() == self.order.amount.minor_units()
            && seen.currency == *self.order.amount.currency();
        if same { Ok(()) } else { Err(ContentDiffers) }
    }

    /// Whether this is the posting to the collecting wallet of the institution that follows a
    /// payment outside of the same movement.
    pub(super) fn is_second(&self) -> bool {
        let collecting = self
            .registers
            .destination
            .as_ref()
            .is_some_and(|one| one.owner == self.desk.home.institution);
        self.order.exit == proofs::Exit::Wallet && self.order.party().is_some() && collecting
    }

    /// The confirmation was checked for the payment outside. Here it only has to be the same one;
    /// [`super::settle::settle`] refuses if the first instruction has no permit.
    pub(super) fn second(&mut self) -> Result<(), GuardError> {
        self.registered()?;
        let evidence = self.request.evidence.first().ok_or(EvidenceInvalid)?;
        let hash = if let Evidence::Mandate { id, .. } = evidence {
            let known = self.registers.mandate.as_ref();
            let mandate = known.filter(|one| one.id == *id).ok_or(EvidenceInvalid)?;
            mandate.evidence
        } else {
            let confirmations = evidence.confirmations();
            let first = confirmations.first().ok_or(EvidenceInvalid)?;
            let (content, shown) = (first.content.as_bytes(), first.shown.as_bytes());
            SignedBytes::new(&self.desk.home.cell, content, shown).hash()
        };
        self.backed.evidence = Some(hash);
        self.backed.second = true;
        self.posting()
    }

    /// In connected mode the bank must have reserved the money of a customer. Without that only a
    /// wallet of the institution can pay.
    pub(super) fn posting(&mut self) -> Result<(), GuardError> {
        if matches!(self.order.payer, Owner::Institution(_)) {
            return Ok(());
        }
        let text = self.request.hold_statement.as_ref();
        let text = text.ok_or(GuardError::NotCovered)?;
        let statement = self
            .desk
            .open_connector(text, false)
            .ok_or(EvidenceInvalid)?;
        let Seen::Hold(hold) = &statement.body().seen else {
            return Err(EvidenceInvalid);
        };
        let same = hold.account.as_str() == self.order.from.write()
            && hold.movement.write() == self.order.movement
            && hold.currency == *self.backed.leaves.currency();
        if !same {
            return Err(EvidenceInvalid);
        }
        if hold.until <= self.desk.now {
            return Err(GuardError::NotCovered);
        }
        self.backed.held = Some(hold.amount.minor_units());
        Ok(())
    }
}
