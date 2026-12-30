-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT c.id, c.party_id, c.new_value FROM party.phone_change AS c
WHERE c.state = 'cooling_off' AND c.effective_at <= clock_timestamp()
ORDER BY c.effective_at LIMIT 1
