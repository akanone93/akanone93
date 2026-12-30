-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT EXISTS (SELECT 1 FROM risk.signal_entry AS e
    WHERE e.source = $1 AND e.code = $2 AND e.key = $3 AND e.sign = 1) LIMIT 1
