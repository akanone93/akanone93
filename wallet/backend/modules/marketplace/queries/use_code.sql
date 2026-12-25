-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (SELECT u.outcome, u.party, u.app, u.scopes, u.customer_no
    FROM market.use_code(encode(sha256(convert_to($1, 'UTF8')), 'hex'), $2) AS u)
SELECT d.outcome, d.party, d.app, d.scopes, d.customer_no FROM done AS d
