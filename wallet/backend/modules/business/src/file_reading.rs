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
use crate::file_head::{closed, head};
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
        let (account, wallets) = if is_staff(admitted) {
            (named.ok_or(Fault::invalid("account_id"))?, None)
        } else {
            let who = acting(admitted)?;
            let member = self.require(ctx, who, &["company.files.view"]).await?;
            if named.is_some_and(|n| n != member.account) {
                return Err(Fault::not_found());
            }
            let seen = member.wallets.iter().filter(|w| sees(&member, w)).cloned();
            let seen: Vec<String> = seen.collect();
            (member.account, Some(seen))
        };
        let state = request.state.map(BusinessFileState::code);
        let after = request.page_token.map(|t| t.as_str().to_owned());
        let rows = ctx
            .read_boxed(|rx| {
                let (account, wallets, after) = (&account, &wallets, &after);
                Box::pin(async move {
                    let wallets: Option<Vec<&str>> = wallets
                        .as_ref()
                        .map(|w| w.iter().map(String::as_str).collect());
                    let params = (&**account, state, wallets.as_deref(), after.as_deref());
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
            Some(self.require(ctx, who, &["company.files.view"]).await?)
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
        if member.is_some_and(|m| !sees(&m, found.word("wallet"))) {
            return Err(Fault::not_found());
        }
        if found.word("currency").is_empty() {
            return Err(closed(&found));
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

/// Whether the person sees files of this account.
fn sees(member: &Member, wallet: &str) -> bool {
    let touches = Touches {
        wallet: Some(wallet),
        amount: None,
    };
    member.may(&["company.files.view"], false, touches)
}
