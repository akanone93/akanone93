-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT s.sent_at IS NOT NULL FROM consent.incident_step AS s
WHERE s.incident_id = $1::text::uuid AND s.receiver = $2 AND s.form = $3
LIMIT 1
