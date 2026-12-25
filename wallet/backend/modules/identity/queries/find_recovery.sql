-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
SELECT kind, state, end_reason, party_id, session_id, needs_review, expires_at, wait_until,
    completing_at IS NOT NULL, started_by, expires_at <= transaction_timestamp(), new_phone, sealed_set
FROM identity.recovery WHERE id = $1
LIMIT 1
