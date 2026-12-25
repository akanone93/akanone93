-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT a.version, a.delay_days, a.minimum, a.reserve_share, a.reserve_days, a.reserve_max,
    a.pay_to, a.destination_id, a.instant,
    a.float_ceiling
FROM settlement.agreement a WHERE a.agreement_id = $1 AND a.valid_from <= transaction_timestamp()
ORDER BY a.version DESC LIMIT 1
