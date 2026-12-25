-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

SELECT u.upload, u.version, u.size, u.sha256, u.received, u.parts, u.done FROM migration.upload AS u
WHERE u.run_id = $1 AND u.object_type = $2 ORDER BY u.upload DESC LIMIT 1
