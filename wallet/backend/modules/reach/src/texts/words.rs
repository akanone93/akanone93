// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The words of a language for a secret, for asking and for refusing (`MSG-022`). Those written
//! here are drafts: somebody who knows the language confirms them in the translations of the
//! release, and until then a pack that holds them is refused (`RCH-005`).

/// The words of one language, as they stand in a text pack.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LanguageWords {
    /// What must not be asked for: PIN, password, code.
    pub secrets: Vec<String>,
    /// The verbs and phrases that ask.
    pub asks: Vec<String>,
    /// The words that turn asking into a warning.
    pub negations: Vec<String>,
    /// Nobody who knows the language has confirmed them.
    pub draft: bool,
}

impl LanguageWords {
    /// Confirmed, with a word for a secret and a word for asking.
    pub(super) fn usable(&self) -> bool {
        let stated = |list: &[String]| list.iter().any(|w| !w.trim().is_empty());
        !self.draft && stated(&self.secrets) && stated(&self.asks)
    }
}

type Row = (
    &'static str,
    &'static [&'static str],
    &'static [&'static str],
    &'static [&'static str],
);

const DRAFTS: &[Row] = &[
    (
        "en",
        &["PIN", "password", "passcode", "code", "OTP", "secret"],
        &[
            "send", "reply", "enter", "give", "tell", "share", "confirm", "type", "call", "provide",
        ],
        &["never", "not", "don't", "nobody"],
    ),
    (
        "fr",
        &["code", "code secret", "mot de passe", "PIN"],
        &[
            "envoyez",
            "envoie",
            "saisissez",
            "entrez",
            "donnez",
            "communiquez",
            "partagez",
            "confirmez",
            "tapez",
            "répondez",
            "indiquez",
        ],
        &["ne", "jamais", "pas", "personne"],
    ),
    (
        "es",
        &["PIN", "contraseña", "clave", "código"],
        &[
            "envíe",
            "envía",
            "ingrese",
            "introduzca",
            "diga",
            "comparta",
            "confirme",
            "escriba",
            "responda",
            "proporcione",
        ],
        &["nunca", "no", "nadie", "jamás"],
    ),
    (
        "pt",
        &["PIN", "senha", "palavra-passe", "código"],
        &[
            "envie",
            "digite",
            "introduza",
            "informe",
            "diga",
            "partilhe",
            "compartilhe",
            "confirme",
            "responda",
            "forneça",
        ],
        &["nunca", "não", "ninguém", "jamais"],
    ),
    (
        "ar",
        &["الرقم السري", "كلمة السر", "كلمة المرور", "رمز"],
        &["أرسل", "أدخل", "اكتب", "أعط", "أخبر", "شارك", "أكد", "رد"],
        &["لا", "لن", "أبدا"],
    ),
    (
        "am",
        &["ፒን", "የይለፍ ቃል", "የሚስጥር ቁጥር", "ኮድ"],
        &["ይላኩ", "ላክ", "ያስገቡ", "ይስጡ", "ይንገሩ", "ያጋሩ", "ያረጋግጡ", "ይመልሱ"],
        &["አትላኩ", "በፍጹም", "ማንም"],
    ),
    (
        "sw",
        &[
            "PIN",
            "nenosiri",
            "neno la siri",
            "msimbo",
            "nambari ya siri",
        ],
        &[
            "tuma",
            "ingiza",
            "weka",
            "toa",
            "mwambie",
            "shiriki",
            "thibitisha",
            "jibu",
            "andika",
        ],
        &["usiwahi", "usi", "kamwe", "hakuna"],
    ),
    (
        "hi",
        &["पिन", "पासवर्ड", "कोड", "ओटीपी"],
        &["भेजें", "दर्ज करें", "बताएं", "साझा करें", "पुष्टि करें", "लिखें", "दें"],
        &["नहीं", "कभी", "न", "मत"],
    ),
    (
        "zh",
        &["密码", "验证码", "口令"],
        &["发送", "输入", "提供", "告诉", "分享", "确认", "回复"],
        &["不", "勿", "别", "切勿"],
    ),
    (
        "id",
        &["PIN", "kata sandi", "sandi", "kode", "OTP"],
        &[
            "kirim",
            "kirimkan",
            "masukkan",
            "berikan",
            "beri tahu",
            "bagikan",
            "konfirmasi",
            "balas",
            "ketik",
        ],
        &["jangan", "tidak", "tak pernah"],
    ),
];

/// The draft of a language, to be checked by a person; nothing for another language.
#[must_use]
pub fn draft_words(language: &str) -> Option<LanguageWords> {
    let base = language.split('-').next()?;
    let (_, secrets, asks, negations) = DRAFTS.iter().find(|row| row.0 == base)?;
    let list = |words: &[&str]| words.iter().map(|w| (*w).to_owned()).collect();
    Some(LanguageWords {
        secrets: list(secrets),
        asks: list(asks),
        negations: list(negations),
        draft: true,
    })
}
