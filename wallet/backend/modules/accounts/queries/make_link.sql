-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (SELECT m.link::text AS link, m.made FROM accounts.make_link($1::text::jsonb) AS m)
SELECT d.link, d.made FROM done AS d
