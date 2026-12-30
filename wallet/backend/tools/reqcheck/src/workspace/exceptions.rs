// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Exceptions from the lints: in product code only `#[expect]` with a reason on the smallest item
//! (rust-standards.md §1).

use std::collections::BTreeSet;
use std::iter::Peekable;
use std::vec::IntoIter;

use super::rust_tokens::{Token, tokens};

/// Folders below `wallet/` with generated code; `make wallet-gen-check` compares each file there
/// with a fresh generation, so nothing can be written there by hand.
const GENERATED: [&str; 2] = ["backend/kit/proto/src/gen/", "backend/kit/proto/tests/gen/"];

/// What tests may switch off without a reason.
const TEST_LINTS: [&str; 7] = [
    "clippy::unwrap_used",
    "clippy::expect_used",
    "clippy::panic",
    "clippy::indexing_slicing",
    "clippy::arithmetic_side_effects",
    "dead_code",
    "unreachable_pub",
];

/// Lints of the compiler that rust-standards.md §1 sets; the others there are of clippy.
const COMPILER_LINTS: [&str; 4] = [
    "unsafe_code",
    "unreachable_pub",
    "unused_must_use",
    "missing_docs",
];

/// Findings for all Rust files, given with paths relative to `wallet/` (`QLT-051`).
///
/// Refused are: `allow` in product code, an exception for a whole file or, for a lint of the
/// standards, for a module, an exception without a reason, and product code that takes in a file
/// that is not judged as product code. Tests may switch off a few lints without a reason.
/// Generated code is left out.
#[must_use]
pub fn exception_findings(files: &[(String, String)]) -> Vec<String> {
    let read: Vec<File> = files
        .iter()
        .filter(|(path, _)| !is_generated(path))
        .map(|(path, text)| File::read(path, text))
        .collect();
    let mut tests: BTreeSet<&str> = read
        .iter()
        .filter(|file| is_test_folder(file.path))
        .map(|file| file.path)
        .collect();
    loop {
        let before = tests.len();
        for file in &read {
            let whole = tests.contains(file.path);
            let modules = file.modules.iter().filter(|m| m.test || whole);
            let declared: BTreeSet<&String> = modules.flat_map(|m| &m.files).collect();
            let found = read.iter().map(|f| f.path);
            tests.extend(found.filter(|path| declared.iter().any(|d| d == path)));
        }
        if tests.len() == before {
            break;
        }
    }
    let product: BTreeSet<&str> = read
        .iter()
        .map(|file| file.path)
        .filter(|path| !tests.contains(path))
        .collect();
    read.iter()
        .flat_map(|file| file.findings(&product))
        .collect()
}

fn is_generated(path: &str) -> bool {
    !path.contains("..") && GENERATED.iter().any(|folder| path.starts_with(folder))
}

/// Whether a file lies in the folder `tests` of a crate. A folder of this name below `src` counts
/// only if its module is declared for tests.
fn is_test_folder(path: &str) -> bool {
    path.split('/')
        .take_while(|part| *part != "src")
        .any(|part| part == "tests")
}

/// What an attribute stands on.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Target {
    /// `#![…]`: the file or module around it.
    Around,
    Module,
    /// A module that takes in generated code.
    Generated,
    Item,
}

/// One attribute that sets lints aside.
struct Exception {
    line: usize,
    allow: bool,
    target: Target,
    test: bool,
    reason: bool,
    lints: Vec<String>,
}

/// One `mod name;` with the files in which its code can lie, or one `include!` without them.
struct Module {
    line: usize,
    test: bool,
    /// The path is given by an attribute or by `include!`.
    named: bool,
    files: Vec<String>,
}

struct Attribute {
    line: usize,
    body: Vec<Token>,
}

struct File<'a> {
    path: &'a str,
    exceptions: Vec<Exception>,
    modules: Vec<Module>,
}

impl<'a> File<'a> {
    fn read(path: &'a str, text: &str) -> Self {
        let mut walk = Walk {
            file: Self {
                path,
                exceptions: Vec::new(),
                modules: Vec::new(),
            },
            rest: tokens(text).into_iter().peekable(),
            pending: Vec::new(),
            depth: 0,
            test_blocks: Vec::new(),
        };
        while walk.step().is_some() {}
        walk.settle(Target::Item);
        walk.file
    }

    /// `product` holds the files that are judged as product code.
    fn findings(&self, product: &BTreeSet<&str>) -> Vec<String> {
        let whole = !product.contains(self.path);
        let judged_too = |f: &String| is_generated(f) || product.contains(f.as_str());
        let judged = self.exceptions.iter().filter_map(|exception| {
            let what = exception.fault(whole || exception.test)?;
            Some((exception.line, what))
        });
        let foreign = self
            .modules
            .iter()
            .filter(|m| m.named && !m.test && !whole && !m.files.iter().any(judged_too))
            .map(|m| (m.line, "product code is taken from a file of another kind"));
        judged
            .chain(foreign)
            .map(|(line, what)| format!("wallet/{}:{line}: {what}", self.path))
            .collect()
    }
}

impl Exception {
    fn fault(&self, test: bool) -> Option<&'static str> {
        let standard =
            |lint: &String| lint.starts_with("clippy::") || COMPILER_LINTS.contains(&lint.as_str());
        if test {
            let usual = self.allow && self.lints.iter().all(|l| TEST_LINTS.contains(&l.as_str()));
            (!usual && !self.reason).then_some("an exception from a lint without a reason")
        } else if !self.reason {
            Some("an exception from a lint without a reason")
        } else if self.target == Target::Generated {
            None
        } else if self.allow {
            Some("product code uses `expect`, never `allow`")
        } else if self.target == Target::Around
            || self.target == Target::Module && self.lints.iter().any(standard)
        {
            Some("an exception stands on the smallest item, never on a file or module")
        } else {
            None
        }
    }
}

struct Walk<'a> {
    file: File<'a>,
    rest: Peekable<IntoIter<(usize, Token)>>,
    /// Attributes whose item has not come yet.
    pending: Vec<Attribute>,
    depth: usize,
    /// The depths of the open blocks that are compiled for tests only.
    test_blocks: Vec<usize>,
}

impl Walk<'_> {
    fn step(&mut self) -> Option<()> {
        let (line, token) = self.rest.next()?;
        match token {
            Token::Sign('#') => {
                let inner = self.take('!');
                if self.take('[') {
                    let body = self.group('[', ']');
                    let attribute = Attribute { line, body };
                    if inner {
                        self.note(&attribute, Target::Around);
                    } else {
                        self.pending.push(attribute);
                    }
                }
            }
            Token::Word(word) if word == "pub" => {
                if self.take('(') {
                    self.group('(', ')');
                }
            }
            Token::Word(word) if word == "mod" => self.module(line),
            Token::Word(word) if word == "include" && self.take('!') => {
                self.settle(Target::Item);
                self.file.modules.push(Module {
                    line,
                    test: !self.test_blocks.is_empty(),
                    named: true,
                    files: Vec::new(),
                });
            }
            other => {
                self.settle(Target::Item);
                match other {
                    Token::Sign('{') => self.depth = self.depth.saturating_add(1),
                    Token::Sign('}') => self.close(),
                    _ => {}
                }
            }
        }
        Some(())
    }

    fn close(&mut self) {
        if self.test_blocks.last() == Some(&self.depth) {
            self.test_blocks.pop();
        }
        self.depth = self.depth.saturating_sub(1);
    }

    fn module(&mut self, line: usize) {
        let Some((_, Token::Word(name))) = self.rest.next() else {
            return;
        };
        let word = |text: &str| Token::Word(text.to_owned());
        let for_tests = [
            word("cfg"),
            Token::Sign('('),
            word("test"),
            Token::Sign(')'),
        ];
        let test = self.pending.iter().any(|a| a.body == for_tests);
        let named = self.pending.iter().find_map(|a| match a.body.as_slice() {
            [Token::Word(path), Token::Sign('='), Token::Text(file)] if path == "path" => {
                Some(file.clone())
            }
            _ => None,
        });
        let files = module_files(self.file.path, &name, named.as_deref());
        let generated = named.is_some() && files.iter().any(|f| is_generated(f));
        self.settle(if generated {
            Target::Generated
        } else {
            Target::Module
        });
        if self.take('{') {
            self.depth = self.depth.saturating_add(1);
            if test {
                self.test_blocks.push(self.depth);
            }
        } else {
            self.file.modules.push(Module {
                line,
                test: test || !self.test_blocks.is_empty(),
                named: named.is_some(),
                files,
            });
        }
    }

    /// Judges the waiting attributes, now that their item is known.
    fn settle(&mut self, target: Target) {
        for attribute in std::mem::take(&mut self.pending) {
            self.note(&attribute, target);
        }
    }

    fn note(&mut self, attribute: &Attribute, target: Target) {
        let mut rest = attribute.body.as_slice();
        while let [first, after @ ..] = rest {
            if let (Token::Word(word), [Token::Sign('('), content @ ..]) = (first, after)
                && matches!(word.as_str(), "allow" | "expect")
            {
                let (lints, reason) = lints_and_reason(content);
                self.file.exceptions.push(Exception {
                    line: attribute.line,
                    allow: word == "allow",
                    target,
                    test: !self.test_blocks.is_empty(),
                    reason,
                    lints,
                });
            }
            rest = after;
        }
    }

    fn take(&mut self, sign: char) -> bool {
        self.rest
            .next_if(|(_, token)| *token == Token::Sign(sign))
            .is_some()
    }

    /// The tokens up to the sign that closes a group whose first sign is already taken.
    fn group(&mut self, open: char, close: char) -> Vec<Token> {
        let mut depth = 1_usize;
        let mut found = Vec::new();
        for (_, token) in self.rest.by_ref() {
            if token == Token::Sign(open) {
                depth = depth.saturating_add(1);
            } else if token == Token::Sign(close) {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    break;
                }
            }
            found.push(token);
        }
        found
    }
}

/// The names in `allow(…)` or `expect(…)`, and whether a reason with content stands there.
fn lints_and_reason(content: &[Token]) -> (Vec<String>, bool) {
    let mut lints = Vec::new();
    let mut lint = String::new();
    let mut reason = false;
    for token in content {
        match token {
            Token::Sign(')') => break,
            Token::Sign(',') => lints.push(std::mem::take(&mut lint)),
            Token::Text(text) => reason = !text.trim().is_empty(),
            Token::Word(word) => lint.push_str(word),
            Token::Sign(sign) => lint.push(*sign),
        }
    }
    lints.push(lint);
    lints.retain(|lint| !lint.is_empty() && lint != "reason=");
    (lints, reason)
}

/// The files in which the code of `mod name;` can lie, for a declaration in the file `path`.
fn module_files(path: &str, name: &str, named: Option<&str>) -> Vec<String> {
    let (folder, file) = path.rsplit_once('/').unwrap_or(("", path));
    if let Some(named) = named {
        return vec![format!("{folder}/{named}")];
    }
    let stem = file.strip_suffix(".rs").unwrap_or(file);
    let root = matches!(stem, "mod" | "lib" | "main") || folder.ends_with("/bin");
    let base = if root {
        folder.to_owned()
    } else {
        format!("{folder}/{stem}")
    };
    vec![format!("{base}/{name}.rs"), format!("{base}/{name}/mod.rs")]
}
