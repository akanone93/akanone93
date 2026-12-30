-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

SELECT s.id FROM report.sar s WHERE s.id = ANY($1) ORDER BY s.id FOR UPDATE
