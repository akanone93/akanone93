-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT p.kind, p.state, p.level, p.language, p.segment, p.findable, p.birth_precision,
    p.residence, p.dob, p.gender, p.contact_key, p.protected_key
FROM party.party AS p WHERE p.id = $1
LIMIT 1
