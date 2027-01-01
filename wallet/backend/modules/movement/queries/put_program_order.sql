-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (SELECT movement.put_program_order($1, $2, $3) AS answer)
SELECT FROM done AS d
