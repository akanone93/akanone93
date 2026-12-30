-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- In one order, so that two runs never wait for one another in a circle.
WITH who AS MATERIALIZED (
    SELECT DISTINCT l.borrower FROM lending.loan AS l WHERE l.id = ANY ($1) ORDER BY l.borrower
), done AS MATERIALIZED (SELECT lending.lock_borrower(w.borrower) AS locked FROM who AS w)
SELECT count(*) FROM done AS d
