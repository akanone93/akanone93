-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- Publications happen one after the other: the row is held until the list is out. A time more
-- than 1 s ahead is not published.
UPDATE staff.list_state SET at = at WHERE one
RETURNING at <= statement_timestamp() + interval '1 second', at, n
