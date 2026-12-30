-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT p.id, p.contact_key, p.protected_key FROM party.party AS p
WHERE p.key_version < $1 AND p.state <> 'erased' ORDER BY p.key_version, p.id LIMIT $2
