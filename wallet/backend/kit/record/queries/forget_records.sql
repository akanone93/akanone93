-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
DELETE FROM {module}.kit_records WHERE (chain, seq) IN (
    SELECT r.chain, r.seq FROM {module}.kit_records AS r
    WHERE r.chain = $1
        AND r.seq <= (SELECT c.sent FROM {module}.kit_chains AS c WHERE c.chain = $1)
        AND (r.kind <> 'signal' OR r.monitored_at IS NOT NULL)
    ORDER BY r.seq LIMIT 1000)
