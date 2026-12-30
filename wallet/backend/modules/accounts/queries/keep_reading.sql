-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE accounts.link AS l SET available = r.available, booked = r.booked, read_at = timestamptz 'epoch' + r.read_at * interval '1 millisecond', stale_told = false FROM jsonb_to_recordset($1::text::jsonb) AS r (row_id uuid, available bigint, booked bigint, read_at bigint) WHERE l.row_id = r.row_id AND l.status <> 'removed' AND (l.read_at IS NULL OR l.read_at < timestamptz 'epoch' + r.read_at * interval '1 millisecond')
