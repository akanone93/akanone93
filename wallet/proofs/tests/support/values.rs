// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Texts that are the one form of a value, and texts that are not.

use proofs::RowType;

/// A Yoruba name with two marks on one letter. No single character holds letter and marks.
pub const YORUBA: &str = "Ad\u{e9}b\u{1ecd}\u{300}w\u{e1}l\u{e9}";
pub const DEVANAGARI: &str = "\u{938}\u{940}\u{924}\u{93e} \u{926}\u{947}\u{935}\u{940}";
/// Here the letter with a dot below is two characters in the one stored form, not one.
pub const DEVANAGARI_WITH_DOT: &str = "\u{91c}\u{93c}\u{948}\u{928}\u{92c}";
pub const TAMIL: &str = "\u{b95}\u{bcc}\u{bb0}\u{bbf}";

/// Names that look like those above and are stored in another way.
pub const OTHER_FORMS: &[(&str, &str)] = &[
    (YORUBA, "Ade\u{301}bo\u{323}\u{300}wa\u{301}le\u{301}"),
    (YORUBA, "Ad\u{e9}b\u{f2}\u{323}w\u{e1}l\u{e9}"),
    (YORUBA, "Ad\u{e9}bo\u{300}\u{323}w\u{e1}l\u{e9}"),
    (DEVANAGARI_WITH_DOT, "\u{95b}\u{948}\u{928}\u{92c}"),
    (TAMIL, "\u{b95}\u{bc6}\u{bd7}\u{bb0}\u{bbf}"),
];

pub const RIGHT: &[(RowType, &[&str])] = &[
    (
        RowType::Amount,
        &[
            "1250000.00 ETB",
            "0.00 ETB",
            "0.05 USD",
            "7 RWF",
            "0 JPY",
            "1.234 KWD",
            "0.001 KWD",
            "92233720368547758.07 ETB",
            "500 XPA",
            "0 XPZ",
            "500 XPF",
        ],
    ),
    (
        RowType::Account,
        &[
            "471930582684",
            "4T2X9P",
            "CBETETAA 1000123456789",
            "PROVIDER1 +2348012345678",
            "\u{2022}\u{2022}\u{2022}\u{2022} 4821",
        ],
    ),
    (RowType::Phone, &["+251911223344", "+6834002"]),
    (
        RowType::Date,
        &[
            "2026-12-22",
            "2028-02-29",
            "2000-02-29",
            "0001-01-01",
            "9999-12-31",
        ],
    ),
    (RowType::Instant, &["2026-12-22T09:15:04.120Z"]),
    (
        RowType::Schedule,
        &[
            "monthly;12;2027-12-31",
            "once;-;-",
            "once;-;2027-12-31",
            "any;-;2027-12-31",
            "daily;1;-",
            "biweekly;26;-",
        ],
    ),
    (
        RowType::Percent,
        &["1.5", "0", "12", "0.0001", "100", "12.3456", "120.05"],
    ),
    (RowType::Number, &["0", "12"]),
    (
        RowType::Code,
        &[
            "not_checked",
            "a",
            "1_",
            "aaaaaaaaaabbbbbbbbbbccccccccccdddddddddd",
        ],
    ),
    (
        RowType::Name,
        &[
            "Abebe Bikila",
            "\u{12a0}\u{1260}\u{1260} \u{1262}\u{1242}\u{120b}",
            "Zo\u{eb} O\u{2019}Neil",
            "\u{1eb8}l\u{1eb9}",
            "\u{645}\u{62d}\u{645}\u{62f}",
            "\u{674e}\u{5c0f}\u{9f99}",
            YORUBA,
            DEVANAGARI,
            DEVANAGARI_WITH_DOT,
            TAMIL,
            // Vietnamese, Arabic with vowels, Thai, Burmese, Khmer, Sinhala, Adlam
            "Nguy\u{1ec5}n V\u{103}n",
            "\u{645}\u{64f}\u{62d}\u{64e}\u{645}\u{64e}\u{651}\u{62f}",
            "\u{e2a}\u{e21}\u{e2b}\u{e0d}\u{e34}\u{e07}",
            "\u{1019}\u{103c}\u{102d}\u{102f}\u{1037}",
            "\u{179f}\u{17d2}\u{179a}\u{17b8}",
            "\u{db1}\u{dd2}\u{db8}\u{dbd}\u{dca}",
            "\u{1e900}\u{1e932}\u{1e944}",
            "a\u{316}\u{317}\u{318}\u{319}\u{31c}\u{31d}",
        ],
    ),
    (RowType::Text, &["salaries-12.csv", "1 USD = 57.25 ETB"]),
];

pub const WRONG: &[(RowType, &[&str])] = &[
    (
        RowType::Amount,
        &[
            "",
            "1,250.00 ETB",
            "1 250.00 ETB",
            "500 ETB",
            "500.0 ETB",
            "500.000 ETB",
            "050.00 ETB",
            ".50 ETB",
            "50. ETB",
            "5.0.0 ETB",
            "500.00",
            "500.00ETB",
            "500.00  ETB",
            "500.00 etb",
            "500.00 QQQ",
            "500.00 XPA",
            "500 XPD",
            "500 XPT",
            "500 XPa",
            "500 XPAA",
            "500.00 XPF",
            "-5.00 ETB",
            "+5.00 ETB",
            "7.0 RWF",
            "7. RWF",
            "1.23 KWD",
            "92233720368547758.08 ETB",
            "\u{661}.00 ETB",
            "500.00 ETB ",
        ],
    ),
    (
        RowType::Account,
        &[
            "",
            "47-19",
            "4t2x9p",
            "A  B",
            "A B C",
            " A",
            "A ",
            "\u{2022}\u{2022}\u{2022}\u{2022} 482",
            "\u{2022}\u{2022}\u{2022}\u{2022} 48211",
            "\u{2022}\u{2022}\u{2022}\u{2022} A821",
            "\u{2022}\u{2022} 4821",
            "+251911223344",
            "+251911223344 A",
            "**** 4821",
        ],
    ),
    (
        RowType::Phone,
        &[
            "",
            "+",
            "251911223344",
            "0911223344",
            "+0911223344",
            "+251 911223344",
            "+123456",
            "+1234567890123456",
        ],
    ),
    (
        RowType::Date,
        &[
            "2026-2-3",
            "2026-02-29",
            "2100-02-29",
            "2026-04-31",
            "2026-13-01",
            "2026-00-10",
            "2026-01-00",
            "22.12.2026",
            "26-12-22",
            "0000-01-01",
            "10000-01-01",
            "2026-12-22T00:00:00.000Z",
            "+026-12-22",
        ],
    ),
    (
        RowType::Instant,
        &[
            "2026-12-22",
            "2026-12-22T09:15:04Z",
            "2026-12-22T09:15:04.120+00:00",
        ],
    ),
    (
        RowType::Schedule,
        &[
            "monthly",
            "monthly;12",
            "monthly;;",
            "monthly;0;-",
            "monthly;012;-",
            "once;1;-",
            "-;12;-",
            "hourly;1;-",
            "monthly;12;2027-02-30",
            "monthly;12;2027-12-31;",
            "monthly; 12;-",
        ],
    ),
    (
        RowType::Percent,
        &[
            "1.50", "1.", ".5", "01", "1.23456", "-1", "+1", "1,5", "1.5%", "", "429497", "1.5.5",
        ],
    ),
    (
        RowType::Number,
        &["012", "-1", "+1", "1.0", "", "18446744073709551616"],
    ),
    (
        RowType::Code,
        &[
            "",
            "Confirmed",
            "not-checked",
            "not checked",
            "aaaaaaaaaabbbbbbbbbbccccccccccdddddddddde",
        ],
    ),
    (
        RowType::Text,
        &["", " ", "A\nB", "\u{202e}A", "cafe\u{301}.csv"],
    ),
    (
        RowType::Name,
        &[
            "",
            " ",
            "\u{a0}",
            "A\nB",
            "A\tB",
            "A\u{0}",
            "A\u{7f}",
            "A\u{85}",
            "A\u{2028}B",
            "A\u{2029}B",
            "\u{202a}A",
            "\u{202b}A",
            "\u{202c}A",
            "\u{202d}A",
            "\u{202e}A",
            "\u{2066}A",
            "\u{2067}A",
            "\u{2068}A",
            "\u{2069}A",
            "A\u{200e}",
            "A\u{200f}",
            "A\u{61c}",
            "A\u{200b}",
            "A\u{ad}",
            "\u{feff}A",
            "e\u{301}",
            "\u{212b}",
            "\u{1100}\u{1161}",
            "\u{f900}",
            "\u{e000}",
            // the other forms of the names above
            "Ade\u{301}bo\u{323}\u{300}wa\u{301}le\u{301}",
            "Ad\u{e9}b\u{f2}\u{323}w\u{e1}l\u{e9}",
            "Ad\u{e9}bo\u{300}\u{323}w\u{e1}l\u{e9}",
            "\u{95b}\u{948}\u{928}\u{92c}",
            "\u{b95}\u{bc6}\u{bd7}\u{bb0}\u{bbf}",
            // an Arabic name with its marks in the order in which people type them
            "\u{645}\u{64f}\u{62d}\u{64e}\u{645}\u{651}\u{64e}\u{62f}",
            // not assigned: Latin, Georgian, Ethiopic, Devanagari, Tamil, Han
            "\u{378}",
            "\u{10c6}",
            "\u{137d}",
            "\u{984}",
            "\u{b84}",
            "\u{2fffe}",
            // a mark at the start, too many marks, a mark that encloses, characters nobody sees
            "\u{301}a",
            "a\u{316}\u{317}\u{318}\u{319}\u{31c}\u{31d}\u{31e}",
            "A\u{20dd}",
            "A\u{34f}",
            "A\u{fe0f}",
            "A\u{3164}",
            "\u{200d}A",
            "\u{e0041}",
        ],
    ),
];
