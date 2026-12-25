-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- Removes passes that nobody can use any more.
WITH past AS (
    SELECT p.session, p.nonce, p.op FROM {module}.kit_passes AS p
    WHERE p.until < $1
    ORDER BY p.until LIMIT 1000 FOR UPDATE SKIP LOCKED
)
DELETE FROM {module}.kit_passes AS p USING past
WHERE p.session = past.session AND p.nonce = past.nonce AND p.op = past.op
RETURNING p.nonce
