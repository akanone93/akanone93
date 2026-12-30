#!/usr/bin/env python3
# SPDX-FileCopyrightText: 2026 Plux contributors
# SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
"""new-module.py <module> <first migration number>, run in the workspace folder.

Writes what is the same in every module, from the module document and the generated
interface (run `make wallet-registers` first). An existing file is never overwritten.
"""
import json
import pathlib
import re
import sys

HEAD = ("// SPDX-FileCopyrightText: 2026 Plux contributors\n"
        "// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary\n\n")
HASH = HEAD.replace("//", "#")
PACKAGE = "".join(f"{key}.workspace = true\n" for key in
                  ("version", "edition", "rust-version", "license", "publish"))


def camel(text):
    return "".join(part.capitalize() for part in re.split("[-_]", text))


def write(path, text):
    path = pathlib.Path(path)
    if path.exists():
        print(f"kept    {path}")
        return
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(text, encoding="utf-8", newline="\n")
    print(f"written {path}")


def read_module(module):
    document = pathlib.Path(f"../docs/modules/{module}.md").read_text(encoding="utf-8")
    interface = pathlib.Path(f"modules/{module}/src/interface/mod.rs")
    if not interface.is_file():
        sys.exit(f"{interface} is missing: run `make wallet-registers` first")
    interface = interface.read_text(encoding="utf-8")
    found = re.search(r"pub trait (\w+)Api, \w+Door, crate::(\w+)", interface)
    operations = re.findall(
        r"^\s*(reads|writes|acts|commits) (\w+)\(operations::\w+\) "
        r"fn (\w+)\((\w+)\) -> (\w+);", interface, re.M)
    errors = []
    for line in document.split("\n"):
        row = re.match(r"\| `(WLT-\d{4})` \| `([A-Z0-9_]+)` \| ([^|]+) \|", line)
        if row and row.group(2) not in [e[1] for e in errors]:
            errors.append(row.groups())
    if not found or not operations or not errors:
        sys.exit("no trait, operation or error found")
    title = document.split("\n", 1)[0].lstrip("# ").split(" (`")[0]
    return found.group(1), operations, errors, title


def manifest(module, rust):
    deps = "".join(f'kit-{n} = {{ path = "../../kit/{n}" }}\n'
                   for n in ("db", "errors", "ids", "money"))
    return (f'{HASH}[package]\nname = "{module}"\n{PACKAGE}\n[lints]\nworkspace = true\n\n'
            "[features]\n# The checks that every implementation passes. For tests only.\n"
            'suite = ["kit-contract/suite"]\n\n[dependencies]\n'
            'kit-contract = { path = "../../kit/contract", features = ["database"] }\n'
            f'{deps}\n[dev-dependencies]\n{module} = {{ path = ".", features = ["suite"] }}\n'
            'kit-testdb = { path = "../../kit/testdb" }\n'
            'tokio = { version = "~1.54", default-features = false, '
            'features = ["macros", "rt-multi-thread", "sync"] }\n')


def fake_manifest(module):
    real = f'{{ path = "../../modules/{module}" }}'
    return (f'{HASH}[package]\nname = "{module}-fake"\n{PACKAGE}\n[lints]\nworkspace = true\n\n'
            '[dependencies]\nkit-contract = { path = "../../kit/contract", features = ["fake"] }\n'
            f"{module} = {real}\n\n[dev-dependencies]\n"
            f'{module} = {{ path = "../../modules/{module}", features = ["suite"] }}\n'
            'tokio = { version = "~1.54", default-features = false, '
            'features = ["macros", "rt"] }\n')


def library(module, rust, name, errors, title, migration):
    variants = "".join(
        f"        /// {when.strip().rstrip('.')}.\n"
        f"        {camel(reason.lower())} = {reason}, FailedPrecondition, No;\n"
        for _, reason, when in errors)
    codes = camel(module)
    return (f"{HEAD}//! {title}.\n//!\n//! Other modules see [`{name}Api`], its types and "
            f"[`{name}Error`]. The operations stand in\n//! `docs/modules/{module}.md`.\n\n"
            "mod interface;\nmod module;\nmod queries;\n\npub use interface::*;\n"
            f"pub use module::{name}Module;\n\nuse kit_db::Migration;\n"
            f"use kit_errors::codes::{rust}::{codes} as Codes;\n\n"
            "/// The migrations of the module.\npub const MIGRATIONS: &[Migration] = "
            f"&[Migration::new(\n    {int(migration[:4])},\n    \"{migration}\",\n"
            f'    include_str!("../../../migrations/{migration}.sql"),\n)];\n\n'
            "/// Every query, for the check against the migrated database.\n"
            "pub const QUERIES: &[kit_db::Checked] = queries::ALL;\n\n"
            "/// The samples of every operation and refusal: cases of the suite and script of "
            'the fake.\npub const CASES: &str = include_str!("../cases.json");\n\n'
            "kit_contract::module_errors! {\n    /// Why the module refuses. A refused request "
            f"changes nothing.\n    pub enum {name}Error(Codes) {{\n{variants}    }}\n}}\n\n"
            f"/// The checks that every implementation of [`{name}Api`] passes.\n"
            '#[cfg(feature = "suite")]\npub mod suite {\n'
            "    use kit_contract::suite::{Bench, run as run_all};\n\n"
            f"    use crate::{{CASES, OPERATIONS, {name}Error}};\n\n"
            "    /// Runs all checks and returns what was found; an empty list is a pass.\n"
            "    pub async fn run(bench: &impl Bench) -> Vec<String> {\n"
            f"        run_all::<_, {name}Error>(bench, OPERATIONS, CASES, &[]).await\n"
            "    }\n}\n")


def implementation(name, operations):
    rows = "".join(f"    {effect} {method}(op::{op}, {request}) -> {answer};\n"
                   for effect, op, method, request, answer in operations)
    types = sorted({t for o in operations for t in o[3:]})
    effects = {o[0] for o in operations}
    arms = ""
    for effect, context, halt in (("reads", "Context", "Refusal"),
                                  ("writes", "<DbStore as Store>::Transaction<'_>", "Refusal"),
                                  ("acts", "Context", "Halt")):
        if effect not in effects:
            continue
        arms += (f"    ({effect} $method:ident($op:ty, $request:ty) -> $answer:ty) => {{\n"
                 f"        async fn $method(\n            &self,\n"
                 f"            _: &mut {context},\n            _: &Admitted<$op>,\n"
                 "            _: $request,\n"
                 f"        ) -> Result<$answer, {halt}<{name}Error>> {{\n"
                 "            Err(Refusal::from(GeneralError::FeatureDisabled).into())\n"
                 "        }\n    };\n")
    if "commits" in effects:
        sys.exit("an operation that commits: write module.rs by hand")
    used = ["Admitted", "DbStore", "Refusal"] + (["Halt"] if "acts" in effects else [])
    kit = ["Store"] if "writes" in effects else []
    used += kit
    database = "use kit_db::Context;\n" if effects & {"reads", "acts"} else ""
    imports = ",\n    ".join(types)
    return (f"{HEAD}//! The operations. One that is not built yet answers `FeatureDisabled`: "
            "its line leaves\n//! the list when its function is written.\n\n"
            "#![allow(clippy::unused_async_trait_impl, reason = \"the unbuilt operations await nothing\")]"
            f"\n\nuse kit_contract::{{{', '.join(sorted(used))}}};\n"
            f"{database}use kit_errors::GeneralError;\n\n"
            f"use crate::{{\n    {name}Api, {name}Error,\n    {imports},\n    op,\n}};\n\n"
            f"/// The module over its database.\n#[derive(Debug, Default)]\n"
            f"pub struct {name}Module;\n\nmacro_rules! unbuilt {{\n{arms}}}\n\n"
            "macro_rules! operations {\n    ($($effect:ident $method:ident($op:ty, "
            "$request:ty) -> $answer:ty;)+) => {\n"
            f"        impl {name}Api for {name}Module {{\n            type Store = DbStore;\n\n"
            "            $(unbuilt!($effect $method($op, $request) -> $answer);)+\n"
            f"        }}\n    }};\n}}\n\noperations! {{\n{rows}}}\n")


def queries(module):
    return (f"{HEAD}//! Every query of the module. Declare them with `kit_db::queries!`, "
            f"with\n//! `module = \"{module}\", list = ALL`; this empty list then goes.\n\n"
            "pub(crate) const ALL: &[kit_db::Checked] = &[];\n")


def migration_text(rust):
    return (HASH.replace("#", "--") +
            "-- Schema and roles. Each table that follows is registered with kit.keep, which\n"
            "-- gives the rights of the roles; rules that protect money are constraints here.\n\n"
            f"SELECT kit.add_module('{rust}');\n"
            f"SELECT kit.add_part('{rust}', '{{{rust}}}', '{{}}');\n")


def world(module, rust, name):
    return (f"{HEAD}//! A database of its own for each test, made from the template.\n\n"
            "use kit_db::Context;\nuse kit_testdb::TestDb;\n\n"
            "pub(crate) struct World {\n    pub(crate) db: TestDb,\n}\n\n"
            "impl World {\n    pub(crate) async fn new() -> Self {\n        let db = "
            f"TestDb::new({rust}::MIGRATIONS).await;\n        Self {{ db }}\n    }}\n\n"
            "    /// Connections that sign in as the module does.\n"
            "    pub(crate) fn context(&self) -> Context {\n"
            f'        self.db.context("{rust}", "stf_1")\n    }}\n}}\n')


def tests(module, rust, name, operations):
    read, case = None, None
    path = pathlib.Path(f"modules/{module}/cases.json")
    if path.is_file():
        rows = json.loads(path.read_text(encoding="utf-8"))
        reads = {o[1]: o for o in operations if o[0] == "reads"}
        found = next((r for r in rows if r.get("operation") in reads
                      and r.get("request") and "answer" in r), None)
        if found:
            read, case = reads[found["operation"]], found["name"]
    uses, body = "", ""
    if case:
        uses = (f"use kit_contract::testing::admitted;\nuse kit_contract::{{Declared, "
                f"GeneralError, Refusal}};\nuse {rust}::{{{name}Api, {name}Module, CASES, op}};\n")
        uses = uses.replace("GeneralError, ", "")
        uses += "use kit_errors::GeneralError;\n"
        body = (f"\n#[tokio::test]\nasync fn an_unbuilt_operation_is_refused() {{\n"
                "    let world = World::new().await;\n"
                f"    let caller = op::{read[1]}::OPERATION.access.first().unwrap().caller;\n"
                f"    let admitted = admitted::<op::{read[1]}>(caller).unwrap();\n"
                f"    let request = kit_contract::suite::request::<op::{read[1]}>(CASES, "
                f"{json.dumps(case)}).unwrap();\n"
                f"    let mut context = world.context();\n    let refused = {name}Module\n"
                f"        .{read[2]}(&mut context, &admitted, request)\n        .await\n"
                "        .unwrap_err();\n"
                "    let wanted = Refusal::from(GeneralError::FeatureDisabled);\n"
                "    assert_eq!(format!(\"{refused:?}\"), format!(\"{:?}\", wanted));\n}\n")
        body = body.replace("Refusal::from(", f"Refusal::<{rust}::{name}Error>::from(")
    return (f"{HEAD}//! The module on a real database.\n\n"
            "#![allow(clippy::unwrap_used, reason = \"a test may stop at a broken answer\")]\n\n"
            f"mod world;\n\nuse kit_db::{{check_queries, unused_files}};\n{uses}"
            "use world::World;\n\n#[tokio::test]\nasync fn every_query_fits_the_database() {\n"
            "    let world = World::new().await;\n    let mut context = world.context();\n"
            f"    let found = check_queries(&mut context, {rust}::QUERIES).await.unwrap();\n"
            "    assert!(found.is_empty(), \"{found:?}\");\n"
            "    let folder = std::path::Path::new(env!(\"CARGO_MANIFEST_DIR\"));\n"
            "    if folder.join(\"queries\").is_dir() {\n"
            f"        let left = unused_files(folder, \"queries\", {rust}::QUERIES).unwrap();\n"
            "        assert!(left.is_empty(), \"{left:?}\");\n    }\n"
            "    assert_eq!(world.db.ask(\"SELECT count(*) FROM kit.modules WHERE name = "
            f"'{rust}'\"), \"1\");\n}}\n{body}")


def suite_test(module, rust, name):
    return (f"{HEAD}//! The fake passes the suite of its interface.\n\n"
            "#![allow(clippy::unwrap_used, reason = \"a test may stop at a broken answer\")]\n\n"
            "use core::future::{Future, ready};\n\nuse kit_contract::suite::Bench;\n"
            f"use {rust}::{name}Door;\nuse {rust}_fake::{name}Fake;\n\nstruct Fake;\n\n"
            f"impl Bench for Fake {{\n    type Door = {name}Door<{name}Fake>;\n\n"
            "    fn stage(&self, given: &str) -> impl Future<Output = Self::Door> + Send {\n"
            f"        ready({name}Door({name}Fake::samples(given).unwrap()))\n    }}\n\n"
            "    fn effects(&self, door: &Self::Door) -> impl Future<Output = usize> + Send {\n"
            "        ready(door.0.effects())\n    }\n}\n\n#[tokio::test]\n"
            "async fn the_fake_passes_the_suite() {\n"
            f"    assert_eq!({rust}::suite::run(&Fake).await, Vec::<String>::new());\n}}\n")


def cases(operations, errors):
    rows = []
    for effect, op, *_ in operations:
        rows.append({"name": f"{op} answers", "operation": op, "request": {}, "answer": {}})
        if effect != "reads":
            rows.append({"name": f"{op}, a second request", "operation": op,
                         "request": {}, "answer": {}})
    rows += [{"name": reason, "operation": "", "given": "", "request": {},
              "refusal": {"code": code}} for code, reason, _ in errors]
    return "[\n" + ",\n".join("  " + json.dumps(row) for row in rows) + "\n]\n"


def main():
    if len(sys.argv) != 3 or not re.fullmatch(r"[a-z][a-z-]*", sys.argv[1]) \
            or not sys.argv[2].isdigit() or len(sys.argv[2]) > 4:
        sys.exit(__doc__)
    module, rust = sys.argv[1], sys.argv[1].replace("-", "_")
    migration = f"{int(sys.argv[2]):04}_{rust}"
    if not pathlib.Path("migrations").is_dir():
        sys.exit("run this in the workspace folder wallet/backend")
    name, operations, errors, title = read_module(module)
    home = f"modules/{module}"
    other = [p for p in pathlib.Path("migrations").glob(f"{migration[:4]}_*.sql")
             if p.stem != migration]
    if other:
        sys.exit(f"the number of the migration is taken by {other[0]}")
    write(f"{home}/Cargo.toml", manifest(module, rust))
    write(f"{home}/src/lib.rs", library(module, rust, name, errors, title, migration))
    write(f"{home}/src/module.rs", implementation(name, operations))
    write(f"{home}/src/queries.rs", queries(rust))
    write(f"migrations/{migration}.sql", migration_text(rust))
    write(f"{home}/cases.json", cases(operations, errors))
    write(f"{home}/tests/server/world.rs", world(module, rust, name))
    write(f"{home}/tests/server/main.rs", tests(module, rust, name, operations))
    write(f"fakes/{module}-fake/Cargo.toml", fake_manifest(module))
    write(f"fakes/{module}-fake/tests/suite.rs", suite_test(module, rust, name))
    print("next: make wallet-registers; set class and retry of each error in src/lib.rs")


if __name__ == "__main__":
    main()
