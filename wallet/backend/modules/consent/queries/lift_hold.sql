-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE consent.hold SET state = 'lifted', lifted_by = $2, lift_second = $3, lift_reason = $4,
    lifted_at = date_trunc('milliseconds', clock_timestamp())
WHERE id = $1::text::uuid
