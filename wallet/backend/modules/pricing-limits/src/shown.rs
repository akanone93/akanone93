// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The fee list in the words of the interface.

use crate::interface::{
    PricingBand, PricingCharge, PricingCondition, PricingFeeList, PricingFeeRule, PricingTax,
};
use crate::serve::Fault;
use crate::{BandValue, Charge, Condition, FeeList, FeeListTax, Tariff, TariffKind, TaxValue};

fn text(value: impl AsRef<str>) -> Result<kit_contract::Code, Fault> {
    kit_contract::Code::parse(value.as_ref()).map_err(|_| Fault::DAMAGED)
}

fn node(op: &str) -> Result<PricingCondition, Fault> {
    Ok(PricingCondition {
        op: text(op)?,
        parts: Vec::new(),
        field: None,
        values: Vec::new(),
        from: None,
        to: None,
    })
}

fn condition(when: &Condition) -> Result<PricingCondition, Fault> {
    let parts = |op, list: &[Condition]| {
        let mut found = node(op)?;
        found.parts = list.iter().map(condition).collect::<Result<_, _>>()?;
        Ok::<_, Fault>(found)
    };
    match when {
        Condition::All(list) => parts("all", list),
        Condition::Any(list) => parts("any", list),
        Condition::Not(one) => parts("not", core::slice::from_ref(one)),
        Condition::Is(field, values) => {
            let mut found = node("is")?;
            found.field = Some(text(field.as_str())?);
            found.values = values
                .iter()
                .map(|v| text(v.as_str()))
                .collect::<Result<_, _>>()?;
            Ok(found)
        }
        Condition::Between(field, from, to) => {
            let mut found = node("between")?;
            found.field = Some(text(format!("{field:?}").to_ascii_lowercase())?);
            (found.from, found.to) = (*from, *to);
            Ok(found)
        }
    }
}

fn band(up_to: Option<i64>, value: &BandValue) -> PricingBand {
    let (fixed, share_ppm) = match value {
        BandValue::Fixed(units) => (*units, 0),
        BandValue::Share(share) => (0, share_of(*share)),
    };
    PricingBand {
        up_to,
        fixed,
        share_ppm,
    }
}

fn bands(tariff: &Tariff) -> Vec<PricingBand> {
    match &tariff.kind {
        TariffKind::Fixed(units) => vec![band(None, &BandValue::Fixed(*units))],
        TariffKind::Share(share) => vec![band(None, &BandValue::Share(*share))],
        TariffKind::Bands(list) => list.iter().map(|b| band(b.to, &b.value)).collect(),
    }
}

fn tax(tax: FeeListTax) -> Result<PricingTax, Fault> {
    let (share_ppm, fixed) = match tax.value {
        TaxValue::Share(share) => (share_of(share), Vec::new()),
        TaxValue::Fixed(amounts) => (0, amounts),
    };
    Ok(PricingTax {
        text_key: text(&tax.text_key)?,
        place: text(tax.place.as_str())?,
        condition: condition(&tax.when)?,
        share_ppm,
        fixed,
        threshold: tax.threshold,
        base: text(format!("{:?}", tax.base).to_ascii_lowercase())?,
        payer: text(format!("{:?}", tax.payer).to_ascii_lowercase())?,
    })
}

/// One list with every rule and tax.
pub(crate) fn list(list: FeeList) -> Result<PricingFeeList, Fault> {
    let mut rules = Vec::new();
    for entry in &list.entries {
        let currency = entry.currency;
        let money = |units| kit_money::Money::new(currency, units);
        let charge = |c: &Charge| {
            Ok::<_, Fault>(PricingCharge {
                code: text(c.code.as_str())?,
                payer: text(format!("{:?}", c.payer).to_ascii_lowercase())?,
                bands: bands(&c.tariff),
                minimum: c.tariff.minimum.map(money),
                maximum: c.tariff.maximum.map(money),
            })
        };
        rules.push(PricingFeeRule {
            text_key: text(&entry.text_key)?,
            currency,
            condition: condition(&entry.when)?,
            charges: entry.charges.iter().map(charge).collect::<Result<_, _>>()?,
        });
    }
    Ok(PricingFeeList {
        code: text(list.code.as_str())?,
        version: list.version,
        effective_from: list.effective_from,
        rules,
        taxes: list.taxes.into_iter().map(tax).collect::<Result<_, _>>()?,
    })
}

fn share_of(share: kit_money::Ppm) -> u32 {
    u32::try_from(share.parts()).unwrap_or_default()
}
