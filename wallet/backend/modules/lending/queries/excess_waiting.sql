-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

SELECT a.movement_id, a.loan_id, a.excess, a.source_ref FROM lending.allocation AS a
WHERE a.excess > 0 AND NOT a.excess_returned ORDER BY a.movement_id LIMIT $1
