-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

INSERT INTO report.file_gone (run_id) VALUES ($1) ON CONFLICT (run_id) DO NOTHING
