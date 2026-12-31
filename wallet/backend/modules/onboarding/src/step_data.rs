// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The typed data of a step that has no check.

use kit_contract::Wire;

use crate::OnboardingStepData;
use crate::fault::Fault;
use crate::ports::Pack;

/// The data of a step that has no check, as it is stored. A consent is only what the applicant
/// sent; nothing is added (`ONB-042`).
pub(crate) fn written(pack: &Pack, step: &str, data: &OnboardingStepData) -> Result<String, Fault> {
    use OnboardingStepData as D;
    let value = match (step, data) {
        ("language", D::Language(x)) => {
            if !pack.languages.iter().any(|l| l == x.language.as_str()) {
                return Err(Fault::invalid("language"));
            }
            x.write()
        }
        ("terms", D::Terms(x)) => {
            if x.terms_version.as_str() != pack.terms_version {
                return Err(Fault::invalid("terms_version"));
            }
            x.write()
        }
        ("consents", D::Consents(x)) => {
            let known = |p: &kit_contract::Code| pack.purposes.iter().any(|k| k == p.as_str());
            if !x.purposes.iter().all(known) {
                return Err(Fault::invalid("purposes"));
            }
            x.write()
        }
        ("address", D::Address(x)) => x.write(),
        ("occupation_funds", D::OccupationFunds(x)) => x.write(),
        ("tax_residence", D::TaxResidence(x)) => x.write(),
        _ => return Err(Fault::invalid("data")),
    };
    Ok(value.to_string())
}
