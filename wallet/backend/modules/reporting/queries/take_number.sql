-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

INSERT INTO report.sar_counter AS c (year, last) VALUES ($1, 1)
ON CONFLICT (year) DO UPDATE SET last = c.last + 1
RETURNING last
