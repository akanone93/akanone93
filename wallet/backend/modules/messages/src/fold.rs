// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Texts in the form in which they are compared (MSG-022): what is not seen and marks are
//! gone, widths and dots are one, and letters that look alike are one letter. The same folding
//! is applied to a template and to the words of a language, so it holds for every script.

fn unseen(c: char) -> bool {
    matches!(c, '\u{00AD}' | '\u{034F}' | '\u{061C}' | '\u{0640}' | '\u{115F}' | '\u{1160}'
        | '\u{17B4}' | '\u{17B5}' | '\u{180B}'..='\u{180F}' | '\u{200B}'..='\u{200F}'
        | '\u{202A}'..='\u{202E}' | '\u{2060}'..='\u{206F}' | '\u{3164}'
        | '\u{FE00}'..='\u{FE0F}' | '\u{FEFF}' | '\u{FFA0}' | '\u{E0000}'..='\u{E0FFF}')
}

fn mark(c: char) -> bool {
    matches!(c, '\u{0300}'..='\u{036F}' | '\u{0483}'..='\u{0489}' | '\u{0591}'..='\u{05C7}'
        | '\u{0610}'..='\u{061A}' | '\u{064B}'..='\u{065F}' | '\u{0670}'
        | '\u{06D6}'..='\u{06ED}' | '\u{1AB0}'..='\u{1AFF}' | '\u{1DC0}'..='\u{1DFF}'
        | '\u{20D0}'..='\u{20FF}' | '\u{3099}'..='\u{309A}' | '\u{FE20}'..='\u{FE2F}'
        | '\u{FF9E}'..='\u{FF9F}')
}

/// Half-width katakana from U+FF66, in order.
const KANA: &str = "ヲァィゥェォャュョッーアイウエオカキクケコサシスセソタチツテトナニヌネノハヒフヘホマミムメモヤユヨラリルレロワン";
/// Voiced kana, each followed by its base.
const VOICED: &str = "がかぎきぐくげけごこざさじしずすぜせぞそだたぢちづつでてどとばはびひぶふべへぼほぱはぴひぷふぺへぽほガカギキグクゲケゴコザサジシズスゼセゾソダタヂチヅツデテドトバハビヒブフベヘボホパハピヒプフペヘポホ";
/// Letters with marks and letters that look like others, each followed by what it is read as.
const ALIKE: &str = "àaáaâaãaäaåaāaăaąaçcćcčcĉcċcďdđdèeéeêeëeēeĕeėeęeěeĝgğgġgģgĥhħhìiíiîiïiĩiīiĭiįiıiĵjķkĺlļlľlłlñnńnņnňnòoóoôoõoöoøoōoŏoőoŕrŗrřrśsŝsşsšsșsţtťtŧtțtùuúuûuüuũuūuŭuůuűuųuŵwýyÿyŷyźzżzžz\
    άαέεήηίιόούυώωϊιϋυёейи\
    аaеeоoрpсcуyхxіiјjѕsԁdԛqԝwкkмmтtнhвbһhѵvӏlαaεeοoρpνvιiκkτtυuχxɑaɡgɪiոnօoǀl";

fn paired(table: &str, of: char) -> Option<char> {
    let mut all = table.chars();
    while let (Some(from), Some(to)) = (all.next(), all.next()) {
        if from == of {
            return Some(to);
        }
    }
    None
}

fn shifted(c: char, from: char, to: char, round: u32) -> Option<char> {
    let at = u32::from(c)
        .checked_sub(u32::from(from))?
        .checked_rem(round)?;
    char::from_u32(u32::from(to).checked_add(at)?)
}

/// Letters and digits of other widths and styles as the plain ones.
fn narrow(c: char) -> char {
    let plain = match c {
        '\u{FF01}'..='\u{FF5E}' => u32::from(c).checked_sub(0xFEE0).and_then(char::from_u32),
        '\u{FF66}'..='\u{FF9D}' => u32::from(c)
            .checked_sub(0xFF66)
            .and_then(|at| usize::try_from(at).ok())
            .and_then(|at| KANA.chars().nth(at)),
        // Letters of mathematics: capitals and small letters in turns of 52.
        '\u{1D400}'..='\u{1D6A3}' => u32::from(c)
            .checked_sub(0x1D400)
            .and_then(|at| at.checked_rem(26))
            .and_then(|at| at.checked_add(u32::from('a')))
            .and_then(char::from_u32),
        '\u{1D7CE}'..='\u{1D7FF}' => shifted(c, '\u{1D7CE}', '0', 10),
        '\u{24B6}'..='\u{24E9}' => shifted(c, '\u{24B6}', 'a', 26),
        '\u{3000}' | '\u{00A0}' | '\u{202F}' => Some(' '),
        '\u{3002}' | '\u{FF61}' | '\u{2024}' | '\u{FE52}' | '\u{00B7}' | '\u{30FB}' => Some('.'),
        '\u{2044}' | '\u{2215}' => Some('/'),
        '\u{02D0}' | '\u{A789}' | '\u{2236}' => Some(':'),
        '\u{2019}' | '\u{02BC}' => Some('\''),
        _ => None,
    };
    plain.unwrap_or(c)
}

/// Lower case, without what is not seen and without marks, in one width.
pub(crate) fn fold(text: &str) -> String {
    text.chars()
        .filter(|c| !unseen(*c) && !mark(*c))
        .map(narrow)
        .flat_map(char::to_lowercase)
        .filter(|c| !mark(*c))
        .collect()
}

fn alike(c: char) -> char {
    let c = match c {
        '\u{1EA0}'..='\u{1EB7}' => 'a',
        '\u{1EB8}'..='\u{1EC7}' => 'e',
        '\u{1EC8}'..='\u{1ECB}' => 'i',
        '\u{1ECC}'..='\u{1EE3}' => 'o',
        '\u{1EE4}'..='\u{1EF1}' => 'u',
        '\u{1EF2}'..='\u{1EF9}' => 'y',
        c => paired(VOICED, c).or_else(|| paired(ALIKE, c)).unwrap_or(c),
    };
    match c {
        'l' | '1' | '|' => 'i',
        '0' => 'o',
        '@' | '4' => 'a',
        '$' | '5' => 's',
        '3' => 'e',
        '7' => 't',
        c => c,
    }
}

/// The form of a folded word in which words are compared.
pub(crate) fn skeleton(folded: &str) -> String {
    folded.chars().map(alike).collect()
}
