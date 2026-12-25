-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (SELECT n.person, n.right_of, n.ends_at FROM staff.notice_unused($1) AS n)
SELECT d.person, d.right_of, d.ends_at FROM done AS d
