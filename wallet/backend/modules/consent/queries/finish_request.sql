-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE consent.request SET state = 'finished', file_ref = $2,
    file_expires_at = date_trunc('milliseconds', clock_timestamp()) + $3::bigint * interval '1 millisecond',
    reason = NULL, version = version + 1,
    state_since = date_trunc('milliseconds', clock_timestamp())
WHERE id = $1::text::uuid
