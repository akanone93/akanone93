-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH told AS MATERIALIZED (SELECT movement.tell_pending($1, $2, $3) AS answer)
SELECT t.answer FROM told AS t
