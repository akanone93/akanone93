-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE trust.protection SET lift_tries = lift_tries + 1,
    lift_next_at = transaction_timestamp() + least(power(2, lift_tries), 60) * interval '1 second'
WHERE party_id = $1 AND lift_no = $2 AND stop_state = 'lifting'
