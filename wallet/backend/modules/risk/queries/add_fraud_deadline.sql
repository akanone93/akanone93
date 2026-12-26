-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO risk.fraud_deadline (case_id, alert_at, due_at)
VALUES ($1, transaction_timestamp() + make_interval(secs => $2::bigint * 1800),
    transaction_timestamp() + make_interval(secs => $2::bigint * 3600))
ON CONFLICT (case_id) DO NOTHING
