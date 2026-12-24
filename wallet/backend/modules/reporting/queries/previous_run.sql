-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

SELECT p.id, p.sha256 FROM report.run p JOIN report.run r ON r.family = p.family
WHERE r.id = $1 AND p.sha256 IS NOT NULL AND (p.requested_at, p.id) < (r.requested_at, r.id)
ORDER BY p.requested_at DESC, p.id DESC
LIMIT 1
