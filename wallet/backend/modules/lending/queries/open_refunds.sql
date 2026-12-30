-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

SELECT r.movement_id, r.loan_id, r.amount, r.source_ref FROM lending.refund AS r
WHERE NOT r.returned ORDER BY r.movement_id LIMIT $1
