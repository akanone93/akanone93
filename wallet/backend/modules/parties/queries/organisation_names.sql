-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT o.party_id, o.legal_name FROM party.organisation AS o
WHERE o.party_id = ANY ($1) LIMIT 100
