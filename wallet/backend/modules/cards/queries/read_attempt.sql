-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT r.seq::bigint, r.asked_minor FROM cards.recovery AS r
WHERE r.debt_id = $1::text::uuid AND r.taken_minor IS NULL LIMIT 1
