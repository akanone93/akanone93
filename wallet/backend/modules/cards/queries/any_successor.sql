-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
-- Whether a card has had a successor, also one that was cancelled (CRD-027).
SELECT c.id FROM cards.card AS c WHERE c.replaces_id = $1
LIMIT 1
