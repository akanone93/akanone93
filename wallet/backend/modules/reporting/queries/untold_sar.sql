-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

SELECT id, case_id FROM report.sar WHERE NOT told ORDER BY id LIMIT 100
