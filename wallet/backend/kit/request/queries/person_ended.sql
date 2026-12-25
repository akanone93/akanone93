-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- Whether identity has ended this person.
SELECT EXISTS (SELECT 1 FROM {module}.kit_copy_persons AS p WHERE p.party = $1 AND p.blocked)
