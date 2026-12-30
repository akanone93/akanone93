-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- Publications happen one after the other: the row is held until the list is out. A time more
-- than 1 s ahead is not published.
UPDATE identity.list_state SET at = at WHERE one
RETURNING at <= statement_timestamp() + interval '1 second', at, told_at, told_position,
    pg_snapshot_xmin(pg_current_snapshot())::text, n
