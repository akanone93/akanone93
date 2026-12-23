// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

// Package userdata keeps for the people who use an app over a text channel
// what a phone would keep in its own storage (CHN-015, ADR-0128). Hosted is
// the store Plux hosts; it implements textrt.Store for one person.
//
// Nothing in the database says who a person is or what they keep. The person
// and the key of each record are stored as hashes under a data key of the
// app, and the record is sealed with AES-256-GCM under a key that belongs to
// that person alone. A record opens only where it was written: the app, the
// environment, the person, the collection, the key and the version are
// authenticated with it. Row-level security keeps the ussd role to the app
// and environment of the session it serves (CHN-016).
//
// The caller holds the data keys, one from each text-channel key of the app
// (internal/textkeys). This package never sees what wraps them, so the ussd
// role can use it without a signing capability (L-8); package keyring opens
// them for the api role. After a rotation a person has one hash per key that
// is still in use. Reads look under all of them,
// and a record moves to the newest key when it is written.
//
// Each record has a version, and a write names the one it read (CHN-031). A
// new record starts at the time it is made, so a record that is deleted and
// made again never takes a version somebody has read. One writer at a time
// changes the records of a person, which makes the versions and the quotas
// hold under any number of writers.
//
// Every write renews all records of the person in the environment, because
// userData.retentionDays counts the days a person does not use the app. An
// expired record is as if it were not there, also before the sweep has
// removed it. The quotas count one environment.
//
// Subjects exports and erases what is held about one person (SEC-162).
package userdata
