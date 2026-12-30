// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Saved filters of a person. Their codes stand in addresses of portal pages (`OPS-111`).

use kit_contract::{Admitted, Code, Wire};
use kit_db::{Context, RowId, Tx};
use kit_errors::GeneralError;

use crate::fault::{DAMAGED, Fault};
use crate::once::{Once, row};
use crate::peers::Peers;
use crate::queries::{EndFilterRow, FilterId, ListFilterRows, PutFilterRow};
use crate::view::{staff_of, uuid};
use crate::{
    EndFilterRequest, EndFilterResponse, ListFiltersRequest, ListFiltersResponse, OpsFilter,
    OpsModule, PutFilterRequest, PutFilterResponse, op,
};

/// Whether a code cannot be a number or an address of a person. The database says the same.
pub(crate) fn plain(code: &str) -> bool {
    let mut digits = 0_u32;
    for c in code.chars() {
        if c.is_ascii_lowercase() {
            digits = 0;
        } else if c.is_ascii_digit() {
            digits = digits.saturating_add(1);
            if digits >= 4 {
                return false;
            }
        }
    }
    !code.contains('@') && code.len() <= 64
}

fn invalid(field: &'static str) -> Fault {
    Fault::General(GeneralError::InvalidRequest { field })
}

impl<P: Peers> OpsModule<P> {
    pub(crate) async fn filter_put(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::PutFilter>,
        request: PutFilterRequest,
    ) -> Result<PutFilterResponse, Fault> {
        let once = Once::of(&*self.peers, admitted, &request)?;
        if let Some(first) = once.answer(tx).await? {
            return Ok(first);
        }
        let owner = staff_of(admitted.principal())?.to_string();
        let codes: Vec<String> = request
            .codes
            .iter()
            .map(|c| c.as_str().to_owned())
            .collect();
        let (name, page) = (request.name.as_str(), request.page.as_str());
        let fits = (1..=20).contains(&codes.len());
        if !fits || !codes.iter().all(|c| plain(c)) || !plain(name) || !plain(page) {
            return Err(invalid("codes"));
        }
        let values = (
            RowId::new(self.fresh()),
            &*owner,
            name,
            page,
            codes.as_slice(),
        );
        tx.run::<PutFilterRow>(values).await?;
        let (id,) = tx
            .optional::<FilterId>((&owner, name))
            .await?
            .ok_or(DAMAGED)?;
        let answer = PutFilterResponse {
            filter: OpsFilter {
                filter_id: uuid(*id.as_bytes())?,
                name: request.name,
                page: request.page,
                codes: request.codes,
            },
        };
        self.entry(admitted.principal(), "ops.PutFilter", None)
            .write(tx)
            .await?;
        once.keep(tx, Some(&answer.write().to_string())).await?;
        Ok(answer)
    }

    pub(crate) async fn filter_end(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::EndFilter>,
        request: EndFilterRequest,
    ) -> Result<EndFilterResponse, Fault> {
        let once = Once::of(&*self.peers, admitted, &request)?;
        if let Some(first) = once.answer(tx).await? {
            return Ok(first);
        }
        let owner = staff_of(admitted.principal())?.to_string();
        let id = row(&request.filter_id.to_string()).ok_or_else(|| invalid("filter_id"))?;
        if tx.run::<EndFilterRow>((id, &owner)).await? != 1 {
            return Err(Fault::General(GeneralError::NotFound));
        }
        let answer = EndFilterResponse {
            filter_id: request.filter_id,
        };
        self.entry(admitted.principal(), "ops.EndFilter", None)
            .write(tx)
            .await?;
        once.keep(tx, Some(&answer.write().to_string())).await?;
        Ok(answer)
    }

    pub(crate) async fn filter_list(
        &self,
        context: &mut Context,
        admitted: &Admitted<op::ListFilters>,
        _: ListFiltersRequest,
    ) -> Result<ListFiltersResponse, Fault> {
        let owner = staff_of(admitted.principal())?.to_string();
        let rows = context
            .read_boxed(|rx| {
                let owner = owner.clone();
                Box::pin(async move { Ok::<_, Fault>(rx.all::<ListFilterRows>((&owner,)).await?) })
            })
            .await?;
        let code = |text: &str| Code::parse(text).map_err(|_| DAMAGED);
        let filters = rows
            .into_iter()
            .map(|(id, name, page, codes)| {
                Ok(OpsFilter {
                    filter_id: uuid(*id.as_bytes())?,
                    name: code(&name)?,
                    page: code(&page)?,
                    codes: codes.iter().map(|c| code(c)).collect::<Result<_, _>>()?,
                })
            })
            .collect::<Result<_, Fault>>()?;
        Ok(ListFiltersResponse { filters })
    }
}
