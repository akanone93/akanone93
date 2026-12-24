-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT id FROM config.release
WHERE state = 'scheduled' AND effective_at <= clock_timestamp()
ORDER BY effective_at, id
LIMIT 100
