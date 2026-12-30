-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE trust.protection SET order_id = $3, stop_order = $4
WHERE party_id = $1 AND stop_no = $2 AND stop_state <> 'none'
