-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE consent.incident_receiver SET told_at = $3, receipt = $4
WHERE incident_id = $1::text::uuid AND receiver = $2 AND told_at IS NULL
