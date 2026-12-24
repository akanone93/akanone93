-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

SELECT DISTINCT ON (u.object_type) u.object_type, u.upload, u.done, u.sha256 FROM migration.upload AS u
WHERE u.run_id = $1 ORDER BY u.object_type, u.upload DESC
LIMIT 100000
