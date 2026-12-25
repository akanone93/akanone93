-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- The number of the last list of an owner.
SELECT l.n FROM {module}.kit_copy_list AS l WHERE l.owner = $1
