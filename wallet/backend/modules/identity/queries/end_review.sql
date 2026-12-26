-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- The held change itself is never opened: a release asks the person anew.
INSERT INTO identity.approval_state (approval_id, state)
SELECT a.id, $2 FROM identity.approval AS a
WHERE a.id = $1
    AND (SELECT s.state FROM identity.approval_state AS s WHERE s.approval_id = a.id
        ORDER BY s.no DESC LIMIT 1) = 'review'
