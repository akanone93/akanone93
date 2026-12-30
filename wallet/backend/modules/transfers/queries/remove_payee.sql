-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE transfer.payee SET state = 'removed', etag = etag + 1
WHERE id = $1 AND owner_party_id = $2 AND state IN ('new', 'confirmed')
