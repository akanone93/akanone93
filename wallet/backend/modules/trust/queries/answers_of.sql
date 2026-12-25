-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT quote_id, warning, answer, shown_at FROM trust.warning_answer
WHERE party_id = $1
ORDER BY shown_at DESC, quote_id LIMIT 100
