-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

INSERT INTO migration.run (id, use_kind, environment, state, object_types, segments, regions, updates, prepared_by, trial_of)
VALUES ($1, $2, $3, 'prepared', string_to_array($4, ','), string_to_array($5, ','), string_to_array($6, ','), $7, $8, $9)
