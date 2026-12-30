-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- The next events of a subject, in order, of the kinds that the subscriber wants.
SELECT o.id, o.kind, o.sequence, o.at, o.trace, o.cause_id, o.data,
    sha256(convert_to(o.data, 'UTF8'))
FROM {module}.kit_outbox AS o
WHERE o.subject = $1 AND o.sequence > $2 AND o.kind = ANY($3)
ORDER BY o.sequence
LIMIT 16
