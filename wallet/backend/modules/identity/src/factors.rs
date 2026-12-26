// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Ways of proof that the pack forbids (`IDN-131`, `authentication.factorsForbidden`): none of
//! them is offered or accepted, and a pack that leaves a purpose without a way is refused at
//! its check.

use crate::module::SignIn;
use crate::sets::NEW_PHONE;
use crate::{IdentityMethod, IdentityProofKind as Kind};

/// The words for ways of proof that a pack may forbid.
pub const WAYS: [&str; 7] = [
    "pin", "device", "face", "sms_code", "passkey", "document", "branch",
];

/// The sets of `identity.md` §4.6 for each case of a recovery.
const RECOVERY: [&[&[Kind]]; 8] = [
    NEW_PHONE.as_slice(),
    &[
        &[Kind::Branch],
        &[Kind::Agent, Kind::Number],
        &[Kind::Linked, Kind::Number, Kind::Face],
    ],
    &[
        &[Kind::OwnPhone, Kind::Face],
        &[Kind::OwnPhone, Kind::Wait],
        &[Kind::OwnPhone, Kind::Agent],
        &[Kind::Branch],
    ],
    &[&[Kind::Branch], &[Kind::Agent, Kind::Number, Kind::Wait]],
    &[
        &[Kind::Branch, Kind::Number],
        &[Kind::Branch, Kind::Wait],
        &[Kind::Agent, Kind::Number, Kind::Face, Kind::Wait],
    ],
    &[
        &[Kind::Branch, Kind::Pin],
        &[Kind::Branch, Kind::Wait],
        &[Kind::Agent, Kind::Pin, Kind::Wait],
    ],
    &[
        &[Kind::Branch],
        &[Kind::Agent, Kind::Pin],
        &[Kind::Face, Kind::Pin],
    ],
    &[
        &[Kind::Branch, Kind::Review],
        &[Kind::Agent, Kind::Pin, Kind::Review],
        &[Kind::Face, Kind::Pin, Kind::Review],
    ],
];

impl<P, O> SignIn<P, O> {
    /// The methods of an approval that the pack permits.
    pub(crate) fn permitted_methods(&self) -> Vec<IdentityMethod> {
        let forbidden = self.settings.factors_forbidden;
        let methods = [
            (IdentityMethod::ApprovalKey, "device"),
            (IdentityMethod::Pin, "pin"),
        ];
        let permitted = methods.iter().filter(|(_, way)| permits(forbidden, way));
        permitted.map(|(method, _)| *method).collect()
    }
}

/// The ways that the pack forbids, as its check has accepted them. Only the check makes one,
/// so no refused list reaches the sign-in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Forbidden(u8);

impl Forbidden {
    fn has(self, way: &str) -> bool {
        WAYS.iter()
            .enumerate()
            .any(|(at, known)| *known == way && self.0 & 1_u8.wrapping_shl(bit(at)) != 0)
    }
}

fn bit(at: usize) -> u32 {
    u32::try_from(at).unwrap_or(0)
}

/// Whether no word of the pack forbids this way.
pub(crate) fn permits(forbidden: Forbidden, way: &str) -> bool {
    !forbidden.has(way)
}

/// Whether this proof may be offered and accepted. A confirmation in a branch or by an agent
/// stands on a document that was compared.
pub(crate) fn kind_permitted(forbidden: Forbidden, kind: Kind) -> bool {
    let ways: &[&str] = match kind {
        Kind::Pin => &["pin"],
        Kind::OwnPhone | Kind::OldPhone => &["device"],
        Kind::Face => &["face"],
        Kind::Number => &["sms_code"],
        Kind::Branch => &["branch", "document"],
        Kind::Agent => &["document"],
        Kind::Linked | Kind::Wait | Kind::Review => &[],
    };
    ways.iter().all(|way| permits(forbidden, way))
}

/// Whether every proof of this set may be given.
pub(crate) fn set_permitted(forbidden: Forbidden, set: &[Kind]) -> bool {
    set.iter().all(|kind| kind_permitted(forbidden, *kind))
}

/// The check of a pack: the ways it forbids, or the purpose that would have no permitted way,
/// or that a word is not known.
///
/// # Errors
/// `unknown_way`, `sign_in`, `approval`, `enrolment` or `recovery`.
pub fn check_factors(words: &[String]) -> Result<Forbidden, &'static str> {
    let mut mask = 0_u8;
    for word in words {
        let at = WAYS.iter().position(|way| *way == word.as_str());
        mask |= 1_u8.wrapping_shl(bit(at.ok_or("unknown_way")?));
    }
    let forbidden = Forbidden(mask);
    // Sign-in and approval take the same two ways.
    if !(permits(forbidden, "pin") || permits(forbidden, "device")) {
        return Err("sign_in");
    }
    // `approve+` needs two different proofs, and the question of a browser and the yes of a
    // guardian are answered with the approval key alone: without the phone's own key there is
    // no other way for them.
    if !permits(forbidden, "device") {
        return Err("approval");
    }
    let some = |sets: &[&[Kind]]| sets.iter().any(|set| set_permitted(forbidden, set));
    if !some(&NEW_PHONE) {
        return Err("enrolment");
    }
    if !RECOVERY.iter().all(|sets| some(sets)) {
        return Err("recovery");
    }
    Ok(forbidden)
}

#[cfg(test)]
mod tests {
    use super::{Kind, check_factors, kind_permitted};

    fn words(list: &[&str]) -> Vec<String> {
        list.iter().map(|w| (*w).to_owned()).collect()
    }

    // Verifies: IDN-131.
    #[test]
    fn a_pack_that_leaves_a_purpose_without_a_way_is_refused() {
        assert!(check_factors(&[]).is_ok());
        assert!(check_factors(&words(&["sms_code"])).is_ok());
        assert_eq!(check_factors(&words(&["sms"])), Err("unknown_way"));
        assert_eq!(check_factors(&words(&["pin", "device"])), Err("sign_in"));
        assert_eq!(check_factors(&words(&["pin"])), Err("enrolment"));
        assert_eq!(check_factors(&words(&["device"])), Err("approval"));
        // Each way that may be forbidden alone leaves every purpose a way.
        for way in ["face", "sms_code", "passkey", "branch"] {
            assert!(check_factors(&words(&[way])).is_ok(), "{way}");
        }
        let only = words(&["document", "face"]);
        assert_eq!(check_factors(&only), Err("recovery"));
        for kind in Kind::ALL {
            let all = super::Forbidden(u8::MAX);
            let additional = matches!(kind, Kind::Linked | Kind::Wait | Kind::Review);
            assert_eq!(kind_permitted(all, *kind), additional, "{kind:?}");
        }
    }
}
