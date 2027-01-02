-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- What no run keeps: not the attempt that is at work, not the file of a ready run. A young
-- part may still be on its way to the store.
SELECT p.run_id, p.attempt, p.position, p.reference
FROM report.part p JOIN report.run r ON r.id = p.run_id
WHERE NOT p.removed AND NOT (r.state = 'running' AND p.attempt = r.attempts)
    AND NOT (r.state = 'ready' AND r.file_ref IS NOT DISTINCT FROM p.run_id::text || '/' || p.attempt)
    AND (r.state = 'expired' OR p.stored_at <= $1)
ORDER BY p.run_id, p.attempt, p.position
LIMIT 100
