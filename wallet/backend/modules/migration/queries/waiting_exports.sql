-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT e.id, e.state, e.due_at < transaction_timestamp() FROM migration.export AS e
WHERE e.state IN ('started', 'confirmed') ORDER BY e.id LIMIT 100
