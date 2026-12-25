-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT DISTINCT ON (w.warning) w.warning, w.answer FROM risk.warning_answer AS w
WHERE w.party = $1 AND w.quote = $2 ORDER BY w.warning, w.id DESC LIMIT 100
