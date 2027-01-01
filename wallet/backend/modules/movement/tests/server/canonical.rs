// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The content of a quote as its canonical bytes, written apart from the engine.

use movement::MovementQuote;

struct Signing;

impl kit_class::Purpose for Signing {
    fn name(&self) -> &'static str {
        "movement.test"
    }
}

/// The canonical bytes of the content of a quote, written a second time.
pub(crate) fn canonical(quote: &MovementQuote) -> String {
    let content = quote.content.as_ref().unwrap();
    let escaped = |text: &str| text.replace('\\', "\\\\").replace('"', "\\\"");
    let rows: Vec<String> = content
        .rows
        .iter()
        .map(|row| {
            let value = row.value.reveal_for(&Signing);
            format!(
                "{{\"key\":\"{}\",\"type\":\"{}\",\"value\":\"{}\"}}",
                row.key.as_str(),
                row.r#type.as_str(),
                escaped(value)
            )
        })
        .collect();
    let whom = content.r#for.as_ref();
    let whom = whom.map_or_else(String::new, |whom| format!("\"for\":\"{whom}\","));
    format!(
        "{{\"act\":\"{}\",{whom}\"ref\":\"{}\",\"rows\":[{}],\"until\":\"{}\",\"v\":\"1\"}}",
        content.act.as_str(),
        quote.quote_id,
        rows.join(","),
        content.until
    )
}
