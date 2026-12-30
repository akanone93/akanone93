-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- Whether the session and the key with this thumbprint have ended, and whether the list of each
-- owner was complete at most 5 seconds ago.
SELECT EXISTS (SELECT 1 FROM {module}.kit_copy_ended AS e WHERE e.session = $1),
    EXISTS (SELECT 1 FROM {module}.kit_copy_thumbprints AS t WHERE t.thumbprint = $2),
    EXISTS (SELECT 1 FROM {module}.kit_copy_list AS l WHERE l.owner = 'identity'
        AND l.as_of > statement_timestamp() - interval '5 seconds'),
    EXISTS (SELECT 1 FROM {module}.kit_copy_list AS l WHERE l.owner = 'staff'
        AND l.as_of > statement_timestamp() - interval '5 seconds')
