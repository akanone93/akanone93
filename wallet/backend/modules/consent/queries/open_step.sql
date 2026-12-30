-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT count(*) FROM consent.incident_step AS s
WHERE s.incident_id = $1::text::uuid AND s.sent_at IS NULL
LIMIT 1
