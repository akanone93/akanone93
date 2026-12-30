-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT v.place, v.value FROM risk.signal_values($1, $2, $3, $4, $5, $6, $7) AS v ORDER BY v.place LIMIT 200
