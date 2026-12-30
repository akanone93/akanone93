-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT subject, movement, hits FROM risk.screening WHERE id = $1 LIMIT 1
