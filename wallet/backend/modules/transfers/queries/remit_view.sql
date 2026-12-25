-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

SELECT r.party_id, r.state FROM transfer.remittance r WHERE r.movement_id = $1
LIMIT 1
