-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE cards.topup SET state = $2, outside_card = coalesce($3, outside_card),
    taken_ms = coalesce($4, taken_ms)
WHERE id = $1::text::uuid
