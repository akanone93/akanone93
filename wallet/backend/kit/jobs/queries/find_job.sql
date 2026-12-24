-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- What a job with this name and key was given, and its state.
SELECT j.content, j.state FROM {module}.kit_jobs AS j WHERE j.name = $1 AND j.key = $2 LIMIT 1
