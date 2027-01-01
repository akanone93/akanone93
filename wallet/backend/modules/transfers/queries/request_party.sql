-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT r.requester_party_id FROM transfer.money_request AS r WHERE r.id = $1
LIMIT 1
