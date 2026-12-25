-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

INSERT INTO report.notified (run_id) VALUES ($1) ON CONFLICT (run_id) DO NOTHING
