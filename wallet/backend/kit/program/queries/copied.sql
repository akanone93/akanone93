-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- Every module asks for itself: a role can have settings of its own.
-- Whether a change is told as done only when this server and a second one have it on disk.
SELECT current_setting('synchronous_standby_names') <> ''
    AND current_setting('synchronous_commit') IN ('on', 'remote_apply')
    AND current_setting('fsync') = 'on'
    AND current_setting('full_page_writes') = 'on'
    AND '{module}' <> '' AS copied
