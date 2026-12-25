-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT count(*), count(*) FILTER (WHERE e.source = 'customer')
FROM insight.entry AS e LIMIT 1
