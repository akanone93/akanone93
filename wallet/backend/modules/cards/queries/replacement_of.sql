-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT c.id FROM cards.card AS c WHERE c.replaces_id = $1 AND c.state <> 'cancelled'
LIMIT 1
