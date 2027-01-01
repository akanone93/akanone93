-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
-- How often this machine or person was wrong within the window, with the row locked.
INSERT INTO cards.cash_tries AS t (kind, who, began_ms, wrong) VALUES ($1, $2, $3, 0)
ON CONFLICT (kind, who) DO UPDATE SET
    began_ms = CASE WHEN t.began_ms <= $3 - $4 THEN $3 ELSE t.began_ms END,
    wrong = CASE WHEN t.began_ms <= $3 - $4 THEN 0 ELSE t.wrong END
RETURNING t.wrong
