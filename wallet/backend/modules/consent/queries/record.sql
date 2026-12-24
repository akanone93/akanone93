-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT consent.record_json(r), r.party_id FROM consent.record AS r WHERE r.id = $1
LIMIT 1
