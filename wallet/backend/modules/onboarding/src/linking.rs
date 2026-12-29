// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Linking an existing customer of the bank (`ONB-050` to `ONB-052`). Every way of not
//! matching ends in the same refusal after the same calls, so nothing is learned about the
//! customers of the bank.

use kit_contract::{Admitted, Approval, Assurance, Caller, Channel};
use kit_db::{Cause, Context, Tx};
use kit_errors::GeneralError;
use kit_flow::{Boundary, Moment};
use kit_ids::{ApplicationId, PartyId, StaffId};

use crate::app::{App, application_of, is_done, lock_app, row, steps, stored_journey};
use crate::fault::Fault;
use crate::module::OnboardingModule;
use crate::once::Once;
use crate::ports::{Pack, Ports};
use crate::ports_people::BankCustomer;
use crate::queries::{CountAttempt, FindLinked, FindOpen, PassAttempt, PutStep, SetLinked};
use crate::rules::{higher, is_phone, masked, of_age};
use crate::start::NewApplication;
use crate::{
    LinkCustomerRequest, LinkCustomerResponse, OnboardingError, OnboardingKind,
    OnboardingLinkFactor, OnboardingState, Within, op,
};

/// Who asks for a link.
struct Linker {
    /// The party named by a signed-in customer or by staff.
    party: Option<PartyId>,
    device: Option<String>,
    staff: Vec<StaffId>,
    channel: &'static str,
}

/// A customer links himself in the app with a factor of his own; a branch is two persons of
/// the staff.
fn linker(
    admitted: &Admitted<op::LinkCustomer>,
    request: &LinkCustomerRequest,
) -> Result<Linker, Fault> {
    use OnboardingLinkFactor as Factor;
    let principal = admitted.principal();
    match principal.caller() {
        Caller::Customer => {
            // The number that the operator confirms does not come with a call over USSD.
            if principal.channel() != Channel::App {
                return Err(GeneralError::FeatureDisabled.into());
            }
            if request.factor == Factor::Branch || principal.acting_for().is_some() {
                return Err(GeneralError::NotAllowed.into());
            }
            let own = principal.party();
            if request.party_id.is_some() && request.party_id != own {
                return Err(GeneralError::NotFound.into());
            }
            let device = principal.device().ok_or(GeneralError::NotAllowed)?;
            if device.assurance < Assurance::Al2 {
                return Err(OnboardingError::RemoteCheckNotPossible.into());
            }
            Ok(Linker {
                party: own,
                device: Some(device.id.to_string()),
                staff: Vec::new(),
                channel: "app",
            })
        }
        Caller::Staff => {
            admitted.demand(&[Approval::FourEyes, Approval::Reason])?;
            let signed = admitted.evidence().signed();
            let signed = signed.ok_or(GeneralError::NotAllowed)?;
            let first = signed.staff();
            let second = signed.second().filter(|second| *second != first);
            let second = second.ok_or(GeneralError::ApprovalRequired)?;
            if request.factor != Factor::Branch {
                return Err(Fault::invalid("factor"));
            }
            request
                .reason_code
                .as_ref()
                .ok_or(Fault::invalid("reason_code"))?;
            Ok(Linker {
                party: Some(request.party_id.ok_or(Fault::invalid("party_id"))?),
                device: None,
                staff: vec![first, second],
                channel: "ops",
            })
        }
        _ => Err(GeneralError::NotAllowed.into()),
    }
}

/// What a successful match gives.
struct Matched {
    id: ApplicationId,
    who: Linker,
    pack: Pack,
    customer: BankCustomer,
    level: String,
    phone: String,
    party: PartyId,
    /// The party is a customer already, so nothing is left to set up.
    customer_already: bool,
}

impl<P: Ports> OnboardingModule<P> {
    pub(crate) async fn link(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::LinkCustomer>,
        request: LinkCustomerRequest,
    ) -> Result<LinkCustomerResponse, Fault> {
        let who = linker(admitted, &request)?;
        let once = self.once(admitted, &request)?;
        if let Some(first) = self.first_of(ctx, &once).await? {
            return Ok(first);
        }
        let pack = self.pack().await?;
        let phone = request.phone.as_ref().ok_or(Fault::invalid("phone"))?;
        let phone = phone.reveal_for(&Within).clone();
        if !is_phone(&phone) {
            return Err(Fault::invalid("phone"));
        }
        let matched = self.matched(ctx, who, pack, phone, &request).await?;
        let (answer, id) = self.linked(ctx, &matched, &once).await?;
        self.advance(ctx, id).await?;
        Ok(answer)
    }

    /// The attempt is counted and kept before the bank is asked, so that guessing ends.
    async fn count_link(
        &self,
        ctx: &mut Context,
        pack: &Pack,
        keys: &[Vec<u8>],
    ) -> Result<(), Fault> {
        let day = pack.today.to_string();
        let max = pack.settings.max_attempts;
        self.boundaries.step_boundary(Boundary::new(
            "onboarding.linking",
            "count_link 1",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation("onboarding.LinkCustomer"), |tx| {
            let day = day.as_str();
            Box::pin(async move {
                for key in keys {
                    let params = (key.as_slice(), day, "link", max);
                    let counted = tx.optional::<CountAttempt>(params).await?;
                    if !counted.is_some_and(|c| c.0) {
                        return Err(OnboardingError::CheckLimit.into());
                    }
                }
                Ok::<_, Fault>(())
            })
        })
        .await
    }

    fn link_keys(
        &self,
        phone: &str,
        reference: Option<&str>,
        device: Option<&str>,
    ) -> Result<Vec<Vec<u8>>, Fault> {
        let given = [
            ("link-phone", Some(phone)),
            ("link-reference", reference),
            ("link-device", device),
        ];
        given
            .into_iter()
            .filter_map(|(label, value)| Some((label, value?)))
            .map(|(label, value)| {
                let hash = self.secrets.hash(label, &[value.as_bytes()])?;
                Ok(hash.as_bytes().to_vec())
            })
            .collect()
    }

    /// The bank data and the strong factor (`ONB-050`, `ONB-051`).
    async fn matched(
        &self,
        ctx: &mut Context,
        who: Linker,
        pack: Pack,
        phone: String,
        request: &LinkCustomerRequest,
    ) -> Result<Matched, Fault> {
        for staff in &who.staff {
            let party = who.party.ok_or(Fault::invalid("party_id"))?;
            match self.ports.related(*staff, party).await {
                Some(false) => {}
                Some(true) => return Err(GeneralError::NotAllowed.into()),
                None => return Err(Fault::unanswered()),
            }
        }
        let reference = request.bank_reference.as_ref();
        let reference = reference.map(|r| r.reveal_for(&Within).clone());
        let keys = self.link_keys(&phone, reference.as_deref(), who.device.as_deref())?;
        self.count_link(ctx, &pack, &keys).await?;
        let found = self
            .ports
            .find_customers(&phone, reference.as_deref())
            .await;
        let found = found.ok_or(Fault::unanswered())?;
        // One customer with this very number, or nothing.
        let customer = match <[BankCustomer; 1]>::try_from(found) {
            Ok([only]) => Some(only).filter(|c| c.phone == phone),
            Err(_) => None,
        };
        let proof = request
            .factor_proof
            .as_ref()
            .map(kit_contract::Token::as_str);
        let known = customer.as_ref().map(|c| c.reference.as_str());
        let proven = if who.staff.is_empty() {
            let answer = self.ports.factor(request.factor, proof, known).await;
            answer.ok_or(Fault::unanswered())?
        } else {
            true
        };
        let level = customer.as_ref().and_then(|c| {
            let class = pack.link_levels.iter().find(|l| l.0 == c.data_class);
            class
                .map(|l| l.1.clone())
                .filter(|l| pack.levels.contains(l))
        });
        let (true, Some(customer), Some(level)) = (proven, customer, level) else {
            return Err(OnboardingError::LinkNotPossible.into());
        };
        self.pass_link(ctx, &pack, &keys).await?;
        self.party_of(who, pack, customer, level, phone).await
    }

    async fn pass_link(
        &self,
        ctx: &mut Context,
        pack: &Pack,
        keys: &[Vec<u8>],
    ) -> Result<(), Fault> {
        let day = pack.today.to_string();
        self.boundaries.step_boundary(Boundary::new(
            "onboarding.linking",
            "pass_link 1",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation("onboarding.LinkCustomer"), |tx| {
            let day = day.as_str();
            Box::pin(async move {
                for key in keys {
                    let params = (key.as_slice(), day, "link");
                    tx.run::<PassAttempt>(params).await?;
                }
                Ok::<_, Fault>(())
            })
        })
        .await
    }

    /// The party of the link; nobody else may hold the identity that the bank names.
    async fn party_of(
        &self,
        who: Linker,
        pack: Pack,
        customer: BankCustomer,
        level: String,
        phone: String,
    ) -> Result<Matched, Fault> {
        let born = customer.identity.date_of_birth.as_str();
        if !of_age(&pack, OnboardingKind::LinkCustomer, born) {
            return Err(OnboardingError::AgeNotAllowed.into());
        }
        let id = ApplicationId::new(&*self.clock, &*self.random);
        let party = if let Some(party) = who.party {
            party
        } else {
            let made = self.ports.prospect(id, &customer.identity.name, born).await;
            made.ok_or(Fault::unanswered())?
        };
        let number = customer.identity.number.as_str();
        let holder = self.ports.holder_of(number, party).await;
        if holder.ok_or(Fault::unanswered())?.is_some() {
            return Err(OnboardingError::LinkNotPossible.into());
        }
        let have = self.ports.level_of(party).await;
        let have = have.ok_or(Fault::unanswered())?;
        Ok(Matched {
            id,
            customer_already: higher(&pack.levels, "level0", &have),
            who,
            pack,
            customer,
            level,
            phone,
            party,
        })
    }

    async fn linked(
        &self,
        ctx: &mut Context,
        matched: &Matched,
        once: &Once,
    ) -> Result<(LinkCustomerResponse, ApplicationId), Fault> {
        self.boundaries.step_boundary(Boundary::new(
            "onboarding.linking",
            "linked 1",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation("onboarding.LinkCustomer"), |tx| {
            Box::pin(async move {
                // The key first: a second request at once waits here and changes nothing.
                let first: Option<LinkCustomerResponse> = self.first_answer(tx, once).await?;
                if let Some(first) = first {
                    let id = first.application_id;
                    return Ok::<_, Fault>((first, id));
                }
                let id = self.link_application(tx, matched).await?;
                let app = lock_app(tx, id).await?.ok_or(Fault::Damaged("link"))?;
                let level = (app.state == OnboardingState::Completed)
                    .then(|| crate::app::code(&app.level))
                    .transpose()?;
                let answer = LinkCustomerResponse {
                    application_id: id,
                    state: app.state,
                    level,
                };
                self.keep_answer(tx, once, &answer).await?;
                Ok((answer, id))
            })
        })
        .await
    }

    /// The open link of the number, now for this phone, or a new one.
    async fn link_application(
        &self,
        tx: &mut Tx<'_>,
        matched: &Matched,
    ) -> Result<ApplicationId, Fault> {
        let hash = self.secrets.hash("phone", &[matched.phone.as_bytes()])?;
        let bank = matched.customer.reference.as_bytes();
        let bank_hash = self.secrets.hash("bank", &[bank])?;
        // A bank customer is linked once: the same party gets that link, nobody else anything.
        let linked = tx
            .optional::<FindLinked>((&bank_hash.as_bytes()[..],))
            .await?;
        if let Some((found, party)) = linked {
            if party != Some(matched.party.to_string()) {
                return Err(OnboardingError::LinkNotPossible.into());
            }
            return application_of(found);
        }
        let kind = OnboardingKind::LinkCustomer;
        let open = tx
            .optional::<FindOpen>((&hash.as_bytes()[..], kind.code()))
            .await?;
        if let Some((found,)) = open {
            let id = application_of(found)?;
            let mut app = lock_app(tx, id).await?.ok_or(Fault::Damaged("link"))?;
            if app.party != Some(matched.party) || app.has_run_out() {
                return Err(OnboardingError::LinkNotPossible.into());
            }
            app.device.clone_from(&matched.who.device);
            app.save(tx).await?;
            return Ok(id);
        }
        let id = matched.id;
        let sealed = self
            .secrets
            .seal(&format!("phone:{id}"), matched.phone.as_bytes())?;
        let holder = matched.party.to_string();
        let new = NewApplication {
            id,
            kind,
            acting: None,
            party: Some(&holder),
            phone: Some((&sealed, &hash.as_bytes()[..], masked(&matched.phone))),
            device: matched.who.device.as_deref(),
            level: &matched.level,
            channel: matched.who.channel,
        };
        if !self.add(tx, &matched.pack, new).await? {
            return Err(GeneralError::ChangedMeanwhile.into());
        }
        let reference = self.secrets.seal(&format!("bank:{id}"), bank)?;
        let params = (row(id), &bank_hash.as_bytes()[..], &*reference);
        tx.run::<SetLinked>(params).await?;
        self.enter(tx, matched, id).await?;
        Ok(id)
    }

    /// The number is proven by the factor. A customer goes to the checks at once; a new one
    /// first accepts the terms.
    async fn enter(
        &self,
        tx: &mut Tx<'_>,
        matched: &Matched,
        id: ApplicationId,
    ) -> Result<(), Fault> {
        let lifetime = matched.pack.settings.application_lifetime;
        let none: Option<&[u8]> = None;
        let params = (row(id), "phone", "done", none, lifetime);
        tx.run::<PutStep>(params).await?;
        let mut app = lock_app(tx, id).await?.ok_or(Fault::Damaged("link"))?;
        app.state = OnboardingState::Collecting;
        if !matched.customer_already {
            app.identity = Some(self.identity_hash(&matched.customer.identity.number)?);
        }
        app.save(tx).await?;
        let journey = stored_journey(tx, &app).await?;
        let done = steps(tx, id).await?;
        let waiting = journey
            .iter()
            .any(|s| !s.optional && s.code.as_str() == "terms" && !is_done(&done, "terms"));
        if matched.customer_already || !waiting {
            app.state = OnboardingState::Checking;
            app.save(tx).await?;
        }
        Ok(())
    }

    /// The customer number of the bank goes into the record of the party (`ONB-052`).
    pub(crate) async fn record_link(&self, app: &App, party: PartyId) -> Result<Option<()>, Fault> {
        let Some(sealed) = &app.bank else {
            return Ok(Some(()));
        };
        let reference = self
            .secrets
            .open_text(&format!("bank:{}", app.id), sealed)?;
        Ok(self.ports.record_bank_reference(party, &reference).await)
    }
}
