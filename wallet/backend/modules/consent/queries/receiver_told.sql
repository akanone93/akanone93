-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT r.told_at IS NOT NULL, r.due_at, i.leader
FROM consent.incident_receiver AS r JOIN consent.incident AS i ON i.id = r.incident_id
WHERE r.incident_id = $1::text::uuid AND r.receiver = $2
LIMIT 1
