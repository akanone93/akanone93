-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- Whether the session has ended and the key with this thumbprint, from a copy that was complete
-- at most 5 seconds ago. No row without such a copy.
SELECT EXISTS (SELECT 1 FROM {module}.kit_copy_ended AS e WHERE e.session = $1),
    (SELECT k.public FROM {module}.kit_copy_keys AS k WHERE k.thumbprint = $2 AND NOT k.ended)
FROM {module}.kit_copy_state AS c
WHERE c.one AND c.as_of > statement_timestamp() - interval '5 seconds'
