-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT true FROM agents.card_handout AS c WHERE c.envelope_number = $1
LIMIT 1
