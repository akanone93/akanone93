-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- A key is taken once; an ended one never returns.
INSERT INTO {module}.kit_staff_key (credential, person, public, first_day, last_day, ended)
VALUES ($1, $2, $3, $4::text::date, $5::text::date, $6)
ON CONFLICT (credential) DO UPDATE SET ended = true
WHERE excluded.ended AND NOT kit_staff_key.ended
