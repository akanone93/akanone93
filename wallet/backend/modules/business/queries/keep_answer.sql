-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (SELECT business.keep_answer($1, $2, $3,
    encode(sha256(convert_to($4, 'UTF8')), 'hex'), $5) AS outcome)
SELECT d.outcome FROM done AS d
