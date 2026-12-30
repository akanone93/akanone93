// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Papers drawn by the program as a real process, sealed with a test key and attacked.

#![allow(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "a failed step stops the test; it knows the shape of its data, reads its surroundings and keeps its own state"
)]

mod face;

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use rcgen::SigningKey as _;

use kit_document::{
    Block, Checked, Column, Look, Paper, Press, PressFault, Seal, SealFault, Sealed, Workshop,
    check,
};

/// A folder with fonts for these letters, tried in the order of the list.
fn fonts(name: &str, only: &[(&str, face::Range)]) -> PathBuf {
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    fs::create_dir_all(&folder).unwrap();
    for (at, (family, range)) in only.iter().enumerate() {
        for bold in [false, true] {
            let file = folder.join(format!("{at}-{bold}.ttf"));
            fs::write(file, face::font(family, bold, *range)).unwrap();
        }
    }
    folder
}

const ALL: [(&str, face::Range); 3] = [
    ("Test Latin", (0x21, 0x3ff)),
    ("Test Arabic", (0x600, 0x6ff)),
    ("Test Ethiopic", (0x1200, 0x137f)),
];

/// A document key that lives only in this test.
struct TestKey {
    pair: rcgen::KeyPair,
    chain: Vec<Vec<u8>>,
    silent: AtomicBool,
    wrong: AtomicBool,
}

impl TestKey {
    fn new() -> Arc<Self> {
        let key = rcgen::KeyPair::generate_for(&rcgen::PKCS_ECDSA_P256_SHA256).unwrap();
        let named = rcgen::CertificateParams::new(vec!["documents.test".to_owned()]).unwrap();
        let certificate = named.self_signed(&key).unwrap().der().to_vec();
        Arc::new(Self {
            pair: key,
            chain: vec![certificate],
            silent: AtomicBool::new(false),
            wrong: AtomicBool::new(false),
        })
    }
}

impl Seal for TestKey {
    fn certificates(&self) -> &[Vec<u8>] {
        &self.chain
    }

    fn sign<'a>(&'a self, content: &'a [u8]) -> Sealed<'a> {
        Box::pin(async move {
            if self.silent.load(Ordering::Relaxed) {
                return Err(SealFault::NoAnswer);
            }
            let other = self.wrong.load(Ordering::Relaxed);
            let content = if other { b"something else" } else { content };
            Ok(self.pair.sign(content).unwrap())
        })
    }
}

fn press(folder: PathBuf, key: &Arc<TestKey>) -> Press {
    let workshop = Workshop {
        program: PathBuf::from(env!("CARGO_BIN_EXE_worker")),
        fonts: folder,
        at_once: 4,
        time: Duration::from_secs(60),
        most: 32 << 20,
    };
    let key: Arc<dyn Seal> = Arc::<TestKey>::clone(key);
    Press::new(workshop, key)
}

fn column(title: &str, number: bool, share: u8) -> Column {
    Column {
        title: title.to_owned(),
        number,
        share,
    }
}

fn paper(language: &str, right_to_left: bool, title: &str, words: &str) -> Paper {
    let row = vec![words.to_owned(), "-1,234.50".to_owned()];
    Paper {
        language: language.to_owned(),
        right_to_left,
        title: title.to_owned(),
        issuer: words.to_owned(),
        made_at: "2026-12-01T09:15:04.120Z".to_owned(),
        look: Look::Sheet,
        colour: [20, 60, 120],
        blocks: vec![
            Block::Pairs(vec![
                [words.to_owned(), "XTS 1,234.50".to_owned()],
                [title.to_owned(), words.to_owned()],
            ]),
            Block::Heading(title.to_owned()),
            Block::Text([words; 60].join(" ")),
            Block::Table {
                columns: vec![column(title, false, 3), column(words, true, 2)],
                rows: vec![row; 60],
            },
            Block::Code {
                address: "https://pay.example/v/3f9a7c".to_owned(),
                short: "7KQ2-M4XT".to_owned(),
                meaning: words.to_owned(),
            },
        ],
    }
}

fn holds(file: &[u8], wanted: &str) -> bool {
    file.windows(wanted.len()).any(|w| w == wanted.as_bytes())
}

/// The scripts of the fonts at hand: Latin, Greek, Arabic from right to left, and Ethiopic. The
/// renderer refuses to end a file that breaks PDF/A-2a or PDF/UA-1, among them one with a letter
/// that has no meaning, no structure or no language.
#[tokio::test(flavor = "multi_thread")]
async fn every_script_is_drawn_with_structure_and_sealed() {
    let key = TestKey::new();
    let press = press(fonts("all", &ALL), &key);
    for (language, right_to_left, title, words) in [
        ("en", false, "Statement of account", "Example Institution"),
        ("ar", true, "كشف حساب", "مؤسسة المثال 2026"),
        ("am", false, "የሂሳብ መግለጫ", "የምሳሌ ተቋም"),
        ("el", false, "Κατάσταση λογαριασμού", "Ίδρυμα Παράδειγμα"),
    ] {
        let paper = paper(language, right_to_left, title, words);
        let file = press.paper(&paper).await.unwrap();
        let chains = [key.chain.clone()];
        assert_eq!(check(&file, &chains), Checked::Whole(0), "{language}");
        let direction = if right_to_left { "R2L" } else { "L2R" };
        for part in ["/StructTreeRoot", "/TBody", "/Figure", direction] {
            assert!(holds(&file, part), "{language}: {part}");
        }
        fs::write(
            Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("{language}.pdf")),
            file,
        )
        .unwrap();
    }
    let own = Path::new(env!("CARGO_TARGET_TMPDIR")).join("chain.der");
    fs::write(own, &key.chain[0]).unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_seal_holds_every_byte_and_only_the_named_certificate() {
    let key = TestKey::new();
    let press = press(fonts("seal", &ALL), &key);
    let paper = paper("en", false, "Receipt", "Example Institution");
    let file = press.paper(&paper).await.unwrap();
    let (own, foreign) = (vec![key.chain.clone()], vec![TestKey::new().chain.clone()]);
    assert_eq!(check(&file, &own), Checked::Whole(0));
    assert_eq!(
        check(&file, &foreign),
        Checked::No,
        "the key of somebody else"
    );
    let both = [foreign[0].clone(), own[0].clone()];
    assert_eq!(
        check(&file, &both),
        Checked::Whole(1),
        "after a change of keys"
    );
    assert_eq!(check(&file, &[]), Checked::No);
    // One changed bit anywhere, also in the seal itself.
    for at in (0..file.len()).step_by(97) {
        let mut changed = file.clone();
        changed[at] ^= 1;
        assert_eq!(check(&changed, &own), Checked::No, "byte {at}");
    }
    let mut longer = file.clone();
    longer.extend(b"\n1 0 obj\n<<>>\nendobj\n");
    assert_eq!(
        check(&longer, &own),
        Checked::No,
        "something added after the seal"
    );
    assert_eq!(check(&file[..file.len() - 1], &own), Checked::No);
    assert_eq!(check(b"", &own), Checked::No);
}

#[tokio::test(flavor = "multi_thread")]
async fn without_the_right_answer_of_the_key_there_is_no_paper() {
    let key = TestKey::new();
    let press = press(fonts("keys", &ALL), &key);
    let paper = paper("en", false, "Receipt", "Example Institution");
    key.silent.store(true, Ordering::Relaxed);
    let silent = press.paper(&paper).await;
    assert_eq!(silent, Err(PressFault::Seal(SealFault::NoAnswer)));
    key.silent.store(false, Ordering::Relaxed);
    key.wrong.store(true, Ordering::Relaxed);
    let wrong = press.paper(&paper).await;
    assert_eq!(wrong, Err(PressFault::Seal(SealFault::WrongKey)));
}

/// A letter without a font, a row that fits nowhere, and a text that turns itself around.
#[tokio::test(flavor = "multi_thread")]
async fn what_cannot_be_shown_truly_is_refused() {
    let key = TestKey::new();
    let latin = press(fonts("latin", &ALL[..1]), &key);
    let foreign = paper("am", false, "የሂሳብ መግለጫ", "የምሳሌ ተቋም");
    assert_eq!(latin.paper(&foreign).await, Err(PressFault::Refused));
    let all = press(fonts("odd", &ALL), &key);
    let mut odd = paper("en", false, "Receipt", "Example");
    odd.blocks = vec![Block::Text("two\nlines".to_owned())];
    assert_eq!(
        all.paper(&odd).await,
        Err(PressFault::Refused),
        "a control character"
    );
    odd.blocks = vec![Block::Table {
        columns: vec![column("a", false, 1), column("b", false, 255)],
        rows: vec![vec!["w".repeat(400), String::new()]],
    }];
    assert_eq!(
        all.paper(&odd).await,
        Err(PressFault::Refused),
        "higher than a page"
    );
    // A word without a space breaks in its column and never covers the next one.
    odd.blocks = vec![Block::Table {
        columns: vec![column("a", false, 1), column("b", true, 1)],
        rows: vec![vec!["w".repeat(400), "-1,234.50".to_owned()]],
    }];
    let long = all.picture(&odd).await.unwrap();
    let long = image::load_from_memory(&long).unwrap().to_luma8();
    // The gap between the two columns stays white from top to foot.
    let between = long.width() / 2 - 8;
    let dark = (200..1_560).filter(|y| long.get_pixel(between, *y).0[0] < 128);
    assert!(
        dark.count() <= 2,
        "only the line below the headings crosses it"
    );
    // The same name with a mark that would show it turned around prints as if it had none.
    let mut pair = Vec::new();
    for name in ["Example \u{202E}moc", "Example moc"] {
        let mut named = paper("en", false, "Receipt", "Example");
        named.blocks = vec![Block::Text(name.to_owned())];
        pair.push(all.picture(&named).await.unwrap());
    }
    assert_eq!(pair[0], pair[1]);
    assert!(pair[0].starts_with(b"\x89PNG"));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_long_statement_is_ready_in_time_and_the_same_twice() {
    let key = TestKey::new();
    let press = press(fonts("long", &ALL), &key);
    let mut long = paper("en", false, "Statement of account", "Example Institution");
    let row = |n: usize| {
        let texts = [
            "2026-12-01",
            "Payment to a shop with a long name",
            "MV-7KQ2-M4XT",
        ];
        let mut row: Vec<String> = texts.map(str::to_owned).to_vec();
        row.push(format!("-{n}.50"));
        row.push("1,234,567.50".to_owned());
        row
    };
    long.blocks = vec![Block::Table {
        columns: vec![
            column("Day", false, 2),
            column("Text", false, 5),
            column("Reference", false, 3),
            column("Amount", true, 2),
            column("Balance", true, 3),
        ],
        rows: (0..10_000).map(row).collect(),
    }];
    let began = Instant::now();
    let file = press.paper(&long).await.unwrap();
    let took = began.elapsed();
    assert!(took < Duration::from_secs(60), "{took:?}");
    let own = std::slice::from_ref(&key.chain);
    assert_eq!(check(&file, own), Checked::Whole(0));
    let small = paper("en", false, "Receipt", "Example Institution");
    let (one, two) = tokio::join!(press.picture(&small), press.picture(&small));
    assert_eq!(one.unwrap(), two.unwrap());
}
