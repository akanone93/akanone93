-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO market.health_report (report_id, mini_app_id, calls, errors, complaints, received_at)
VALUES ($1, $2, $3, $4, $5, transaction_timestamp())
ON CONFLICT (report_id) DO NOTHING
