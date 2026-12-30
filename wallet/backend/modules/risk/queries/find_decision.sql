-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT d.record FROM risk.decision AS d WHERE d.id = $1 LIMIT 1
