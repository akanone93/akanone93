-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH failed AS (
    UPDATE support.dispute_outbox SET attempts = attempts + 1
    WHERE id = $1 AND delivered_at IS NULL RETURNING dispute_id, attempts)
INSERT INTO support.dispute_outbox (dispute_id, kind, code, priority)
SELECT f.dispute_id, 'queue', 'protection_failed', 'high' FROM failed AS f WHERE f.attempts = 1
