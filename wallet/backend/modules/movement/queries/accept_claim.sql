-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
WITH done AS MATERIALIZED (SELECT movement.accept_claim($1, $2, $3, $4, $5, $6, $7, $8, $9) AS answer)
SELECT d.answer FROM done AS d
