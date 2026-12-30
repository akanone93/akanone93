-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE consent.request SET state = $2, refusal_code = $3, reason = $4,
    state_since = date_trunc('milliseconds', clock_timestamp()), version = version + 1
WHERE id = $1::text::uuid
