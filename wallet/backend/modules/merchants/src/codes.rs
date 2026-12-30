// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The pictures of codes, in the format of the country (MER-030), and what a code names.

use kit_db::Tx;
use kit_ids::{
    CameraCode, Clock, CodeForm, PaymentLinkId, QrCodeId, Random, ScannedCode, ShortNumber,
    TillPayment, TillPicture, TillTarget,
};
use kit_money::Currency;
use serde_json::{Value, json};

use crate::core::{parse, read, text};
use crate::fault::{DAMAGED, Fault};
use crate::queries::Picture;
use crate::{MerchantError, Values};

/// The longest name in a picture.
const NAME: usize = 25;

/// Printable ASCII of a name; whatever has none shows the number of the till instead.
fn plain(name: Option<&str>, other: &str) -> String {
    let kept = |text: &str| -> String {
        let shown = text.chars().filter(|c| c.is_ascii_graphic() || *c == ' ');
        shown.take(NAME).collect::<String>().trim().to_owned()
    };
    let name = name.map_or_else(String::new, kept);
    if name.is_empty() { kept(other) } else { name }
}

/// The text of a picture. `about` comes from the database, `code` is the code as the caller gets it.
pub(crate) fn content(values: &Values, about: &Value, code: &Value) -> Result<String, Fault> {
    let id = text(code, "id")?;
    let target = match QrCodeId::parse(id) {
        Ok(id) => TillTarget::QrCode(id),
        Err(_) => TillTarget::PaymentLink(PaymentLinkId::parse(id).map_err(|_| DAMAGED)?),
    };
    let number = about.get("number").and_then(Value::as_str);
    let payment = match code.get("amount") {
        None => {
            let currency = Currency::parse(text(about, "currency")?).map_err(|_| DAMAGED)?;
            TillPayment::Poster(currency)
        }
        Some(amount) => {
            let amount: kit_money::Money = read(amount.clone())?;
            let reference = code.get("reference").and_then(Value::as_str);
            TillPayment::Once {
                amount: amount.require_positive().map_err(|_| DAMAGED)?,
                // Without one of the shop, the end of the ID stands there.
                reference: plain(reference, id.rsplit('_').next().unwrap_or(id)),
            }
        }
    };
    let picture = TillPicture {
        target,
        national: values.national.clone(),
        category: text(about, "category")?.to_owned(),
        country: values.country.clone(),
        name: plain(
            about.get("name").and_then(Value::as_str),
            number.unwrap_or(id),
        ),
        town: values.town.clone(),
        payment,
        till: number
            .map(ShortNumber::parse)
            .transpose()
            .map_err(|_| DAMAGED)?,
    };
    picture.write(&values.web).map_err(|_| DAMAGED)
}

/// Writes the content into the code of an answer, if there is one.
pub(crate) async fn fill(
    tx: &mut Tx<'_>,
    values: &Values,
    answer: &mut Value,
) -> Result<(), Fault> {
    let Some(code) = answer.get_mut("code") else {
        return Ok(());
    };
    let id = text(code, "id")?.to_owned();
    let found = tx.optional::<Picture>((&id,)).await?;
    let about = parse(&found.and_then(|(about,)| about).ok_or(DAMAGED)?)?;
    write(values, &about, code)
}

/// Writes the content into a code.
pub(crate) fn write(values: &Values, about: &Value, code: &mut Value) -> Result<(), Fault> {
    let content = content(values, about, code)?;
    let place = code.get_mut("content").ok_or(DAMAGED)?;
    *place = Value::String(content);
    Ok(())
}

/// What a scanned or typed text names: a till, a code or a link of this institution, never a
/// person.
pub(crate) fn asked(values: &Values, typed: &str) -> Result<Value, Fault> {
    if let Ok(number) = ShortNumber::parse(typed) {
        return Ok(json!({"number": number.digits()}));
    }
    if let Ok(link) = PaymentLinkId::parse(typed) {
        return Ok(json!({"link": link.to_string()}));
    }
    if let Ok(code) = QrCodeId::parse(typed) {
        return Ok(json!({"code": code.to_string()}));
    }
    let forms = [CodeForm::Till, CodeForm::PaymentLink];
    match ScannedCode::read(typed, &forms, &values.web) {
        Ok(ScannedCode::Till(TillTarget::QrCode(code))) => Ok(json!({"code": code.to_string()})),
        Ok(
            ScannedCode::Till(TillTarget::PaymentLink(link))
            | ScannedCode::Own(CameraCode::PaymentLink(link)),
        ) => Ok(json!({"link": link.to_string()})),
        _ => Err(MerchantError::CodeNotPayable.into()),
    }
}

/// The part of a web address in front of the ID of a link.
pub(crate) fn front(values: &Values, clock: &dyn Clock, random: &dyn Random) -> String {
    let link = PaymentLinkId::new(clock, random);
    let end = link.to_string();
    let whole = CameraCode::PaymentLink(link).write(&values.web);
    let whole = whole.reveal_for(&crate::core::Use);
    whole.strip_suffix(&end).unwrap_or(whole).to_owned()
}
