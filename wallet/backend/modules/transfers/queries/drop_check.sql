-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE transfer.payee SET state = 'new', last_check_id = NULL, etag = etag + 1
WHERE id = $1 AND state IN ('new', 'confirmed')
