-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE consent.record SET last_used_at = greatest(last_used_at, $2)
WHERE id = $1 AND $2 <= clock_timestamp() AND state = 'given'
    AND (expires_at IS NULL OR expires_at > clock_timestamp())
