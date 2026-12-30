-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT a.version, (extract(epoch FROM a.valid_from) * 1000)::bigint FROM settlement.agreement a
WHERE a.agreement_id = $1 AND a.version > $2 AND a.valid_from <= transaction_timestamp()
ORDER BY a.version LIMIT 1
