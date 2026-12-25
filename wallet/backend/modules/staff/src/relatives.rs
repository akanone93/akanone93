// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Declared relatives (STF-015): the person declares, an access administrator confirms. A
//! declaration closes the record from the moment it is made, and no operation takes it back.

use kit_contract::Admitted;
use kit_db::{RowId, Tx};
use kit_errors::GeneralError;

use crate::fault::Fault;
use crate::module::{Core, asking, staff_row, standing};
use crate::queries::{AddRelative, ConfirmOne, Relative};
use crate::{
    ConfirmRelativeRequest, ConfirmRelativeResponse, DeclareRelativeRequest,
    DeclareRelativeResponse, Outside, StaffError, op,
};

impl<O: Outside + 'static> Core<O> {
    pub(crate) async fn declare_relative(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::DeclareRelative>,
        request: &DeclareRelativeRequest,
    ) -> Result<DeclareRelativeResponse, Fault> {
        let (by, _) = asking(admitted)?;
        self.rules(tx).await?.fresh()?;
        standing(tx, &[by], None).await?;
        let row = (staff_row(by), RowId::new(request.party_id.to_bytes()));
        tx.run::<AddRelative>(row).await?;
        let (confirmed,) = tx.optional::<Relative>(row).await?.ok_or(Fault::Damaged)?;
        Ok(DeclareRelativeResponse { confirmed })
    }

    pub(crate) async fn confirm_relative(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::ConfirmRelative>,
        request: &ConfirmRelativeRequest,
    ) -> Result<ConfirmRelativeResponse, Fault> {
        let (by, _) = asking(admitted)?;
        self.rules(tx).await?.fresh()?;
        if by == request.person_id {
            return Err(StaffError::SamePerson.into());
        }
        standing(tx, &[by], Some(request.person_id)).await?;
        let party = RowId::new(request.party_id.to_bytes());
        let row = (staff_row(request.person_id), party);
        let found = tx.optional::<Relative>(row).await?;
        let (confirmed,) = found.ok_or(Fault::General(GeneralError::NotFound))?;
        if !confirmed {
            tx.run::<ConfirmOne>((row.0, party, staff_row(by))).await?;
        }
        Ok(ConfirmRelativeResponse { confirmed: true })
    }
}
