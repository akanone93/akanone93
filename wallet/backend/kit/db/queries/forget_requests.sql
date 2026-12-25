-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- Removes requests whose time is over. Those of movements have no end.
WITH past AS (
    SELECT r.key, r.principal, r.op FROM {module}.kit_requests AS r
    WHERE r.kept_until < transaction_timestamp()
    ORDER BY r.kept_until LIMIT 1000 FOR UPDATE SKIP LOCKED
)
DELETE FROM {module}.kit_requests AS r USING past
WHERE r.key = past.key AND r.principal = past.principal AND r.op = past.op
RETURNING r.key
