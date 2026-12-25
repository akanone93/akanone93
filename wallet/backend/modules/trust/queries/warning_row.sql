-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT party_id, answer, recorded_at IS NOT NULL, left_at IS NOT NULL,
    transaction_timestamp() >= shown_at + make_interval(secs => pause_seconds),
    transaction_timestamp() < quote_until
FROM trust.warning_answer WHERE quote_id = $1 AND warning = $2
LIMIT 1
