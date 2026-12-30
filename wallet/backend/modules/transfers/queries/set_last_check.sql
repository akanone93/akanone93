-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE transfer.payee SET last_check_id = $2, etag = etag + 1
WHERE id = $1 AND state IN ('new', 'confirmed') AND last_check_id IS DISTINCT FROM $2
