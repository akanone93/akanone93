-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE consent.incident_step SET sent_at = $4, receipt = $5
WHERE incident_id = $1::text::uuid AND receiver = $2 AND form = $3 AND sent_at IS NULL
