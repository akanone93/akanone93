-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

SELECT p.position, p.sealed FROM migration.part AS p
WHERE p.run_id = $1 AND p.object_type = $2 AND p.upload = $3 ORDER BY p.position
LIMIT 100000
