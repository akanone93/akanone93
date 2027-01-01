-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT r.requester_party_id FROM transfer.recall AS r WHERE r.id = $1::text::uuid
LIMIT 1
