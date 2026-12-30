-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- Notes that this event is handled, or gives no row if it was handled before.
INSERT INTO {module}.kit_inbox AS i (source, subject, sequence, event_id) VALUES ($1, $2, $3, $4)
ON CONFLICT (source, subject) DO UPDATE
SET sequence = excluded.sequence, event_id = excluded.event_id
WHERE i.sequence < excluded.sequence
RETURNING i.sequence
