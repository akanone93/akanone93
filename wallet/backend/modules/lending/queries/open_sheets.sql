-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

SELECT s.application_id, s.version, s.borrower, s.fact_sheet_ref FROM lending.sheet AS s
WHERE NOT s.sent ORDER BY s.application_id, s.version LIMIT $1
