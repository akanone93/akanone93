-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT party FROM risk.rating WHERE NOT restricted AND rating = 'prohibited' ORDER BY party LIMIT $1
