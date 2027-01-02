-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

SELECT p.run_id, p.attempt, p.position, p.reference FROM report.part p
WHERE p.run_id = split_part($1, '/', 1)::uuid AND p.attempt = split_part($1, '/', 2)::integer
    AND NOT p.removed
ORDER BY p.position
LIMIT 100000
