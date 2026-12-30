-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (SELECT r.subject, r.nonce FROM staff.oidc_redeem($1, $2, $3, $4) AS r)
SELECT d.subject, d.nonce FROM done AS d
