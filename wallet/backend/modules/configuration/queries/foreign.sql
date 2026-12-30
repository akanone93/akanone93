-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT count(*) FROM config.release r, config.cell c
WHERE r.snapshot_number IS NOT NULL AND (r.institution, r.environment) <> (c.institution, c.environment)
LIMIT 1
