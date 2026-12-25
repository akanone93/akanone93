-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (SELECT k.outcome, k.first_answer
    FROM business.take_key($1, $2, $3, encode(sha256(convert_to($4, 'UTF8')), 'hex')) AS k)
SELECT d.outcome, d.first_answer FROM done AS d
