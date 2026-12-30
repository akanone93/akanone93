-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (SELECT movement.stop_container($1, $2, $3) AS answer)
SELECT d.answer FROM done AS d
