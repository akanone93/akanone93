-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- The last event of a subject that was handled.
SELECT i.sequence, i.event_id FROM {module}.kit_inbox AS i
WHERE i.source = $1 AND i.subject = $2
LIMIT 1
