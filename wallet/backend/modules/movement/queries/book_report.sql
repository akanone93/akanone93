-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
WITH done AS MATERIALIZED (SELECT movement.book_report($1, $2) AS answer)
SELECT d.answer FROM done AS d
