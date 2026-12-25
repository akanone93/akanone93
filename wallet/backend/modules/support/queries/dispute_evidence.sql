-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT kind, source, at, reference FROM support.dispute_evidence
WHERE dispute_id = $1 ORDER BY at, id LIMIT 100
