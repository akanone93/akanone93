-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

SELECT l.id FROM report.submission l WHERE l.id = ANY($1) ORDER BY l.id FOR UPDATE
