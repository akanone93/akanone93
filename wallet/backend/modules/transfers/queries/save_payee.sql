-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE transfer.payee SET saved = true, nickname_ref = coalesce($2, nickname_ref),
    etag = etag + 1
WHERE id = $1 AND state <> 'removed' AND (NOT saved OR coalesce($2, nickname_ref) IS DISTINCT FROM nickname_ref)
