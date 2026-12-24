-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

INSERT INTO report.sent (run_id, receiver) VALUES ($1, $2)
ON CONFLICT (run_id, receiver) DO NOTHING
