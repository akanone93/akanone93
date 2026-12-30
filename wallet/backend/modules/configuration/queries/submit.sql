-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (SELECT config.submit($1, $2, $3, $4, $5::text::timestamptz) AS tag)
SELECT d.tag FROM done AS d
