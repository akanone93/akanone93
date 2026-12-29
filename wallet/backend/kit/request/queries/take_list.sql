-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- Takes the next list of an owner; false for any other number.
SELECT {module}.kit_take_list($1, $2, $3, $4::text::jsonb)
