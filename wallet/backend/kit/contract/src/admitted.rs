// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What is refused before a module is asked, and the proof that this was checked.

use core::fmt;
use core::marker::PhantomData;

use kit_errors::GeneralError;
use kit_ids::Instant;

use crate::{
    Access, ActingFor, Approval, Assurance, Call, Caller, Evidence, Operation, Principal, UuidText,
    Wire,
};

/// An operation as a type, with its declaration and its messages.
pub trait Declared: 'static {
    /// The declaration.
    const OPERATION: &'static Operation;
    /// What is asked.
    type Request: Wire + Send + Sync;
    /// What is answered.
    type Answer: Wire + Send + Sync;
}

/// A call that has passed the check of the declaration of the operation `O`. Every function of
/// an interface takes one, and [`check`](Self::check) is the only way to get one, so that no
/// module can be asked around the check.
///
/// ```compile_fail
/// # use kit_contract::{Admitted, Call, Declared};
/// fn around<O: Declared>(call: Call) -> Admitted<O> {
///     Admitted { call, access: O::OPERATION.access.first().unwrap(), operation: core::marker::PhantomData }
/// }
/// ```
pub struct Admitted<O> {
    call: Call,
    access: &'static Access,
    operation: PhantomData<fn() -> O>,
}

/// The place in which the first answer to a key is kept: principal, operation and key.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Scope {
    /// Kind and name of the caller, and for whom it acts.
    pub principal: String,
    /// The operation with its package.
    pub operation: &'static str,
    /// The key of the intention.
    pub key: String,
}

impl<O: Declared> Admitted<O> {
    /// Checks a call against the declaration. An operation that is open to the public learns
    /// nothing of who asks, also when the person has signed in.
    ///
    /// # Errors
    /// - `WLT-0005` for a caller, module or connector that the declaration does not name, and
    ///   without one of the declared permissions or rights;
    /// - `WLT-0003` for a person who has not signed in;
    /// - `WLT-0013` while the feature is off;
    /// - `WLT-0015` for a device of a person below the declared level;
    /// - `WLT-0012` without the lightest approval of the declaration, or with an approval of
    ///   another act;
    /// - `WLT-0002` for a change without a key.
    pub fn check(call: &Call) -> Result<Self, GeneralError> {
        let operation = O::OPERATION;
        let access = access(operation, call.principal())?;
        let call = if access.caller == Caller::Public {
            // The scanned-code sign-in alone learns which browser key signed, as checked
            // by the request layer.
            let scanned = operation.full_name == "identity.CompleteSignIn";
            call.clone().anonymous(scanned)
        } else {
            call.clone()
        };
        let principal = call.principal();
        let evidence = principal.evidence();
        granted(operation, access, principal)?;
        if !operation.feature.is_empty() && !call.has_feature(operation.feature) {
            return Err(GeneralError::FeatureDisabled);
        }
        let level = principal.device().map_or(Assurance::Al0, |d| d.assurance);
        if access.caller.is_person() && level < operation.assurance {
            return Err(GeneralError::AssuranceTooLow);
        }
        // A row of a module that asks for the session asks for the person's pass.
        if access.caller == Caller::System
            && access.needs == [Approval::Session]
            && evidence.session().is_none()
        {
            return Err(GeneralError::NotAuthenticated);
        }
        shown(operation, evidence, access.needs)?;
        if operation.changes() && call.key().is_none() {
            let field = "idempotency_key";
            return Err(GeneralError::InvalidRequest { field });
        }
        Ok(Self {
            call,
            access,
            operation: PhantomData,
        })
    }

    /// Demands one of the heavier approvals that the declaration names for this caller. The
    /// module asks for it when it has seen the content.
    ///
    /// # Errors
    /// `WLT-0012` if the caller has shown less, if the approval is for another act, and for an
    /// approval that the declaration does not name for this caller.
    pub fn demand(&self, approval: &[Approval]) -> Result<(), GeneralError> {
        let same = |needs: &[Approval]| {
            needs.len() == approval.len() && approval.iter().all(|word| needs.contains(word))
        };
        let named = same(self.access.needs) || self.access.heavier.iter().any(|h| same(h.needs));
        if !named {
            return Err(GeneralError::ApprovalRequired);
        }
        shown(O::OPERATION, self.evidence(), approval)
    }

    /// For whom the call is handled.
    #[must_use]
    pub const fn principal(&self) -> &Principal {
        self.call.principal()
    }

    /// The moment after which nobody waits for the answer.
    #[must_use]
    pub const fn deadline(&self) -> Instant {
        self.call.deadline()
    }

    /// The key of the intention; always there for an operation that changes something.
    #[must_use]
    pub const fn key(&self) -> Option<&UuidText> {
        self.call.key()
    }

    /// The keyed hash of the network address, if the program at the edge gave one.
    #[must_use]
    pub const fn network(&self) -> Option<&crate::Hash> {
        self.call.network()
    }

    /// What the caller has shown.
    #[must_use]
    pub const fn evidence(&self) -> &Evidence {
        self.call.principal().evidence()
    }

    /// Which of the declared permissions or rights the caller holds. Several can open one
    /// operation; the module then compares them with the content.
    #[must_use]
    pub fn held(&self) -> Vec<&'static str> {
        held(O::OPERATION, self.principal())
    }

    /// Which of the widening permissions or rights of the declaration the signed session
    /// holds. None of them opens the operation; without one the module answers less.
    #[must_use]
    pub fn widened(&self) -> Vec<&'static str> {
        let principal = self.principal();
        let widening = self.access.widening.iter().copied();
        let of_staff = |name: &&str| name.starts_with("wallet.");
        match (principal.evidence().signed(), principal.acting_for()) {
            (Some(signed), _) => widening
                .filter(|n| of_staff(n) && signed.holds(n))
                .collect(),
            (None, Some(whom)) => widening.filter(|n| !of_staff(n) && whom.holds(n)).collect(),
            (None, None) => Vec::new(),
        }
    }

    /// Whether the caller holds this permission or right, which the declaration must name, to
    /// open the operation or to widen its answer.
    #[must_use]
    pub fn holds(&self, name: &str) -> bool {
        self.held().contains(&name) || self.widened().contains(&name)
    }

    /// Where the first answer to the key is kept; nothing without a key.
    #[must_use]
    pub fn scope(&self) -> Option<Scope> {
        let principal = self.principal();
        let whom = principal.acting_for().map(ActingFor::whom);
        let mut whom = whom.map_or_else(String::new, |whom| format!(" for {whom}"));
        // A module on behalf of a person keeps the answers of each person apart.
        let behalf = principal.calling_module().and(principal.party());
        if let Some(party) = behalf {
            whom = format!(" by {party}{whom}");
        }
        self.key().map(|key| Scope {
            principal: format!("{} {}{whom}", principal.caller().word(), principal.name()),
            operation: O::OPERATION.stored_name(),
            key: key.to_string(),
        })
    }
}

impl<O: Declared> fmt::Debug for Admitted<O> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "Admitted({}, {:?})",
            O::OPERATION.full_name,
            self.access.caller
        )
    }
}

/// The line of the declaration that lets this principal in.
fn access(
    operation: &'static Operation,
    principal: &Principal,
) -> Result<&'static Access, GeneralError> {
    let caller = principal.caller();
    let own = operation.access.iter().find(|access| match caller {
        Caller::System => {
            let module = principal.calling_module();
            access.caller == caller && module.is_some_and(|m| access.modules.contains(&m))
        }
        Caller::Connector => {
            let any = access.connectors.is_empty();
            let named = || access.connectors.contains(&principal.name().as_str());
            access.caller == caller && (any || named())
        }
        _ => access.caller == caller,
    });
    let public = || {
        let open = |access: &&Access| access.caller == Caller::Public;
        operation
            .access
            .iter()
            .find(open)
            .filter(|_| caller.is_person())
    };
    own.or_else(public).ok_or(GeneralError::NotAllowed)
}

/// The names of the declaration that this caller holds.
fn held(operation: &Operation, principal: &Principal) -> Vec<&'static str> {
    match (principal.evidence().signed(), principal.acting_for()) {
        (Some(signed), _) => operation.of_staff().filter(|n| signed.holds(n)).collect(),
        (None, Some(whom)) => operation.of_others().filter(|n| whom.holds(n)).collect(),
        (None, None) => Vec::new(),
    }
}

/// One permission of staff, or one right of a person who acts for a company or a shop. What no
/// row of their tables names is closed to them (BUS-019, MER-016). A partner's program needs one
/// where the declaration names any. For a customer who acts for a child the module asks
/// `party.CheckRight` itself, since no table of rights speaks of children. Staff need no
/// permission only for an operation that asks for nothing but the session and names none: the
/// row of the module document for every person signed in.
fn granted(
    operation: &Operation,
    access: &Access,
    principal: &Principal,
) -> Result<(), GeneralError> {
    let caller = principal.caller();
    let acts = match caller {
        Caller::Business | Caller::Merchant => true,
        Caller::Partner => operation.of_others().next().is_some(),
        _ => false,
    };
    let signed_in = access.needs == [Approval::Session] && operation.of_staff().next().is_none();
    let needed = caller == Caller::Staff && !signed_in || acts;
    if needed && held(operation, principal).is_empty() {
        return Err(GeneralError::NotAllowed);
    }
    Ok(())
}

/// The approval, with the right act where a person confirms something.
fn shown(
    operation: &Operation,
    evidence: &Evidence,
    needs: &[Approval],
) -> Result<(), GeneralError> {
    let confirms = |word: &Approval| matches!(word, Approval::Approve | Approval::ApprovePlus);
    let signs_in = |word: &Approval| *word == Approval::Session || confirms(word);
    let handed_on = matches!(evidence, Evidence::HandedOn(..));
    // The signature of a person of the staff is that person's sign-in where nothing else is asked.
    let staff = needs == [Approval::Session] && evidence.signed().is_some();
    if needs.iter().any(signs_in) && evidence.session().is_none() && !staff && !handed_on {
        return Err(if operation.confirmation.is_empty() {
            GeneralError::NotAuthenticated
        } else {
            GeneralError::ApprovalRequired
        });
    }
    let act = evidence.approval().map(|approved| approved.act().as_str());
    let right_act = !needs.iter().any(confirms) || act.is_some_and(|act| operation.accepts(act));
    if evidence.meets(needs) && right_act {
        Ok(())
    } else {
        Err(GeneralError::ApprovalRequired)
    }
}
