-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
SELECT id FROM staff.session
WHERE ended_at > statement_timestamp() - interval '10 minutes'
ORDER BY ended_at, id LIMIT 10000
