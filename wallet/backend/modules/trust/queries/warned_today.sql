-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT count(DISTINCT quote_id), EXISTS (SELECT 1 FROM trust.warning_told WHERE day = current_date)
FROM trust.warning_answer WHERE shown_at >= current_date
LIMIT 1
