// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Callers for tests: with everything that a declaration asks for, or with one thing less. In a
//! program only the request layer builds evidence, from proofs that it has checked.

use kit_ids::{ApprovalId, CellId, DeviceId, Instant, PartyId, SessionId, StaffId};

use crate::{
    Access, ActingFor, Admitted, Approval, Approved, Assurance, Call, Caller, Channel, Code,
    Declared, Device, EntityRef, Hash, Module, Operation, PAYMENTS, PersonalText, Principal,
    Session, Signed, Strength, UuidText, acts,
};

/// The person of every sample that a person outside the staff asks.
pub const PERSON: &str = "pty_01jv000000e00800000000000a";
/// Somebody else.
pub const OTHER_PERSON: &str = "pty_01jv000000e00800000000000g";
/// The person of the staff of every sample that staff ask.
pub const STAFF: &str = "stf_01jv000000e00800000000000b";
/// Another person of the staff.
pub const OTHER_STAFF: &str = "stf_01jv000000e00800000000000h";
/// The company, shop or outlet for which a person acts.
pub const COMPANY: &str = "pty_01jv000000e00800000000000j";

const SECOND_STAFF: &str = "stf_01jv000000e00800000000000k";
const CELL: &str = "cel_01jv000000e00800000000000c";
const DEVICE: &str = "dev_01jv000000e00800000000000d";
const SESSION: &str = "ses_01jv000000e00800000000000e";
const APPROVAL: &str = "apr_01jv000000e00800000000000f";
const KEY: &str = "00000000-0000-4000-8000-000000000001";
const DIGEST: &str = "0000000000000000000000000000000000000000000000000000000000000000";
/// Far enough away for every test, in milliseconds since 1970: the year 2100.
const DEADLINE: i64 = 4_102_444_800_000;

/// One thing that a caller leaves out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Less {
    /// The sign-in.
    SignIn,
    /// The right act: something else was confirmed.
    Act,
    /// Every permission of staff, or every right of a person who acts for a company.
    Right,
    /// The feature is off.
    Feature,
    /// The level of the device.
    Device,
    /// The key of the intention.
    Key,
}

/// A caller of one operation, with everything that its declaration asks for.
#[derive(Clone, Debug)]
pub struct Ask {
    operation: &'static Operation,
    caller: Caller,
    approval: Vec<Approval>,
    module: Option<Module>,
    passes: &'static [&'static str],
    connector: String,
    another: bool,
    only: Option<&'static str>,
    wider: Option<&'static str>,
    less: Option<Less>,
}

impl Ask {
    /// The first caller of this kind that the declaration names, with the lightest approval;
    /// nothing for a kind that it does not name.
    #[must_use]
    pub fn new(operation: &'static Operation, caller: Caller) -> Option<Self> {
        let named = operation.access.iter().find(|a| a.caller == caller)?;
        Some(Self::by(operation, named))
    }

    /// The caller of one line of the declaration.
    #[must_use]
    pub fn by(operation: &'static Operation, access: &Access) -> Self {
        let connector = access.connectors.first().copied().unwrap_or("sample");
        Self {
            operation,
            caller: access.caller,
            approval: access.needs.to_vec(),
            module: access.modules.first().copied(),
            passes: access.passes,
            connector: connector.to_owned(),
            another: false,
            only: None,
            wider: None,
            less: None,
        }
    }

    /// A caller of a kind that the declaration does not name.
    #[must_use]
    pub fn stranger(operation: &'static Operation, caller: Caller) -> Self {
        let approval = match caller {
            Caller::Staff => vec![Approval::Permission],
            _ if caller.is_person() => vec![Approval::Session],
            _ => vec![Approval::None],
        };
        Self {
            operation,
            caller,
            approval,
            module: Module::ALL.first().copied(),
            passes: &[],
            connector: "sample".to_owned(),
            another: false,
            only: None,
            wider: None,
            less: None,
        }
    }

    /// The same caller with this approval.
    #[must_use]
    pub fn showing(mut self, approval: &[Approval]) -> Self {
        self.approval = approval.to_vec();
        self
    }

    /// The same kind of caller, but another one.
    #[must_use]
    pub const fn another(mut self) -> Self {
        self.another = true;
        self
    }

    /// The same caller with only this permission or right.
    #[must_use]
    pub const fn holding(mut self, name: &'static str) -> Self {
        self.only = Some(name);
        self
    }

    /// The same session with this permission or right besides, whether or not the declaration
    /// names it.
    #[must_use]
    pub const fn holding_also(mut self, name: &'static str) -> Self {
        self.wider = Some(name);
        self
    }

    /// The same request of this module.
    #[must_use]
    pub const fn from_module(mut self, module: Module) -> Self {
        self.module = Some(module);
        self
    }

    /// The same request of this connector.
    #[must_use]
    pub fn from_connector(mut self, name: &str) -> Self {
        name.clone_into(&mut self.connector);
        self
    }

    /// The same caller without one thing.
    #[must_use]
    pub const fn without(mut self, less: Less) -> Self {
        self.less = Some(less);
        self
    }

    /// The kind of caller.
    #[must_use]
    pub const fn caller(&self) -> Caller {
        self.caller
    }

    /// The call.
    #[must_use]
    pub fn call(&self) -> Option<Call> {
        let deadline = Instant::from_unix_millis(DEADLINE).ok()?;
        let mut call = Call::new(self.principal()?, deadline);
        if self.less != Some(Less::Key) {
            call = call.with_key(UuidText::parse(KEY).ok()?);
        }
        if self.less != Some(Less::Feature) {
            call = call.with_features([self.operation.feature]);
        }
        Some(call)
    }

    fn principal(&self) -> Option<Principal> {
        let cell = CellId::parse(CELL).ok()?;
        match self.caller {
            Caller::System => {
                let module = self.module?;
                let purpose = module.purposes().first()?;
                let principal = Principal::module(cell, module, purpose)?;
                let principal = match self.approved() {
                    Some(approved) => principal.handing_on(PartyId::parse(PERSON).ok()?, approved),
                    None => principal,
                };
                self.with_pass(principal, module)
            }
            Caller::Connector if self.another => Some(Principal::connector(cell, "another")),
            Caller::Connector => Some(Principal::connector(cell, &self.connector)),
            Caller::Public => Some(Principal::public(cell, Channel::App)),
            Caller::Staff => Some(Principal::staff(cell, self.signed()?)),
            role => self.person(cell, role),
        }
    }

    /// A module that is called with the session of a person, with the pass of its own
    /// operation where the declaration names passes.
    fn with_pass(&self, principal: Principal, module: Module) -> Option<Principal> {
        if self.approval != [Approval::Session] || self.less == Some(Less::SignIn) {
            return Some(principal);
        }
        let role = match module {
            Module::Merchants => Caller::Merchant,
            Module::Agents => Caller::Agent,
            // An outlet is asked only for whoever serves there.
            _ if self.operation.full_name.starts_with("agent.") => Caller::Agent,
            _ => Caller::Customer,
        };
        let principal = principal.for_person(self.session()?, role, None)?;
        let principal = principal.signed_in_at(Channel::App).on_device(Device {
            id: DeviceId::parse(DEVICE).ok()?,
            assurance: Assurance::Al3,
        });
        let own = |name: &&&str| {
            name.split_once('.').map(|(package, _)| package) == Some(module.package())
        };
        match self.passes.iter().find(own) {
            Some(name) => principal.under(name),
            None => Some(principal),
        }
    }

    fn person(&self, cell: CellId, role: Caller) -> Option<Principal> {
        let open = self.approval == [Approval::None] && !self.another;
        let principal = if open || self.less == Some(Less::SignIn) {
            Principal::nobody(cell, Channel::App, role)?
        } else {
            Principal::person(cell, Channel::App, role, self.session()?, self.approved())?
        };
        let assurance = match self.less {
            Some(Less::Device) => Assurance::Al0,
            _ => Assurance::Al3,
        };
        let id = DeviceId::parse(DEVICE).ok()?;
        let principal = principal.on_device(Device { id, assurance });
        Some(if role.acts_for_another() {
            principal.acting(self.acting_for()?)
        } else {
            principal
        })
    }

    fn session(&self) -> Option<Session> {
        let person = if self.another { OTHER_PERSON } else { PERSON };
        let id = SessionId::parse(SESSION).ok()?;
        let party = PartyId::parse(person).ok()?;
        Some(Session::proven(id, party, Hash::parse(DIGEST).ok()?))
    }

    fn approved(&self) -> Option<Approved> {
        let strength = if self.approval.contains(&Approval::ApprovePlus) {
            Strength::ApprovePlus
        } else if self.approval.contains(&Approval::Approve) {
            Strength::Approve
        } else {
            return None;
        };
        let act = match self.operation.acts.first().copied() {
            Some(act) if self.less != Some(Less::Act) => act,
            _ => "another_act",
        };
        let act = if act == acts::PAYMENT {
            PAYMENTS.first().copied()?
        } else {
            act
        };
        let id = ApprovalId::parse(APPROVAL).ok()?;
        let content = Hash::parse(DIGEST).ok()?;
        Some(Approved::proven(
            id,
            strength,
            Code::parse(act).ok()?,
            content,
        ))
    }

    fn signed(&self) -> Option<Signed> {
        let person = if self.another { OTHER_STAFF } else { STAFF };
        let mut granted = self.held(self.operation.of_staff());
        granted.extend(self.wider.and_then(|name| Code::parse(name).ok()));
        let mut signed = Signed::proven(StaffId::parse(person).ok()?, granted);
        if self.approval.contains(&Approval::FourEyes) {
            signed = signed.proven_twice(StaffId::parse(SECOND_STAFF).ok()?)?;
        }
        if self.approval.contains(&Approval::Reason) {
            signed = signed.with_reason(PersonalText::new("a reason".to_owned()));
        }
        Some(signed)
    }

    fn acting_for(&self) -> Option<ActingFor> {
        let mut rights = self.held(self.operation.of_others());
        rights.extend(self.wider.and_then(|name| Code::parse(name).ok()));
        Some(ActingFor::proven(EntityRef::parse(COMPANY).ok()?, rights))
    }

    /// The names that the caller holds: all, those of [`holding`](Self::holding), or none.
    fn held(&self, names: impl Iterator<Item = &'static str>) -> Vec<Code> {
        let own = |name: &&str| self.only.is_none_or(|only| only == *name);
        let names = names.filter(own).filter(|_| self.less != Some(Less::Right));
        names.filter_map(|name| Code::parse(name).ok()).collect()
    }
}

/// An admitted call of the first caller of this kind, with the lightest approval; nothing for a
/// kind that the declaration does not name.
#[must_use]
pub fn admitted<O: Declared>(caller: Caller) -> Option<Admitted<O>> {
    Admitted::check(&Ask::new(O::OPERATION, caller)?.call()?).ok()
}
