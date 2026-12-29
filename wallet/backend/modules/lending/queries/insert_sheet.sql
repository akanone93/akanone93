-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

INSERT INTO lending.sheet (application_id, version, borrower, fact_sheet_ref)
SELECT a.id, $2, a.borrower, $3 FROM lending.application AS a WHERE a.id = $1
ON CONFLICT (application_id, version) DO NOTHING
