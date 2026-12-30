-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT min(d.at) IS NOT NULL
    AND min(d.at) <= transaction_timestamp() - interval '30 days'
FROM risk.decision AS d
LIMIT 1
