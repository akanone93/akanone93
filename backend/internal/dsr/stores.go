// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package dsr

import (
	"context"
	"encoding/hex"
	"encoding/json"
	"fmt"
	"regexp"
	"slices"

	"github.com/jackc/pgx/v5/pgtype"

	"github.com/nightCode42/plux3/backend/internal/storage"
	"github.com/nightCode42/plux3/backend/internal/storage/dbgen"
	"github.com/nightCode42/plux3/backend/internal/ussd/profiles"
)

// exportFunc reads at most limit documents of a subject from one store.
type exportFunc func(ctx context.Context, q *dbgen.Queries, s resolved, limit int32) ([][]byte, error)

// eraseFunc deletes a subject's rows from one store and returns how many.
type eraseFunc func(ctx context.Context, q *dbgen.Queries, s resolved) (int64, error)

// executor is how one store of the map is exported and erased.
type executor struct {
	// store is the Name of the store in the personal-data map.
	store  string
	export exportFunc
	erase  eraseFunc
}

// UserData is the access to what is kept for the end users of the apps. An
// end user is found by hashes under keys of their app, which this package
// does not have. Each method runs in the caller's transaction.
type UserData interface {
	// Pseudonym names an end user without saying who they are, always the
	// same; it is nil when the app holds nothing about anybody.
	Pseudonym(ctx context.Context, q *dbgen.Queries, organization, app, user string) ([]byte, error)
	// Hashes returns every hash an end user may be stored under.
	Hashes(ctx context.Context, q *dbgen.Queries, organization, app, user string) ([][]byte, error)
	// Export returns at most limit records of an end user as JSON.
	Export(ctx context.Context, q *dbgen.Queries, organization, app, user string, limit int32) ([][]byte, error)
	// Erase deletes the records of an end user and returns how many.
	Erase(ctx context.Context, q *dbgen.Queries, organization, app, user string) (int64, error)
}

// NumberHash returns the pseudonym under which a number is kept in an app, in
// the caller's transaction. It is nil when the app has none for anybody.
type NumberHash func(ctx context.Context, q *dbgen.Queries, organization, app, number string) ([]byte, error)

// PersonHash returns the hash under which the institution's identity of a person
// is kept for the approvals in the app, as NumberHash does for a number.
type PersonHash func(ctx context.Context, q *dbgen.Queries, organization, app, person string) ([]byte, error)

// StorageDelegates names, in an archive and in the tombstones, what an
// institution keeps for the end users of an app itself. It is not in the
// personal-data map, which lists the tables of Plux.
const StorageDelegates = "storage_delegates"

// Institutions is the access to what institutions keep for the end users of
// their apps (CHN-017). It answers over the network, so its methods run
// outside a transaction.
type Institutions interface {
	// Export returns the records of an end user as JSON. It may stop once
	// they are over the budget in bytes, never before.
	Export(ctx context.Context, organization, app, user string, budget int64) ([][]byte, error)
	// Erase has the records of an end user deleted and returns how many the
	// institutions say there were, also beside an error.
	Erase(ctx context.Context, organization, app, user string) (int64, error)
}

// executors returns the executors of a kind of subject, in the fixed order
// erasure follows. A device's record comes last, after its credentials. So do
// the profiles of an end user, which lead from the institution's identity to
// the numbers: an erasure that stopped half way still finds them when it is
// repeated.
func executors(kind Kind, o Options) []executor {
	switch kind {
	case KindEndUser:
		return slices.Concat(
			endUserExecutors(o.UserData), numberExecutors(), []executor{profileExecutor()},
			approvalExecutors(personOf(o.PersonHash)),
		)
	case KindUser:
		return userExecutors()
	default:
		return deviceExecutors()
	}
}

// endUserExecutors are the stores keyed by an end user of an app.
func endUserExecutors(users UserData) []executor {
	return []executor{
		{
			store: "user_data",
			export: func(ctx context.Context, q *dbgen.Queries, s resolved, limit int32) ([][]byte, error) {
				return users.Export(ctx, q, storage.ID(s.org), s.app, s.user, limit)
			},
			erase: func(ctx context.Context, q *dbgen.Queries, s resolved) (int64, error) {
				return users.Erase(ctx, q, storage.ID(s.org), s.app, s.user)
			},
		},
	}
}

// numberForm is a number in E.164.
var numberForm = regexp.MustCompile(`^\+[1-9][0-9]{6,14}$`)

// findEndUser completes an end user with the hashes the stores know them by:
// those of the institution's identity for them, and those of their numbers. A
// request that names a number has it. For one that names the identity, the
// profiles of the text channels link the two, once a session had both.
func findEndUser(ctx context.Context, q *dbgen.Queries, o Options, s resolved) (resolved, error) {
	org := storage.ID(s.org)
	var err error
	if s.users, err = o.UserData.Hashes(ctx, q, org, s.app, s.user); err != nil {
		return s, fmt.Errorf("find the person: %w", err)
	}
	if numberForm.MatchString(s.user) {
		number, err := o.NumberHash(ctx, q, org, s.app, s.user)
		if err != nil {
			return s, fmt.Errorf("find the number: %w", err)
		}
		if number != nil {
			s.numbers = [][]byte{number}
		}
		return s, nil
	}
	if s.numbers, err = profiles.Numbers(ctx, q, org, s.app, s.users); err != nil {
		return s, fmt.Errorf("find the numbers: %w", err)
	}
	return s, nil
}

// profileExecutor is the store of what a person chose on a text channel. Its
// rows have the hash of the number and, once the institution knew the person,
// that of its identity for them, so a request that has either finds them.
func profileExecutor() executor {
	return executor{
		store: "text_channel_profiles",
		export: func(ctx context.Context, q *dbgen.Queries, s resolved, limit int32) ([][]byte, error) {
			records, err := profiles.Export(ctx, q, storage.ID(s.org), s.app, profiles.Subject{UserHashes: s.users, NumberHashes: hexes(s.numbers)}, limit)
			if err != nil {
				return nil, err //nolint:wrapcheck // the caller names the store
			}
			out := make([][]byte, len(records))
			for i, r := range records {
				if out[i], err = json.Marshal(r); err != nil {
					return nil, fmt.Errorf("dsr: %w", err)
				}
			}
			return out, nil
		},
		erase: func(ctx context.Context, q *dbgen.Queries, s resolved) (int64, error) {
			return profiles.Erase(ctx, q, storage.ID(s.org), s.app, profiles.Subject{UserHashes: s.users, NumberHashes: hexes(s.numbers)}) //nolint:wrapcheck // the caller names the store
		},
	}
}

// numberExecutors are the stores keyed by the number of an end user.
func numberExecutors() []executor {
	return []executor{
		byNumber("sms_messages",
			func(ctx context.Context, q *dbgen.Queries, n numbered, limit int32) ([][]byte, error) {
				return q.DsrExportSmsMessages(ctx, dbgen.DsrExportSmsMessagesParams{OrganizationID: n.org, AppID: n.app, NumberHashes: n.hashes, RowLimit: limit})
			},
			func(ctx context.Context, q *dbgen.Queries, n numbered) (int64, error) {
				return q.DsrEraseSmsMessages(ctx, dbgen.DsrEraseSmsMessagesParams{OrganizationID: n.org, AppID: n.app, NumberHashes: n.hashes})
			}),
		byNumber("ussd_pushes",
			func(ctx context.Context, q *dbgen.Queries, n numbered, limit int32) ([][]byte, error) {
				return q.DsrExportUssdPushes(ctx, dbgen.DsrExportUssdPushesParams{OrganizationID: n.org, AppID: n.app, NumberHashes: n.hashes, RowLimit: limit})
			},
			func(ctx context.Context, q *dbgen.Queries, n numbered) (int64, error) {
				return q.DsrEraseUssdPushes(ctx, dbgen.DsrEraseUssdPushesParams{OrganizationID: n.org, AppID: n.app, NumberHashes: n.hashes})
			}),
		byNumber("ussd_push_actions",
			func(ctx context.Context, q *dbgen.Queries, n numbered, limit int32) ([][]byte, error) {
				return q.DsrExportUssdPushActions(ctx, dbgen.DsrExportUssdPushActionsParams{OrganizationID: n.org, AppID: n.app, NumberHashes: n.hashes, RowLimit: limit})
			},
			func(ctx context.Context, q *dbgen.Queries, n numbered) (int64, error) {
				return q.DsrEraseUssdPushActions(ctx, dbgen.DsrEraseUssdPushActionsParams{OrganizationID: n.org, AppID: n.app, NumberHashes: n.hashes})
			}),
		byNumber("analytics_text_events",
			func(ctx context.Context, q *dbgen.Queries, n numbered, limit int32) ([][]byte, error) {
				return q.DsrExportTextEvents(ctx, dbgen.DsrExportTextEventsParams{OrganizationID: n.org, AppID: n.app, NumberHashes: hexes(n.hashes), RowLimit: limit})
			},
			func(ctx context.Context, q *dbgen.Queries, n numbered) (int64, error) {
				return q.DsrEraseTextEvents(ctx, dbgen.DsrEraseTextEventsParams{OrganizationID: n.org, AppID: n.app, NumberHashes: hexes(n.hashes)})
			}),
		byNumber("ussd_test_numbers",
			func(ctx context.Context, q *dbgen.Queries, n numbered, limit int32) ([][]byte, error) {
				return q.DsrExportTestNumbers(ctx, dbgen.DsrExportTestNumbersParams{OrganizationID: n.org, AppID: n.app, NumberHashes: hexes(n.hashes), RowLimit: limit})
			},
			func(ctx context.Context, q *dbgen.Queries, n numbered) (int64, error) {
				return q.DsrEraseTestNumbers(ctx, dbgen.DsrEraseTestNumbersParams{OrganizationID: n.org, AppID: n.app, NumberHashes: hexes(n.hashes)})
			}),
	}
}

// approver is whom the stores of approvals are searched for: a device, or a
// person of an app.
type approver struct {
	device, app pgtype.UUID
	hash        []byte
}

// deviceOf searches by the device.
func deviceOf(_ context.Context, _ *dbgen.Queries, s resolved) (approver, bool, error) {
	return approver{device: s.id}, true, nil
}

// personOf searches by a person. It finds nobody in an app that keeps no hashes.
func personOf(hash PersonHash) func(context.Context, *dbgen.Queries, resolved) (approver, bool, error) {
	return func(ctx context.Context, q *dbgen.Queries, s resolved) (approver, bool, error) {
		app, err := storage.UUID(s.app)
		if err != nil {
			return approver{}, false, fmt.Errorf("dsr: %w", err)
		}
		h, err := hash(ctx, q, storage.ID(s.org), s.app, s.user)
		if err != nil {
			return approver{}, false, fmt.Errorf("dsr: find the person: %w", err)
		}
		return approver{app: app, hash: h}, h != nil, nil
	}
}

// approvalExecutors are the stores of the approvals in the registered app
// (USSD-028), which are keyed by a device and by a person.
func approvalExecutors(find func(context.Context, *dbgen.Queries, resolved) (approver, bool, error)) []executor {
	return []executor{
		{
			store: "device_end_users",
			export: func(ctx context.Context, q *dbgen.Queries, s resolved, limit int32) ([][]byte, error) {
				a, ok, err := find(ctx, q, s)
				if err != nil || !ok {
					return nil, err
				}
				return q.DsrExportDeviceEndUsers(ctx, dbgen.DsrExportDeviceEndUsersParams{OrganizationID: s.org, DeviceID: a.device, AppID: a.app, PersonHash: a.hash, RowLimit: limit})
			},
			erase: func(ctx context.Context, q *dbgen.Queries, s resolved) (int64, error) {
				a, ok, err := find(ctx, q, s)
				if err != nil || !ok {
					return 0, err
				}
				return q.DsrEraseDeviceEndUsers(ctx, dbgen.DsrEraseDeviceEndUsersParams{OrganizationID: s.org, DeviceID: a.device, AppID: a.app, PersonHash: a.hash})
			},
		},
		{
			store: "inapp_approvals",
			export: func(ctx context.Context, q *dbgen.Queries, s resolved, limit int32) ([][]byte, error) {
				a, ok, err := find(ctx, q, s)
				if err != nil || !ok {
					return nil, err
				}
				return q.DsrExportInAppApprovals(ctx, dbgen.DsrExportInAppApprovalsParams{OrganizationID: s.org, DeviceID: a.device, AppID: a.app, PersonHash: a.hash, RowLimit: limit})
			},
			erase: func(ctx context.Context, q *dbgen.Queries, s resolved) (int64, error) {
				a, ok, err := find(ctx, q, s)
				if err != nil || !ok {
					return 0, err
				}
				return q.DsrEraseInAppApprovals(ctx, dbgen.DsrEraseInAppApprovalsParams{OrganizationID: s.org, DeviceID: a.device, AppID: a.app, PersonHash: a.hash})
			},
		},
	}
}

// numbered is an end user of an app as the stores of numbers know them.
type numbered struct {
	org, app pgtype.UUID
	hashes   [][]byte
}

// hexes are hashes as the stores that keep them as text write them.
func hexes(hashes [][]byte) []string {
	out := make([]string, len(hashes))
	for i, h := range hashes {
		out[i] = hex.EncodeToString(h)
	}
	return out
}

// byNumber is a store keyed by the hash of a number. It holds nothing of a
// person none of whose numbers is known.
func byNumber(store string,
	export func(context.Context, *dbgen.Queries, numbered, int32) ([][]byte, error),
	erase func(context.Context, *dbgen.Queries, numbered) (int64, error),
) executor {
	of := func(s resolved) (numbered, error) {
		app, err := storage.UUID(s.app)
		if err != nil {
			return numbered{}, fmt.Errorf("dsr: %w", err)
		}
		return numbered{org: s.org, app: app, hashes: s.numbers}, nil
	}
	return executor{
		store: store,
		export: func(ctx context.Context, q *dbgen.Queries, s resolved, limit int32) ([][]byte, error) {
			n, err := of(s)
			if err != nil || len(n.hashes) == 0 {
				return nil, err
			}
			return export(ctx, q, n, limit)
		},
		erase: func(ctx context.Context, q *dbgen.Queries, s resolved) (int64, error) {
			n, err := of(s)
			if err != nil || len(n.hashes) == 0 {
				return 0, err
			}
			return erase(ctx, q, n)
		},
	}
}

// deviceExecutors are the stores keyed by a device.
func deviceExecutors() []executor {
	return slices.Concat(deviceEventExecutors(), approvalExecutors(deviceOf), deviceStateExecutors())
}

// deviceEventExecutors are the device-keyed stores of what a device sent.
func deviceEventExecutors() []executor {
	return []executor{
		{
			store: "telemetry_events",
			export: func(ctx context.Context, q *dbgen.Queries, s resolved, limit int32) ([][]byte, error) {
				return q.DsrExportTelemetryEvents(ctx, dbgen.DsrExportTelemetryEventsParams{OrganizationID: s.org, DeviceID: s.id, RowLimit: limit})
			},
			erase: func(ctx context.Context, q *dbgen.Queries, s resolved) (int64, error) {
				return q.DsrEraseTelemetryEvents(ctx, dbgen.DsrEraseTelemetryEventsParams{OrganizationID: s.org, DeviceID: s.id})
			},
		},
		{
			store: "analytics_events",
			export: func(ctx context.Context, q *dbgen.Queries, s resolved, limit int32) ([][]byte, error) {
				return q.DsrExportAnalyticsEvents(ctx, dbgen.DsrExportAnalyticsEventsParams{OrganizationID: s.org, DeviceID: s.id, RowLimit: limit})
			},
			erase: func(ctx context.Context, q *dbgen.Queries, s resolved) (int64, error) {
				return q.DsrEraseAnalyticsEvents(ctx, dbgen.DsrEraseAnalyticsEventsParams{OrganizationID: s.org, DeviceID: s.id})
			},
		},
		{
			store: "session_replays",
			export: func(ctx context.Context, q *dbgen.Queries, s resolved, limit int32) ([][]byte, error) {
				return q.DsrExportSessionReplays(ctx, dbgen.DsrExportSessionReplaysParams{OrganizationID: s.org, DeviceID: s.id, RowLimit: limit})
			},
			erase: func(ctx context.Context, q *dbgen.Queries, s resolved) (int64, error) {
				return q.DsrEraseSessionReplays(ctx, dbgen.DsrEraseSessionReplaysParams{OrganizationID: s.org, DeviceID: s.id})
			},
		},
		{
			store: "device_push_tokens",
			export: func(ctx context.Context, q *dbgen.Queries, s resolved, limit int32) ([][]byte, error) {
				return q.DsrExportDevicePushTokens(ctx, dbgen.DsrExportDevicePushTokensParams{OrganizationID: s.org, DeviceID: s.id, RowLimit: limit})
			},
			erase: func(ctx context.Context, q *dbgen.Queries, s resolved) (int64, error) {
				return q.DsrErasePushTokens(ctx, dbgen.DsrErasePushTokensParams{OrganizationID: s.org, DeviceID: s.id})
			},
		},
		{
			store: "dev_pairing_attempts",
			export: func(ctx context.Context, q *dbgen.Queries, s resolved, limit int32) ([][]byte, error) {
				return q.DsrExportDevPairingAttempts(ctx, dbgen.DsrExportDevPairingAttemptsParams{OrganizationID: s.org, DeviceID: s.id, RowLimit: limit})
			},
			erase: func(ctx context.Context, q *dbgen.Queries, s resolved) (int64, error) {
				return q.DsrEraseDevPairingAttempts(ctx, dbgen.DsrEraseDevPairingAttemptsParams{OrganizationID: s.org, DeviceID: s.id})
			},
		},
	}
}

// deviceKeyExecutors are the stores of the public keys of a device.
func deviceKeyExecutors() []executor {
	return []executor{
		{
			store: "device_sca_keys",
			export: func(ctx context.Context, q *dbgen.Queries, s resolved, limit int32) ([][]byte, error) {
				return q.DsrExportDeviceSCAKeys(ctx, dbgen.DsrExportDeviceSCAKeysParams{OrganizationID: s.org, DeviceID: s.id, RowLimit: limit})
			},
			erase: func(ctx context.Context, q *dbgen.Queries, s resolved) (int64, error) {
				return q.DsrEraseSCAKeys(ctx, dbgen.DsrEraseSCAKeysParams{OrganizationID: s.org, DeviceID: s.id})
			},
		},
		{
			store: "device_request_keys",
			export: func(ctx context.Context, q *dbgen.Queries, s resolved, limit int32) ([][]byte, error) {
				return q.DsrExportDeviceRequestKeys(ctx, dbgen.DsrExportDeviceRequestKeysParams{OrganizationID: s.org, DeviceID: s.id, RowLimit: limit})
			},
			erase: func(ctx context.Context, q *dbgen.Queries, s resolved) (int64, error) {
				return q.DsrEraseRequestKeys(ctx, dbgen.DsrEraseRequestKeysParams{OrganizationID: s.org, DeviceID: s.id})
			},
		},
	}
}

// deviceStateExecutors are the device-keyed stores of what the server holds
// about a device: its keys, tokens, bundles and the device itself.
func deviceStateExecutors() []executor {
	return append(deviceKeyExecutors(), []executor{
		{
			store: "device_tokens",
			export: func(ctx context.Context, q *dbgen.Queries, s resolved, limit int32) ([][]byte, error) {
				return q.DsrExportDeviceTokens(ctx, dbgen.DsrExportDeviceTokensParams{OrganizationID: s.org, DeviceID: s.id, RowLimit: limit})
			},
			erase: func(ctx context.Context, q *dbgen.Queries, s resolved) (int64, error) {
				return q.DsrEraseDeviceTokens(ctx, dbgen.DsrEraseDeviceTokensParams{OrganizationID: s.org, DeviceID: s.id})
			},
		},
		{
			store: "error_group_devices",
			export: func(ctx context.Context, q *dbgen.Queries, s resolved, limit int32) ([][]byte, error) {
				return q.DsrExportErrorGroupDevices(ctx, dbgen.DsrExportErrorGroupDevicesParams{OrganizationID: s.org, DeviceID: s.id, RowLimit: limit})
			},
			erase: func(ctx context.Context, q *dbgen.Queries, s resolved) (int64, error) {
				return q.DsrEraseErrorGroupDevices(ctx, dbgen.DsrEraseErrorGroupDevicesParams{OrganizationID: s.org, DeviceID: s.id})
			},
		},
		{
			store: "dev_session_devices",
			export: func(ctx context.Context, q *dbgen.Queries, s resolved, limit int32) ([][]byte, error) {
				return q.DsrExportDevSessionDevices(ctx, dbgen.DsrExportDevSessionDevicesParams{OrganizationID: s.org, DeviceID: s.id, RowLimit: limit})
			},
			erase: func(ctx context.Context, q *dbgen.Queries, s resolved) (int64, error) {
				return q.DsrEraseDevSessionDevices(ctx, dbgen.DsrEraseDevSessionDevicesParams{OrganizationID: s.org, DeviceID: s.id})
			},
		},
		{
			store: "device_bundles",
			export: func(ctx context.Context, q *dbgen.Queries, s resolved, limit int32) ([][]byte, error) {
				return q.DsrExportDeviceBundles(ctx, dbgen.DsrExportDeviceBundlesParams{OrganizationID: s.org, DeviceID: s.id, RowLimit: limit})
			},
			erase: func(ctx context.Context, q *dbgen.Queries, s resolved) (int64, error) {
				return q.DsrEraseDeviceBundles(ctx, dbgen.DsrEraseDeviceBundlesParams{OrganizationID: s.org, DeviceID: s.id})
			},
		},
		{
			store: "device_installs",
			export: func(ctx context.Context, q *dbgen.Queries, s resolved, limit int32) ([][]byte, error) {
				return q.DsrExportDeviceInstalls(ctx, dbgen.DsrExportDeviceInstallsParams{OrganizationID: s.org, DeviceID: s.id, RowLimit: limit})
			},
			erase: func(ctx context.Context, q *dbgen.Queries, s resolved) (int64, error) {
				return q.DsrEraseDeviceInstalls(ctx, dbgen.DsrEraseDeviceInstallsParams{OrganizationID: s.org, DeviceID: s.id})
			},
		},
		{
			store: "reconstructions",
			export: func(ctx context.Context, q *dbgen.Queries, s resolved, limit int32) ([][]byte, error) {
				return q.DsrExportReconstructions(ctx, dbgen.DsrExportReconstructionsParams{OrganizationID: s.org, DeviceID: s.id, RowLimit: limit})
			},
			erase: func(ctx context.Context, q *dbgen.Queries, s resolved) (int64, error) {
				return q.DsrEraseReconstructions(ctx, dbgen.DsrEraseReconstructionsParams{OrganizationID: s.org, DeviceID: s.id})
			},
		},
		{
			store: "devices",
			export: func(ctx context.Context, q *dbgen.Queries, s resolved, limit int32) ([][]byte, error) {
				return q.DsrExportDevice(ctx, dbgen.DsrExportDeviceParams{OrganizationID: s.org, ID: s.id, RowLimit: limit})
			},
			erase: func(ctx context.Context, q *dbgen.Queries, s resolved) (int64, error) {
				return q.DsrEraseDevice(ctx, dbgen.DsrEraseDeviceParams{OrganizationID: s.org, ID: s.id})
			},
		},
	}...)
}

// userExecutors are the stores keyed by a pseudonymous user.
func userExecutors() []executor {
	return []executor{
		{
			store: "notifications",
			export: func(ctx context.Context, q *dbgen.Queries, s resolved, limit int32) ([][]byte, error) {
				return q.DsrExportNotifications(ctx, dbgen.DsrExportNotificationsParams{OrganizationID: s.org, UserID: s.id, RowLimit: limit})
			},
			erase: func(ctx context.Context, q *dbgen.Queries, s resolved) (int64, error) {
				return q.DsrEraseNotifications(ctx, dbgen.DsrEraseNotificationsParams{OrganizationID: s.org, UserID: s.id})
			},
		},
		{
			store: "notification_subscriptions",
			export: func(ctx context.Context, q *dbgen.Queries, s resolved, limit int32) ([][]byte, error) {
				return q.DsrExportNotificationSubscriptions(ctx, dbgen.DsrExportNotificationSubscriptionsParams{OrganizationID: s.org, SubjectID: s.id, RowLimit: limit})
			},
			erase: func(ctx context.Context, q *dbgen.Queries, s resolved) (int64, error) {
				return q.DsrEraseNotificationSubscriptions(ctx, dbgen.DsrEraseNotificationSubscriptionsParams{OrganizationID: s.org, SubjectID: s.id})
			},
		},
	}
}
