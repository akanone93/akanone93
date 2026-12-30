-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (
    SELECT wallet.completed_hand_over($1, $2)::text AS word
)
SELECT d.word FROM done AS d
