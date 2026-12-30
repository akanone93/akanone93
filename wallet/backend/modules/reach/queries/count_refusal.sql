-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO reach.refusal_count AS r (window_code, kind, code) VALUES ($1, $2, $3)
ON CONFLICT (window_code, day, kind, code) DO UPDATE SET total = r.total + 1
