-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT restriction, report, wallet, amount, ends_at, state FROM risk.kept WHERE movement = $1 LIMIT 1
