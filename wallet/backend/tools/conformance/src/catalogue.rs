// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Every case of §12.2 and of the types of §12.3 that the suite runs, as data.

use crate::cases::{Run, a, b, c, d, e, f, g, h, i, types};
use crate::rig::Rig;

/// One case.
#[derive(Clone, Copy)]
pub struct Case {
    /// Its number.
    pub code: &'static str,
    /// Whether it is also run against the test system of the outside party.
    pub t: bool,
    /// The type it belongs to; none for every connector.
    pub kind: Option<&'static str>,
    pub(crate) run: fn(&mut Rig<'_>) -> Run,
}

const fn all(code: &'static str, t: bool, run: fn(&mut Rig<'_>) -> Run) -> Case {
    let kind = None;
    Case { code, t, kind, run }
}

const fn of(kind: &'static str, code: &'static str, run: fn(&mut Rig<'_>) -> Run) -> Case {
    let kind = Some(kind);
    Case {
        code,
        t: false,
        kind,
        run,
    }
}

const PAY: &str = "payment_network";
const CORE: &str = "core_banking";
const TELL: &str = "message_delivery";

/// The catalogue.
#[rustfmt::skip]
pub const CASES: &[Case] = &[
    all("A1", false, a::a1), all("A2", false, a::a2), all("A3", false, a::a3),
    all("A4", false, a::a4), all("A5", false, a::a5), all("A6", false, a::a6),
    all("B1", true, b::b1), all("B2", false, b::b2), all("B3", false, b::b3),
    all("B4", false, b::b4), all("B5", false, b::b5), all("B6", false, b::b6),
    all("B7", false, b::b7), all("B8", false, b::b8),
    all("C1", true, c::c1), all("C2", false, c::c2), all("C3", false, c::c3),
    all("C4", true, c::c4), all("C5", true, c::c5), all("C6", false, c::c6),
    all("C7", false, c::c7),
    all("D1", true, d::d1), all("D2", true, d::d2), all("D3", false, d::d3),
    all("D4", true, d::d4), all("D5", false, d::d5), all("D6", true, d::d6),
    all("D7", true, d::d7), all("D8", false, d::d8),
    all("E1", true, e::e1), all("E2", false, e::e2), all("E3", false, e::e3),
    all("F1", true, f::f1), all("F2", false, f::f2), all("F3", false, f::f3),
    all("F4", false, f::f4), all("F5", false, f::f5),
    all("G1", true, g::g1), all("G2", false, g::g2), all("G3", false, g::g3),
    all("G4", true, g::g4),
    all("H1", false, h::h1), all("H2", false, h::h2), all("H3", false, h::h3),
    all("I1", true, i::i1), all("I2", false, i::i2), all("I3", true, i::i3),
    all("I4", false, i::i4), all("I5", false, i::i5),
    of(PAY, "PN1", types::pn1), of(PAY, "PN2", types::pn2), of(PAY, "PN3", types::pn3),
    of(PAY, "PN4", types::pn4), of(PAY, "PN5", types::pn5),
    of(CORE, "CB1", types::cb1), of(CORE, "CB2", types::cb2), of(CORE, "CB3", types::cb3),
    of(TELL, "MD1", types::md1), of(TELL, "MD2", types::md2), of(TELL, "MD3", types::md3),
];

/// The cases that a connector of these types has to pass.
pub fn expected(types: &[&str]) -> impl Iterator<Item = &'static Case> {
    CASES
        .iter()
        .filter(move |c| c.kind.is_none_or(|k| types.contains(&k)))
}
