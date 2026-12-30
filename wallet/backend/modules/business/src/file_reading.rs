// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Reading payment files (BUS-043): only the accounts that a right of the person covers, and
//! for staff without names and accounts.

use kit_contract::Admitted;
use kit_db::{Cause, Context};
use kit_flow::{Boundary, Moment};
use serde_json::{Value, json};

use crate::access::{Member, Touches};
use crate::file_answer::answer_part;
use crate::file_head::{Head, closed, head};
use crate::module::{accept, acting, is_staff, read_answer};
use crate::orders::parsed;
use crate::queries::{FilePage, FileShown, ListFileRows};
use crate::{
    BusinessFileState, BusinessModule, Fault, GetFileRequest, GetFileResponse, ListFilesRequest,
    ListFilesResponse, op,
};

impl BusinessModule {
    pub(crate) async fn do_list_files(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::ListFiles>,
        request: ListFilesRequest,
    ) -> Result<ListFilesResponse, Fault> {
        let named = request.account_id.map(|id| id.to_string());
        let (account, wallets, salaries) = if is_staff(admitted) {
            (named.ok_or(Fault::invalid("account_id"))?, None, Vec::new())
        } else {
            let who = acting(admitted)?;
            let member = self.require(ctx, who, &VIEWERS).await?;
            if named.is_some_and(|n| n != member.account) {
                return Err(Fault::not_found());
            }
            let seen = |name| {
                let seen = member.wallets.iter().filter(|w| sees(&member, name, w));
                seen.cloned().collect::<Vec<String>>()
            };
            let (files, salaries) = (seen(VIEWERS[0]), seen(VIEWERS[1]));
            (member.account, Some(files), salaries)
        };
        let state = request.state.map(BusinessFileState::code);
        let after = request.page_token.map(|t| t.as_str().to_owned());
        let rows = ctx
            .read_boxed(|rx| {
                let (account, wallets, after) = (&account, &wallets, &after);
                let salaries = &salaries;
                Box::pin(async move {
                    let wallets: Option<Vec<&str>> = wallets
                        .as_ref()
                        .map(|w| w.iter().map(String::as_str).collect());
                    let salaries: Vec<&str> = salaries.iter().map(String::as_str).collect();
                    let params = (
                        &**account,
                        state,
                        wallets.as_deref(),
                        after.as_deref(),
                        Some(&*salaries),
                    );
                    rx.all::<ListFileRows>(params).await
                })
            })
            .await?;
        let text = rows.into_iter().next().ok_or(Fault::Damaged("answer"))?.0;
        read_answer(&text)
    }

    pub(crate) async fn do_get_file(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::GetFile>,
        request: GetFileRequest,
    ) -> Result<GetFileResponse, Fault> {
        let staff = is_staff(admitted);
        let member = if staff {
            None
        } else {
            let who = acting(admitted)?;
            Some(self.require(ctx, who, &VIEWERS).await?)
        };
        let file = request.file_id.to_string();
        let after = match &request.page_token {
            Some(token) => token
                .as_str()
                .parse()
                .map_err(|_| Fault::invalid("page_token"))?,
            None => 0_i32,
        };
        self.boundaries.step_boundary(Boundary::new(
            "business.GetFile",
            "read_file",
            Moment::BeforeChange,
        ));
        let account = member.as_ref().map(|m| &*m.account);
        let (found, lines, sums) = ctx
            .transaction_boxed(Cause::operation("business.GetFile"), |tx| {
                let file = &file;
                Box::pin(async move {
                    let found = head(tx, file, account).await?;
                    let row = tx.optional::<FilePage>((file, after, 101_i64)).await?;
                    let lines = parsed(&row.ok_or(Fault::Damaged("answer"))?.0)?;
                    let row = tx.optional::<FileShown>((file,)).await?;
                    let sums = parsed(&row.ok_or(Fault::Damaged("answer"))?.0)?;
                    Ok::<_, Fault>((found, lines, sums))
                })
            })
            .await?;
        let salary = found.service() == "salary";
        let mut hidden = salary;
        if let Some(member) = member {
            let wallet = found.word("wallet");
            let [files, salaries] = VIEWERS;
            let full = sees(&member, if salary { salaries } else { files }, wallet);
            if !(full || salary && sees(&member, files, wallet)) {
                return Err(Fault::not_found());
            }
            hidden = salary && !full;
        }
        if found.word("currency").is_empty() {
            return Err(closed(&found));
        }
        if hidden {
            return header_only(&found);
        }
        let mut lines = lines.as_array().cloned().unwrap_or_default();
        let more = lines.len() > 100;
        lines.truncate(100);
        let last = lines
            .last()
            .and_then(|l| l.get("row"))
            .and_then(Value::as_u64);
        if staff {
            // For staff without names and accounts.
            for line in &mut lines {
                if let Some(line) = line.as_object_mut() {
                    for key in ["targetId", "targetMasked", "referenceRef", "noteRef"] {
                        line.remove(key);
                    }
                }
            }
        }
        let mut answer = json!({ "file": found.0.get("file"), "lines": lines, "sums": sums });
        let ended = matches!(found.word("state"), "finished" | "stopped" | "discarded");
        if let (false, true, Some(object)) = (staff, ended, answer.as_object_mut()) {
            let format = found.word("format");
            let part = answer_part(format, &request.file_id.to_string(), &lines, after, more);
            object.insert("answerPart".to_owned(), json!(part));
        }
        if let (true, Some(last), Some(object)) = (more, last, answer.as_object_mut()) {
            object.insert("nextPageToken".to_owned(), json!(last.to_string()));
        }
        accept(answer)
    }
}

/// Who sees files: of payments to others, and of salaries.
const VIEWERS: [&str; 2] = ["company.files.view", "company.salary.view"];

/// Whether the person sees files of this account.
fn sees(member: &Member, name: &str, wallet: &str) -> bool {
    let touches = Touches {
        wallet: Some(wallet),
        amount: None,
    };
    member.may(&[name], false, touches)
}

/// Number of lines and total, and nothing that says more (BUS-050).
fn header_only(found: &Head) -> Result<GetFileResponse, Fault> {
    let mut file = found.0.get("file").cloned().unwrap_or_default();
    if let Some(file) = file.as_object_mut() {
        for key in ["feeTotal", "fileHash", "itemsHash"] {
            file.remove(key);
        }
        for key in ["warnings", "faulty", "leftOut"] {
            file.insert(key.to_owned(), json!(0));
        }
    }
    accept(json!({ "file": file, "lines": [], "sums": [] }))
}
