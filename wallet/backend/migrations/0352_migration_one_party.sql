-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- MIG-022: one party has one old record, across every run of an environment.
CREATE UNIQUE INDEX imported_one_party ON migration.imported (environment, target)
    WHERE object_type IN ('person', 'organisation');
