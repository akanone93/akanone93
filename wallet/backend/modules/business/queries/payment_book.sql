-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (SELECT business.book_payment($1, $2, $3, $4, $5, $6)::text AS answer)
SELECT d.answer FROM done AS d
