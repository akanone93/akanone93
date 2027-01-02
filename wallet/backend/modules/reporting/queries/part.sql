-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

SELECT p.reference, p.sha256 FROM report.part p
WHERE p.run_id = split_part($1, '/', 1)::uuid AND p.attempt = split_part($1, '/', 2)::integer
    AND p.position = $2 AND NOT p.removed
LIMIT 1
