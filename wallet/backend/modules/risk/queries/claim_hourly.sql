-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE risk.completed SET hourly_at = $1 WHERE movement IN (
    SELECT c.movement FROM risk.completed AS c WHERE c.hourly_at IS NULL AND c.noted_at < $1
    ORDER BY c.noted_at LIMIT $2)
RETURNING source, destination
