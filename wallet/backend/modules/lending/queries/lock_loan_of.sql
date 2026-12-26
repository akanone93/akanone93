-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

WITH done AS MATERIALIZED (SELECT k.loan_id, k.loan_state FROM lending.lock_loan_of($1) AS k)
SELECT d.loan_id, d.loan_state FROM done AS d
