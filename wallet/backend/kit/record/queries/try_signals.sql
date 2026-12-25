-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE {module}.kit_records SET tried = least(tried, 1000000) + 1 WHERE (chain, seq) IN (
    SELECT chain, seq FROM {module}.kit_records
    WHERE kind = 'signal' AND monitored_at IS NULL ORDER BY n LIMIT 100)
RETURNING n, chain, seq, entry, tried
