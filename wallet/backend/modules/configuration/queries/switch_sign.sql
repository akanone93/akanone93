-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (SELECT config.sign_switch($1, $2, $3, $4, $5, $6, $7::text::timestamptz) AS signed)
SELECT d.signed FROM done AS d
