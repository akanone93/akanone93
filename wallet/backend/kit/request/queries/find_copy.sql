-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- Whether the session has ended, the key with this thumbprint and its owner, from a list of
-- this owner that was complete at most 5 seconds ago. No row without such a list and key.
SELECT EXISTS (SELECT 1 FROM {module}.kit_copy_ended AS e WHERE e.session = $1),
    k.public, k.owner
FROM {module}.kit_copy_keys AS k
JOIN {module}.kit_copy_list AS l ON l.owner = k.owner
WHERE k.thumbprint = $2 AND NOT k.ended
    AND l.as_of > statement_timestamp() - interval '5 seconds'
