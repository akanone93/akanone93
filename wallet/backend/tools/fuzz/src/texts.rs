// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Short texts: codes of the camera, numbers, IDs, times, amounts and input of USSD.

use kit_class::Purpose;
use kit_ids::{
    BusinessDate, BusinessZone, CalendarDate, ClosingTime, CodeForm, InstitutionCode, MovementId,
    MovementReference, PayerCode, RandomToken, ScannedCode, ShortNumber, WalletNumber, WebBase,
};
use kit_money::{Currency, Instant, Money};
use pricing_limits::MidRate;
use reach::ussd::{Alphabet, Dialled, alphabet, dialled, fits, is_clean, units, warning_answer};

use crate::Target;
use crate::targets::{same, told};

pub(crate) const TARGETS: &[Target] = &[
    Target {
        name: "camera-code",
        good: codes,
        read: |input| text(input, code),
    },
    Target {
        name: "number",
        good: numbers,
        read: |input| text(input, number),
    },
    Target {
        name: "time",
        good: times,
        read: |input| text(input, time),
    },
    Target {
        name: "amount",
        good: amounts,
        read: |input| text(input, amount),
    },
    Target {
        name: "ussd",
        good: inputs,
        read: |input| text(input, ussd),
    },
];

fn text(input: &[u8], read: fn(&str) -> Result<String, String>) -> Result<String, String> {
    match core::str::from_utf8(input) {
        Ok(text) => read(text),
        Err(_) => Ok(told(false, "no text")),
    }
}

fn bytes(good: &[&str]) -> Vec<Vec<u8>> {
    good.iter().map(|text| text.as_bytes().to_vec()).collect()
}

/// A written code is read again.
struct Again;

impl Purpose for Again {
    fn name(&self) -> &'static str {
        "tests"
    }
}

const FORMS: [CodeForm; 8] = [
    CodeForm::Receive,
    CodeForm::Outlet,
    CodeForm::Payer,
    CodeForm::WebSignIn,
    CodeForm::InPerson,
    CodeForm::Till,
    CodeForm::Receipt,
    CodeForm::PaymentLink,
];

fn codes() -> Vec<Vec<u8>> {
    bytes(&[
        "WR:DEMO:471930582684:50000:ETB",
        "WO:DEMO:QR_01M8QEDC00E008000000000009",
        "WP:DEMO:12345678",
        "https://pay.example/lnk_0123456789abcdefghjkmnpqrs",
        "00020101021126330014com.example.test0111123456789015204599953032305802XT5904TEST6004TEST6304ABCD",
    ])
}

fn code(text: &str) -> Result<String, String> {
    let base = WebBase::parse("https://pay.example/").map_err(|e| e.to_string())?;
    let read = |text: &str| ScannedCode::read(text, &FORMS, &base);
    let _ = InstitutionCode::parse(text);
    match read(text) {
        Ok(ScannedCode::Own(code)) => {
            let again = code.write(&base);
            let form = code.form();
            let first = ScannedCode::Own(code);
            same(&first, read(again.reveal_for(&Again)).ok().as_ref())?;
            Ok(told(true, &format!("{form:?}")))
        }
        Ok(ScannedCode::Till(_)) => Ok(told(true, "till")),
        Err(why) => Ok(told(false, &format!("{why:?}"))),
    }
}

fn numbers() -> Vec<Vec<u8>> {
    bytes(&[
        "1000204000",
        "123456",
        "mov_01m8qedc00e008000000000002",
        "ABCD-EFGH-JKLM",
        "0123456789abcdefghjkmnpqrs",
    ])
}

fn number(text: &str) -> Result<String, String> {
    let id = MovementId::parse(text);
    if let Ok(id) = &id {
        same(id, MovementId::parse(&id.to_string()).ok().as_ref())?;
    }
    let reference = MovementReference::parse(text);
    if let Ok(found) = &reference {
        let again = MovementReference::parse(&found.to_string());
        same(found, again.ok().as_ref())?;
    }
    let short = ShortNumber::parse(text);
    if let Ok(found) = &short {
        same(found, ShortNumber::parse(found.digits()).ok().as_ref())?;
    }
    let taken = [
        id.is_ok(),
        reference.is_ok(),
        short.is_ok(),
        WalletNumber::parse(text).is_ok(),
        PayerCode::parse(text).is_ok(),
        RandomToken::parse(text).is_ok(),
    ];
    Ok(told(taken.contains(&true), &format!("{taken:?}")))
}

fn times() -> Vec<Vec<u8>> {
    bytes(&[
        "2026-12-01T09:15:04.120Z",
        "2026-02-28",
        "18:00",
        "Africa/Addis_Ababa",
        "+03:00",
    ])
}

fn time(text: &str) -> Result<String, String> {
    let instant = Instant::parse(text);
    if let Ok(at) = &instant {
        same(at, Instant::parse(&at.to_string()).ok().as_ref())?;
    }
    let day = CalendarDate::parse(text);
    if let Ok(day) = &day {
        same(day, CalendarDate::parse(&day.to_string()).ok().as_ref())?;
        let _ = (day.plus_days(i32::MAX), day.plus_days(i32::MIN));
    }
    let business = BusinessDate::parse(text);
    if let Ok(day) = &business {
        same(day, BusinessDate::parse(&day.to_string()).ok().as_ref())?;
    }
    let taken = [
        instant.is_ok(),
        day.is_ok(),
        business.is_ok(),
        ClosingTime::parse(text).is_ok(),
        BusinessZone::parse(text).is_ok(),
        BusinessZone::of_pack(text).is_ok(),
    ];
    Ok(told(taken.contains(&true), &format!("{taken:?}")))
}

fn amounts() -> Vec<Vec<u8>> {
    bytes(&[
        "12.50",
        "XAF",
        "ETB",
        "0.01",
        "92233720368547758.07",
        "1.234567890",
    ])
}

fn amount(text: &str) -> Result<String, String> {
    let mut taken = Vec::new();
    for code in ["ETB", "XAF", "RWF"] {
        let currency = Currency::parse(code).map_err(|e| e.to_string())?;
        let read = Money::from_decimal_text(currency, text);
        if let Ok(money) = &read {
            let again = Money::from_decimal_text(currency, &money.to_decimal_text());
            same(money, again.ok().as_ref())?;
        }
        taken.push(read.is_ok());
    }
    let [etb, xaf] = ["ETB", "XAF"].map(Currency::parse);
    if let (Ok(base), Ok(quote)) = (etb, xaf) {
        let rate = MidRate::parse(base, quote, text);
        if let Ok(rate) = &rate {
            let again = MidRate::parse(base, quote, &rate.value_text());
            same(rate, again.ok().as_ref())?;
        }
        taken.push(rate.is_ok());
    }
    taken.push(Currency::parse(text).is_ok());
    Ok(told(taken.contains(&true), &format!("{taken:?}")))
}

fn inputs() -> Vec<Vec<u8>> {
    bytes(&["*123#", "*123*1*1000204000*50#", "1", "00", "Pay 50 ETB"])
}

fn ussd(text: &str) -> Result<String, String> {
    let set = alphabet(text);
    // A page that fits is never longer than the operator takes.
    let most = match set {
        Alphabet::Gsm7 => 182,
        Alphabet::Ucs2 => 91,
    };
    if fits(text) && units(text, set) > most {
        return Err("a page that is too long fits".to_owned());
    }
    let answer = warning_answer(text);
    let clean = is_clean(text);
    let read = dialled(text, "123");
    let taken = !matches!(read, Dialled::MenuWithNote);
    let more = format!("{read:?} {answer:?} {clean} {}", fits(text));
    Ok(told(taken, &more))
}
