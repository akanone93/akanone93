-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO support.search_miss AS m (language, day, query)
VALUES ($1, current_date, $2)
ON CONFLICT (language, day, query) DO UPDATE SET count = m.count + 1
