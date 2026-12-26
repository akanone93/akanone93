-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

SELECT h.state, coalesce(h.proposed_by, ''), coalesce(h.approved_by, '')
FROM lending.hardship AS h WHERE h.id = $1::text::uuid AND h.loan_id = $2 LIMIT 1
