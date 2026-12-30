-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- Which modules leave a closing without an answer, and of which ones staff know (ONB-081).
ALTER TABLE onboarding.closure
    ADD silent text[] NOT NULL DEFAULT '{}' CHECK (cardinality(silent) <= 50),
    ADD silent_told text[] NOT NULL DEFAULT '{}' CHECK (cardinality(silent_told) <= 50);
