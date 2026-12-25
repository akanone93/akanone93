-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE trust.protection SET lift_risk_ok = lift_risk_ok OR $3,
    lift_watch_ok = lift_watch_ok OR $4
WHERE party_id = $1 AND lift_no = $2 AND stop_state = 'lifting'
