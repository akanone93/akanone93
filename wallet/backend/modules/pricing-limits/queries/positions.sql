-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT currency, units FROM pricing.positions ORDER BY currency
LIMIT 1000
