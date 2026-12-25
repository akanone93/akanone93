-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (SELECT reach.forget_customer($1, $2) AS id)
SELECT d.id FROM done AS d
