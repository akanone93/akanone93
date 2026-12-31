// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

/// The sync isolate (SYN-010, L-6): network I/O, patching, hashing and
/// every write to the release store happen here, never on the UI isolate.
/// The UI isolate sends commands and receives [SyncEvent]s and results.
library;

import 'dart:async';
import 'dart:developer' as developer;
import 'dart:io' show FileSystemException;
import 'dart:isolate';

import 'package:flutter/foundation.dart';
import 'package:flutter/services.dart';
import 'package:http/http.dart' as http;
import 'package:plux_flutter/src/actions/action_error.dart';
import 'package:plux_flutter/src/actions/send_sms.dart';
import 'package:plux_flutter/src/data/failure.dart';
import 'package:plux_flutter/src/data/gateway.dart';
import 'package:plux_flutter/src/data/live_config.dart';
import 'package:plux_flutter/src/data/transport.dart' show DataResponse;
import 'package:plux_flutter/src/errors/plux_exception.dart';
import 'package:plux_flutter/src/functions/invoke_function.dart';
import 'package:plux_flutter/src/reconstruction/import.dart';
import 'package:plux_flutter/src/reconstruction/reconstruction.dart';
import 'package:plux_flutter/src/replay/replay_outbox.dart';
import 'package:plux_flutter/src/schema/limits.g.dart';
import 'package:plux_flutter/src/sealed/application_session.dart';
import 'package:plux_flutter/src/secure/secret_input.dart';
import 'package:plux_flutter/src/security/app_approval.dart';
import 'package:plux_flutter/src/security/attestation.dart';
import 'package:plux_flutter/src/security/device_keys.dart';
import 'package:plux_flutter/src/security/sca.dart';
import 'package:plux_flutter/src/security/security_config.dart';
import 'package:plux_flutter/src/store/baseline.dart';
import 'package:plux_flutter/src/store/directory_sync.dart';
import 'package:plux_flutter/src/store/kv_store.dart' show SecretStore;
import 'package:plux_flutter/src/store/pointer.dart';
import 'package:plux_flutter/src/store/release_store.dart';
import 'package:plux_flutter/src/sync/api_client.dart';
import 'package:plux_flutter/src/sync/control_sync.dart';
import 'package:plux_flutter/src/sync/device_targeting.dart';
import 'package:plux_flutter/src/sync/downloader.dart';
import 'package:plux_flutter/src/sync/gateway_agent.dart';
import 'package:plux_flutter/src/sync/object_access.dart';
import 'package:plux_flutter/src/sync/push_token.dart';
import 'package:plux_flutter/src/sync/sync_engine.dart';
import 'package:plux_flutter/src/sync/sync_event.dart';
import 'package:plux_flutter/src/telemetry/events.dart';
import 'package:plux_flutter/src/telemetry/outbox.dart';

/// Everything the sync isolate needs, sent to it once.
final class SyncWorkerConfig {
  /// Creates the configuration.
  const SyncWorkerConfig({
    required this.storeRoot,
    required this.endpoint,
    required this.sync,
    required this.httpClient,
    required this.credentials,
    required this.deviceKeys,
    required this.attestation,
    this.configSecrets,
    this.sessionSecrets,
    this.parallelism = 4,
    this.baseline,
    this.rootIsolateToken,
  });

  /// The release store's directory.
  final String storeRoot;

  /// The server.
  final Uri endpoint;

  /// The sync's configuration.
  final SyncConfig sync;

  /// Creates the HTTP client, inside the isolate (Cronet, `URLSession` or
  /// `dart:io`).
  final http.Client Function() httpClient;

  /// Creates the credential store, inside the isolate.
  final CredentialStore Function() credentials;

  /// Creates the device keys, inside the isolate (SEC-001).
  final DeviceKeys Function() deviceKeys;

  /// Creates the platform attestation, inside the isolate (SEC-002).
  final Attestation Function() attestation;

  /// Creates the secret store that keeps the remote security
  /// configuration, inside the isolate (SEC-182); without it the device
  /// runs on the built-in defaults.
  final SecretStore Function()? configSecrets;

  /// Creates the store of the session with the application, wrapped by a key
  /// in secure hardware, inside the isolate (SEC-111); without it a session
  /// lasts for one run.
  final SecretStore Function()? sessionSecrets;

  /// Downloads at once (SYN-010).
  final int parallelism;

  /// Reads a baseline on the sync isolate; a test's stand-in for the
  /// host's assets, which [SyncWorker.start] serves instead (SYN-007).
  final BaselineReader? baseline;

  /// Lets the isolate use platform channels (key storage).
  final RootIsolateToken? rootIsolateToken;
}

/// What the sync isolate did to the store as the launch began.
final class WorkerLaunch {
  const WorkerLaunch._(this.before, this.pointer, this.baselineError);

  /// The release that was active before the launch was counted (SYN-006).
  final int? before;

  /// The pointer afterwards: another active release than [before] means that
  /// this one failed its trial.
  final StorePointer pointer;

  /// Why the baseline was refused, if it was (SYN-007).
  final PluxException? baselineError;
}

/// The host's baseline as [SyncWorker.start] serves it: its [assets] port,
/// and its index `baseline.json`, which the launch always reads.
typedef _ServedBaseline = ({SendPort assets, Uint8List? index});

/// A command to the sync isolate.
sealed class _Command {
  const _Command(this.reply);
  final SendPort reply;
}

final class _Sync extends _Command {
  const _Sync(super.reply, this.context);
  final SyncContext context;
}

/// Collects the store's garbage; replies the pointer. It waits for a running
/// sync, whose finished downloads no record names yet.
final class _CollectGarbage extends _Command {
  const _CollectGarbage(super.reply);
}

/// Verifies and installs a reconstruction release (SEC-142).
final class _Reconstruction extends _Command {
  const _Reconstruction(super.reply, this.release);
  final PluxReconstruction release;
}

final class _Settle extends _Command {
  const _Settle(super.reply);
}

/// Reads the security settings in force.
final class _Settings extends _Command {
  const _Settings(super.reply);
}

/// Re-attests the device now (SEC-006).
final class _Reattest extends _Command {
  const _Reattest(super.reply);
}

/// Has the server hold the push token, or none (SYN-060).
final class _PushToken extends _Command {
  const _PushToken(super.reply, this.token);
  final PluxPushToken? token;
}

/// Reports the active release and what the user saw it in (SEC-142).
final class _ReportInstalled extends _Command {
  const _ReportInstalled(super.reply, this.sequence, this.context);
  final int sequence;
  final InstalledContext context;
}

final class _Flush extends _Command {
  const _Flush(super.reply, this.perRequest);
  final int perRequest;
}

/// What the isolate handles while a sync runs, on a port of its own: the
/// commands are read one after the other, and a sync can wait for minutes
/// for the device's allowance.
///
/// What goes here shares only the device's token with a sync, or is made to
/// run beside one, as the control check is ([SyncEngine.checkControl]). The
/// enrolment of a transaction key is not: it can register the device.
sealed class _Aside {
  const _Aside();
}

/// An [_Aside] with a [reply].
sealed class _AsideCall extends _Aside {
  const _AsideCall(this.reply);
  final SendPort reply;

  /// Whether it waits for a re-attestation asked for before it, so that it
  /// carries the token that follows (SEC-025).
  bool get afterReattestation => true;
}

/// Checks the signed control document once (SYN-060). It waits for nothing:
/// a re-attestation waits for a running sync, and a kill switch must not.
final class _Control extends _AsideCall {
  const _Control(super.reply);

  @override
  bool get afterReattestation => false;
}

/// A change of the store's pointer.
enum _PointerOp { activate, markHealthy, recordFailure, revert }

/// Changes the store's pointer; replies the pointer afterwards. Each [op] is
/// one step that a sync allows for: the sync adds the staged release to the
/// pointer as it is then. An activation or a revert that waited for a sync
/// would keep the release a control document orders off the screen too.
final class _Pointer extends _AsideCall {
  const _Pointer(super.reply, this.op);
  final _PointerOp op;

  @override
  bool get afterReattestation => false;
}

/// A request through the gateway (SEC-030); replies a [DataResponse] or a
/// [DataFailure].
final class _Gateway extends _AsideCall {
  const _Gateway(super.reply, this.request);
  final GatewayRequest request;
}

/// The authentication of a request to the gateway's HTTP route (SEC-030);
/// replies a [GatewayRoute] or a [DataFailure].
final class _GatewayRoute extends _AsideCall {
  const _GatewayRoute(super.reply, this.request);
  final GatewayRouteRequest request;
}

/// The next request of a stored object as this device (DEP-041); replies an
/// [ObjectRequest], or the [ApiError] or [PluxException] that kept the
/// device from making one.
final class _ObjectRequest extends _AsideCall {
  const _ObjectRequest(super.reply, this.object);
  final StoredObject object;
}

/// A declared SMS to send (CHN-027); replies true or a [DataFailure].
final class _SendSms extends _AsideCall {
  const _SendSms(super.reply, this.send);
  final Future<void> Function(GatewayAgent) send;
}

/// A call about what waits for the user in the app (USSD-028); replies its
/// result or a [DataFailure].
final class _Approval extends _AsideCall {
  const _Approval(super.reply, this.send);
  final Future<Object> Function(GatewayAgent) send;
}

/// What a page may know of the session with the application (SEC-111);
/// replies an [ApplicationUser].
final class _ApplicationUser extends _AsideCall {
  const _ApplicationUser(super.reply);
}

/// The request key's public half (SEC-110); replies a record of it.
final class _RequestKey extends _AsideCall {
  const _RequestKey(super.reply);
}

/// Whom a typed secret is sealed to.
final class _SecretReceiver extends _AsideCall {
  const _SecretReceiver(super.reply);
}

/// Ends the waits of the sync's downloads; no reply.
final class _GiveUp extends _Aside {
  const _GiveUp();
}

/// How the server answered an [ObjectRequest]; no reply.
final class _ObjectAnswered extends _Aside {
  const _ObjectAnswered(this.request, this.nonce, this.refused);
  final ObjectRequest request;
  final String? nonce;
  final bool refused;
}

/// A challenge for a transaction (SEC-027); replies a
/// [TransactionChallenge] or a [DataFailure].
final class _Challenge extends _AsideCall {
  const _Challenge(super.reply, this.dataSource, this.operation, this.summary);
  final String dataSource;
  final String operation;
  final Uint8List summary;
}

/// A request for the challenge that confirms a function invocation
/// (FN-020, SEC-027); replies a [TransactionChallenge] or a [DataFailure].
final class _InvocationChallenge extends _AsideCall {
  const _InvocationChallenge(
    super.reply,
    this.function,
    this.version,
    this.input,
    this.summary,
  );
  final String function;
  final int version;
  final Uint8List input;
  final Uint8List summary;
}

/// A call of a server-placed function (FN-020); replies a
/// [FunctionInvokeReply] or a [DataFailure].
final class _InvokeFunction extends _AsideCall {
  const _InvokeFunction(
    super.reply,
    this.function,
    this.version,
    this.input,
    this.key,
    this.userToken,
    this.attest,
    this.challengeId,
    this.signature,
  );
  final String function;
  final int version;
  final Uint8List input;
  final String key;
  final String? userToken;
  final bool attest;
  final String challengeId;
  final Uint8List? signature;
}

/// Makes sure the device has an SCA key registered (SEC-027); replies a bool
/// or a [DataFailure].
final class _EnrolSca extends _Command {
  const _EnrolSca(super.reply);
}

/// Reads a `live` configuration value (DAT-094); replies a
/// [LiveConfigValue] or a [DataFailure].
final class _ReadConfig extends _AsideCall {
  const _ReadConfig(super.reply, this.key);
  final String key;
}

/// Events to buffer; no reply (ADR-0034).
final class _Record {
  const _Record(this.lines, this.maxBytes);
  final List<String> lines;
  final int maxBytes;
}

/// A closed session replay to store (ANL-050); no reply.
final class _ReplayRecord {
  const _ReplayRecord(this.replay, this.maxFiles);
  final Map<String, Object?> replay;
  final int maxFiles;
}

/// Deletes every stored replay, whose consent was withdrawn; no reply.
final class _ReplayPurge {
  const _ReplayPurge();
}

/// Ends the isolate once the commands sent before it are handled; no reply.
final class _Close {
  const _Close();
}

/// Categories whose buffered events are deleted; no reply.
final class _Purge {
  const _Purge(this.categories);
  final Set<TelemetryCategory> categories;
}

/// The UI isolate's handle on the sync isolate. It also carries the device's
/// requests to the gateway, because that isolate holds the token and the
/// DPoP key (SEC-030), and gives a download made elsewhere the two headers
/// of each request it makes (DEP-041).
final class SyncWorker
    implements
        GatewayTransport,
        ChallengeSource,
        InvocationChallenges,
        AppApprovals,
        ConfigSource,
        FunctionServer,
        SmsServer,
        ObjectAccess {
  SyncWorker._(
    this._isolate,
    this._commands,
    this._asides,
    this._startSettings,
    this.launched,
  );

  /// Starts the sync isolate and, with [launch], the launch in it: imports a
  /// newer baseline (SYN-007), activates a staged release (SYN-004) and
  /// counts the launch (SYN-006), in the one answer this isolate waits for;
  /// each answer waits for the platform's main thread, which lays out the
  /// window while an app starts (NFR-001).
  ///
  /// [baselineAssets] is the directory of the host's assets holding the
  /// baseline `plux pull` wrote, if any, and [baselineIndex] its
  /// `baseline.json`. The host's assets are readable only on this isolate:
  /// `rootBundle` needs the services binding, which a background isolate
  /// does not have. So this isolate serves each file the launch asks for,
  /// moving its bytes across rather than copying them into a message; the
  /// sync isolate verifies and stores them (L-6).
  static Future<SyncWorker> start(
    SyncWorkerConfig config, {
    bool launch = false,
    String? baselineAssets,
    Uint8List? baselineIndex,
  }) async {
    final ready = ReceivePort();
    final assets = launch && baselineAssets != null ? ReceivePort() : null;
    assets?.listen((m) async {
      final (path, reply) = m as (String, SendPort);
      reply.send(await _loadAsset('$baselineAssets/$path'));
    });
    try {
      final isolate = await Isolate.spawn(_main, (
        config,
        launch: launch,
        baseline: assets == null
            ? null
            : (assets: assets.sendPort, index: baselineIndex),
        ready: ready.sendPort,
      ), debugName: 'plux-sync');
      // The isolate answers with its ports, the settings it read and the
      // launch, so that none needs a round trip of its own (QA-007).
      final (commands, asides, settings, launched) =
          await ready.first as (SendPort, SendPort, Object?, Object?);
      final worker = SyncWorker._(
        isolate,
        commands,
        asides,
        settings,
        launched is WorkerLaunch ? launched : null,
      );
      switch (launched) {
        case final PluxException e:
          await worker.close();
          throw e;
        case _Failure(:final message):
          await worker.close();
          throw StateError(message);
      }
      return worker;
    } finally {
      ready.close();
      assets?.close();
    }
  }

  final Isolate _isolate;
  final SendPort _commands;

  /// Where an [_Aside] goes.
  final SendPort _asides;
  final Object? _startSettings;

  /// The launch [start] began, or null when it was not asked for one.
  final WorkerLaunch? launched;

  Future<SyncResult>? _running;

  /// Syncs once, reporting events to [onEvent]; a sync already running is
  /// joined rather than started twice (ADR-0021). [context] is what the UI
  /// isolate knows of the device and its user for rollout targeting
  /// (REL-051).
  Future<SyncResult> sync(
    void Function(SyncEvent) onEvent, {
    SyncContext context = const SyncContext(),
  }) {
    final running = _running;
    if (running != null) return running;
    final port = ReceivePort();
    final done = Completer<SyncResult>();
    port.listen((m) {
      if (m is SyncEvent) onEvent(m);
      if (m is SyncResult) {
        done.complete(m);
        port.close();
      }
    });
    _commands.send(_Sync(port.sendPort, context));
    return _running = done.future.whenComplete(() => _running = null);
  }

  /// Fetches, verifies and keeps the signed control document, and carries
  /// out the forced rollback it orders (SYN-060, REL-060). It does not wait
  /// for a sync that is running. Never throws.
  Future<ControlOutcome> control() async =>
      await _ask(_Control.new) as ControlOutcome;

  /// Verifies a reconstruction release and installs it as the store's
  /// active release (SEC-142, SEC-052); the moment its manifest describes.
  /// Throws the [PluxException] that failed verification.
  Future<PluxReconstructionMoment> importReconstruction(
    PluxReconstruction release,
  ) async =>
      await _ask((p) => _Reconstruction(p, release))
          as PluxReconstructionMoment;

  /// The security settings in force when the isolate started, as
  /// [loadSettings] reads them; throws [StateError] when they could not be
  /// read (SEC-182).
  SecuritySettings? get startSettings => switch (_startSettings) {
    final _Failure f => throw StateError(f.message),
    final s => s as SecuritySettings?,
  };

  /// The security settings in force: the stored configuration once it has
  /// verified against its hash again, else the built-in defaults; null
  /// when the worker keeps no configuration (SEC-182).
  Future<SecuritySettings?> loadSettings() async =>
      await _ask(_Settings.new) as SecuritySettings?;

  /// Activates the staged release (SYN-004).
  Future<StorePointer> activate() => _change(_PointerOp.activate);

  /// Records that the launch reached a healthy point.
  Future<StorePointer> markHealthy() => _change(_PointerOp.markHealthy);

  /// Records a failure attributed to Plux (SYN-006).
  Future<StorePointer> recordFailure() => _change(_PointerOp.recordFailure);

  /// Reverts to the last known good release.
  Future<StorePointer> revert() => _change(_PointerOp.revert);

  /// Collects garbage.
  Future<StorePointer> collectGarbage() async =>
      await _ask(_CollectGarbage.new) as StorePointer;

  Future<StorePointer> _change(_PointerOp op) async =>
      await _ask((p) => _Pointer(p, op)) as StorePointer;

  @override
  Future<DataResponse> call(GatewayRequest request) async =>
      await _ask((p) => _Gateway(p, request)) as DataResponse;

  /// What a page may know of the session that the last run left.
  Future<ApplicationUser> applicationUser() async =>
      await _ask(_ApplicationUser.new) as ApplicationUser;

  /// The public half of the request key, or null when the host does not ask
  /// for one.
  Future<EcPublicKey?> requestKey() async =>
      (await _ask(_RequestKey.new) as ({EcPublicKey? key})).key;

  /// Whom a typed secret is sealed to (SEC-112).
  Future<SecretReceiver> secretReceiver() async =>
      await _ask(_SecretReceiver.new) as SecretReceiver;

  @override
  Future<GatewayRoute> route(GatewayRouteRequest request) async =>
      await _ask((p) => _GatewayRoute(p, request)) as GatewayRoute;

  @override
  Future<ObjectRequest> objectRequest(StoredObject object) async =>
      await _ask((p) => _ObjectRequest(p, object)) as ObjectRequest;

  @override
  void objectAnswered(
    ObjectRequest request, {
    String? nonce,
    bool refused = false,
  }) => _asides.send(_ObjectAnswered(request, nonce, refused));

  @override
  Future<LiveConfigValue> read(String key) async =>
      await _ask((p) => _ReadConfig(p, key)) as LiveConfigValue;

  @override
  Future<TransactionChallenge> challenge({
    required String dataSource,
    required String operation,
    required Uint8List summaryJcs,
  }) async {
    try {
      return await _ask((p) => _Challenge(p, dataSource, operation, summaryJcs))
          as TransactionChallenge;
    } on DataFailure catch (f) {
      throw PluxException(f.code, f.message);
    }
  }

  @override
  Future<TransactionChallenge> invocationChallenge({
    required String function,
    required int version,
    required Uint8List input,
    required Uint8List summaryJcs,
  }) async {
    try {
      return await _ask(
        (p) => _InvocationChallenge(p, function, version, input, summaryJcs),
      ) as TransactionChallenge;
    } on DataFailure catch (f) {
      throw PluxException(f.code, f.message);
    }
  }

  @override
  Future<FunctionServerReply> invoke({
    required String function,
    required int version,
    required Uint8List input,
    required String idempotencyKey,
    String? userToken,
    bool attest = false,
    String challengeId = '',
    Uint8List? signature,
  }) async {
    final r = await _ask(
      (p) => _InvokeFunction(
        p,
        function,
        version,
        input,
        idempotencyKey,
        userToken,
        attest,
        challengeId,
        signature,
      ),
    ) as FunctionInvokeReply;
    final json = r.output;
    return json != null
        ? FunctionServerOutput(json)
        : FunctionServerBusinessError(
            code: r.code!,
            messageKey: r.messageKey!,
            params: r.params!,
          );
  }

  @override
  Future<void> sendSms({
    required String plugin,
    required int pluginVersion,
    required String template,
    required Uint8List params,
    required String to,
    required String locale,
    required String idempotencyKey,
    String? userToken,
  }) async {
    await _ask(
      (p) => _SendSms(
        p,
        _smsSend(
          plugin,
          pluginVersion,
          template,
          params,
          to,
          locale,
          idempotencyKey,
          userToken,
        ),
      ),
    );
  }

  // Top-level in effect, so that the closure sent across isolates captures
  // its arguments and nothing of this handle.
  static Future<void> Function(GatewayAgent) _smsSend(
    String plugin,
    int pluginVersion,
    String template,
    Uint8List params,
    String to,
    String locale,
    String idempotencyKey,
    String? userToken,
  ) =>
      (gateway) => gateway.sendSms(
        plugin: plugin,
        pluginVersion: pluginVersion,
        template: template,
        params: params,
        to: to,
        locale: locale,
        idempotencyKey: idempotencyKey,
        userToken: userToken,
      );

  @override
  Future<AppApproval?> waitingApproval(String userToken) async {
    final reply = await _approval(_waiting(userToken));
    return (reply as ({AppApproval? waiting})).waiting;
  }

  @override
  Future<void> answerApproval(
    String userToken,
    String id, {
    Uint8List? signature,
  }) => _approval(_answer(userToken, id, signature));

  @override
  Future<void> endApprovals() => _approval(_endApprovals);

  Future<Object?> _approval(Future<Object> Function(GatewayAgent) send) async {
    try {
      return await _ask((p) => _Approval(p, send));
    } on DataFailure catch (f) {
      throw PluxException(f.code, f.message);
    }
  }

  // Static, as [_smsSend] is, for the same reason.
  static Future<Object> Function(GatewayAgent) _waiting(String userToken) =>
      (gateway) async => (waiting: await gateway.waitingApproval(userToken));

  static Future<Object> Function(GatewayAgent) _answer(
    String userToken,
    String id,
    Uint8List? signature,
  ) => (gateway) async {
    await gateway.answerApproval(userToken, id, signature);
    return true;
  };

  static Future<Object> _endApprovals(GatewayAgent gateway) async {
    await gateway.endApprovals();
    return true;
  }

  @override
  Future<bool> ensureEnrolled() async {
    try {
      return await _ask(_EnrolSca.new) as bool;
    } on DataFailure catch (f) {
      throw PluxException(f.code, f.message);
    }
  }

  Future<Object?> _ask(Object Function(SendPort) command) async {
    final port = ReceivePort();
    final message = command(port.sendPort);
    if (message is _AsideCall) {
      if (message.afterReattestation && _reattesting != null) {
        await _reattested();
      }
      _asides.send(message);
    } else {
      _commands.send(message);
    }
    final reply = await port.first;
    port.close();
    if (reply is PluxException) throw reply;
    if (reply is DataFailure) throw reply;
    if (reply is ApiError) throw reply;
    if (reply is _Failure) throw StateError(reply.message);
    return reply;
  }

  /// Buffers telemetry events, as [TelemetryLine]s, within [maxBytes]
  /// (ADR-0034). Messages to the isolate keep their order, so events
  /// recorded before a [flushTelemetry] are in it.
  void recordTelemetry(List<String> lines, int maxBytes) =>
      _commands.send(_Record(lines, maxBytes));

  /// Stores a closed session replay, at most [maxFiles] of them (ANL-050);
  /// it is sent with the next [flushTelemetry].
  void recordReplay(Map<String, Object?> replay, int maxFiles) =>
      _commands.send(_ReplayRecord(replay, maxFiles));

  /// Deletes every stored replay (SEC-161).
  void purgeReplays() => _commands.send(const _ReplayPurge());

  /// Deletes the buffered events of [categories] (SEC-161).
  void purgeTelemetry(Set<TelemetryCategory> categories) =>
      _commands.send(_Purge(categories));

  /// Sends the buffered events in batches of at most [perRequest].
  Future<TelemetryFlush> flushTelemetry(int perRequest) async =>
      await _ask((p) => _Flush(p, perRequest)) as TelemetryFlush;

  /// Offers the server fresh evidence for the device's key (SEC-006),
  /// after the telemetry sent before it: a detection is reported first.
  /// The gateway calls made after it wait for it, so that they carry the
  /// token whose level the server computed from the evidence (SEC-025).
  Future<void> reattest() {
    late final Future<void> attesting;
    attesting = _ask(_Reattest.new).whenComplete(() {
      if (identical(_reattesting, attesting)) _reattesting = null;
    });
    return _reattesting = attesting;
  }

  Future<void>? _reattesting;

  /// Completes once the running [reattest] has ended. A failure is its
  /// caller's: who waits here goes on with the token there is.
  Future<void> _reattested() async {
    try {
      await _reattesting;
    } on Object {
      // Told to the caller of [reattest].
    }
  }

  /// Tells the server that release [sequence] is active, with [context]
  /// (SEC-142). Never throws: a report that fails is lost.
  Future<void> reportInstalled(int sequence, InstalledContext context) =>
      _ask((p) => _ReportInstalled(p, sequence, context));

  /// Has the server hold [token] for the silent push (SYN-060), or none.
  /// Completes once it is noted; never throws.
  Future<void> setPushToken(PluxPushToken? token) =>
      _ask((p) => _PushToken(p, token));

  /// Completes once the isolate has handled every message sent before.
  Future<void> settle() => _ask(_Settle.new);

  /// Stops the isolate once the commands sent before are handled, so no
  /// platform call is left waiting: a reply to a call from an isolate that
  /// no longer exists aborts the app on Android. A sync whose downloads wait
  /// for a retry or for the device's allowance fails instead of waiting. One
  /// that has not ended within [grace] is killed.
  Future<void> close({Duration grace = const Duration(seconds: 5)}) async {
    final exited = ReceivePort();
    _isolate.addOnExitListener(exited.sendPort);
    _asides.send(const _GiveUp());
    Future<void> end() async {
      // The gateway calls that wait for a re-attestation are sent first.
      if (_reattesting != null) await _reattested();
      _commands.send(const _Close());
      await exited.first;
    }

    try {
      await end().timeout(grace);
    } on TimeoutException {
      _isolate.kill(priority: Isolate.immediate);
    } finally {
      exited.close();
    }
  }
}

final class _Failure {
  const _Failure(this.message);
  final String message;
}

/// The platform's HTTP client, made at its first request: the first one in
/// a process starts slowly (234 ms on a Galaxy A34), and `Plux.initialize`
/// waited for it while nothing in the launch needs it (NFR-001).
final class _FirstUseClient extends http.BaseClient {
  _FirstUseClient(this._create);

  final http.Client Function() _create;
  http.Client? _client;

  @override
  Future<http.StreamedResponse> send(http.BaseRequest request) async =>
      (_client ??= _create()).send(request);

  @override
  void close() => _client?.close();
}

Future<void> _main(
  (SyncWorkerConfig, {bool launch, _ServedBaseline? baseline, SendPort ready})
  args,
) async {
  final (config, :launch, :baseline, :ready) = args;
  // The isolate's own part of `Plux.initialize` (NFR-001).
  final span = developer.TimelineTask()..start('plux.sync.start');
  final token = config.rootIsolateToken;
  developer.TimelineTask step(String name) =>
      developer.TimelineTask(parent: span)..start('plux.sync.$name');
  final messenger = step('messenger');
  if (token != null) BackgroundIsolateBinaryMessenger.ensureInitialized(token);
  messenger.finish();
  final opening = step('store');
  final store = ReleaseStore.open(
    config.storeRoot,
    syncDirectory: syncDirectory,
  );
  opening.finish();
  final client = _FirstUseClient(config.httpClient);
  final api = PluxApiClient(client, config.endpoint);
  final outbox = TelemetryOutbox(config.storeRoot);
  final replays = ReplayOutbox(config.storeRoot);
  var bufferBytes = PluxLimit.telemetryBufferBytes.defaultValue;
  // The installed-release report the next telemetry upload carries.
  (int, InstalledContext)? pendingInstalled;
  final waits = DownloadWaits();
  final building = step('engine');
  final engine = SyncEngine(
    config: config.sync,
    store: store,
    api: api,
    downloader: Downloader(
      client,
      parallelism: config.parallelism,
      sleep: waits.sleep,
    ),
    credentials: config.credentials(),
    keys: config.deviceKeys(),
    attestation: config.attestation(),
    configSecrets: config.configSecrets?.call(),
    sessionSecrets: config.sessionSecrets?.call(),
    // The sync isolate buffers the `attestation_result` events of its own
    // registrations itself: the device authority lives here.
    onAttestation: (fields) {
      try {
        outbox.append([
          attestationResultLine(fields, DateTime.now()).encode(),
        ], bufferBytes);
      } on FileSystemException {
        // A full or unwritable disk loses events, never the sync.
      }
    },
  );
  building.finish();
  final commands = ReceivePort();
  Object? settings;
  final loading = developer.TimelineTask(parent: span)
    ..start('plux.sync.loadSettings');
  try {
    settings = await engine.loadSettings();
  } on Object catch (e) {
    settings = _Failure('$e');
  } finally {
    loading.finish();
  }
  Object? launched;
  if (launch) {
    final launching = step('launch');
    launched = await _launch(
      config,
      store,
      engine,
      baseline == null ? config.baseline : _servedBy(baseline),
    );
    launching.finish();
  }
  span.finish();
  final asides = ReceivePort();
  ready.send((commands.sendPort, asides.sendPort, settings, launched));
  // Gateway work in flight, which a close waits for: a platform call left
  // without its isolate aborts the app on Android.
  final inFlight = <Future<void>>{};
  void track(Future<void> work) {
    inFlight.add(work);
    unawaited(work.whenComplete(() => inFlight.remove(work)));
  }

  // Neither gateway calls nor a control check wait for a sync, or for each
  // other: a sync can take long, a transaction waits for the user, and a
  // kill switch must work at once.
  asides.listen((message) {
    switch (message as _Aside) {
      case _Gateway(:final reply, :final request):
        track(_serve(reply, () => engine.gateway.call(request)));
      case _ApplicationUser(:final reply):
        track(
          _serve(
            reply,
            () async =>
                await engine.gateway.applications?.user() ??
                ApplicationUser.none,
          ),
        );
      case _RequestKey(:final reply):
        track(
          _serve(
            reply,
            () async => (
              key: (await engine.gateway.applications?.requestKey?.get())
                  ?.publicKey,
            ),
          ),
        );
      case _SecretReceiver(:final reply):
        // The host's runtime asks only with an application (SEC-110).
        track(
          _serve(reply, () => engine.gateway.applications!.secretReceiver()),
        );
      case _GatewayRoute(:final reply, :final request):
        track(_serve(reply, () => engine.gateway.route(request)));
      case _Challenge(
        :final reply,
        :final dataSource,
        :final operation,
        :final summary,
      ):
        track(
          _serve(
            reply,
            () => engine.gateway.challenge(
              dataSource: dataSource,
              operation: operation,
              summaryJcs: summary,
            ),
          ),
        );
      case _InvocationChallenge(
        :final reply,
        :final function,
        :final version,
        :final input,
        :final summary,
      ):
        track(
          _serve(
            reply,
            () => engine.gateway.invocationChallenge(
              function: function,
              version: version,
              input: input,
              summaryJcs: summary,
            ),
          ),
        );
      case _InvokeFunction(
        :final reply,
        :final function,
        :final version,
        :final input,
        :final key,
        :final userToken,
        :final attest,
        :final challengeId,
        :final signature,
      ):
        track(
          _serve(
            reply,
            () => engine.gateway.invokeFunction(
              function: function,
              version: version,
              input: input,
              idempotencyKey: key,
              userToken: userToken,
              attest: attest,
              challengeId: challengeId,
              signature: signature,
            ),
          ),
        );
      case _SendSms(:final reply, :final send):
        track(_serve(reply, () => send(engine.gateway).then((_) => true)));
      case _Approval(:final reply, :final send):
        track(_serve(reply, () => send(engine.gateway)));
      case _ReadConfig(:final reply, :final key):
        track(_serve(reply, () => engine.gateway.live.read(key)));
      case _Control(:final reply):
        track(_serve(reply, engine.checkControl));
      case _Pointer(:final reply, :final op):
        _replyPointer(reply, store, switch (op) {
          _PointerOp.activate => engine.activate,
          _PointerOp.markHealthy => store.markHealthy,
          _PointerOp.recordFailure => store.recordFailure,
          _PointerOp.revert => store.revert,
        });
      case _ObjectRequest(:final reply, :final object):
        track(_authenticate(reply, () => engine.objects.objectRequest(object)));
      case _ObjectAnswered(:final request, :final nonce, :final refused):
        engine.objects.objectAnswered(request, nonce: nonce, refused: refused);
      case _GiveUp():
        waits.cancel();
    }
  });
  await for (final c in commands) {
    switch (c) {
      case _Close():
        // Nothing new starts while the work in flight ends.
        asides.close();
        await Future.wait(inFlight.toList());
        Isolate.exit();
      case _Settle(:final reply):
        reply.send(null);
      case _Settings(:final reply):
        try {
          reply.send(await engine.loadSettings());
        } on Object catch (e) {
          reply.send(_Failure('$e'));
        }
      case _Reattest(:final reply):
        try {
          await engine.reattest();
          reply.send(null);
        } on Object catch (e) {
          reply.send(_Failure('$e'));
        }
      case _PushToken(:final reply, :final token):
        track(engine.setPushToken(token));
        reply.send(null);
      case _ReportInstalled(:final reply, :final sequence, :final context):
        // Held for the telemetry upload that follows every sync, so an
        // update costs no request of its own (QA-007); a later activation
        // replaces it.
        pendingInstalled = (sequence, context);
        reply.send(null);
      case _Record(:final lines, :final maxBytes):
        try {
          bufferBytes = maxBytes;
          outbox.append(lines, maxBytes);
        } on FileSystemException {
          // A full or unwritable disk loses events, never the sync.
        }
      case _ReplayRecord(:final replay, :final maxFiles):
        try {
          replays.append(replay, maxFiles);
        } on FileSystemException {
          // A full or unwritable disk loses a replay, never the sync.
        }
      case _ReplayPurge():
        try {
          replays.purge();
        } on FileSystemException {
          // Retried at the next change of consent.
        }
      case _Purge(:final categories):
        try {
          outbox.purge(categories);
        } on FileSystemException {
          // Retried at the next change of consent.
        }
      case _Flush(:final reply, :final perRequest):
        DeviceToken? used;
        try {
          final pending = pendingInstalled;
          final installed = pending == null
              ? null
              : await engine.installedReport(pending.$1, pending.$2);
          final r = await outbox.flush(
            api: api,
            token: () async => used = await engine.recentToken(),
            appId: config.sync.appId,
            environment: config.sync.environment,
            perRequest: perRequest,
            installed: installed,
          );
          if (pending != null && identical(pendingInstalled, pending)) {
            if (installed == null || r.installed) {
              pendingInstalled = null;
            } else if (r.error == null) {
              // Refused with its batch for good: sent on its own instead.
              pendingInstalled = null;
              track(engine.reportInstalled(pending.$1, pending.$2));
            }
          }
          if (r.error?.code == 'unauthenticated') engine.forgetToken(used);
          if (r.error == null && replays.length > 0) {
            // Replays follow the events; a failure keeps them for the next
            // flush and never fails the telemetry's.
            try {
              await replays.flush(
                api: api,
                token: engine.recentToken,
                appId: config.sync.appId,
                environment: config.sync.environment,
              );
            } on Object {
              // Kept for the next flush.
            }
          }
          reply.send(r);
        } on Object catch (e) {
          reply.send(_Failure('$e'));
        }
      case _EnrolSca(:final reply):
        track(_serve(reply, engine.gateway.ensureEnrolled));
      case _Sync(:final reply, :final context):
        reply.send(await engine.run(reply.send, context: context));
        track(engine.sendPushToken());
      case _Reconstruction(:final reply, :final release):
        try {
          reply.send(
            await importReconstruction(
              reconstruction: release,
              store: store,
              keys: config.sync.keys,
              now: DateTime.now(),
              appId: config.sync.appId,
              environment: config.sync.environment,
              limits: config.sync.verifierLimits,
              supportsFeature: config.sync.supportsFeature,
            ),
          );
        } on PluxException catch (e) {
          reply.send(e);
        } on Object catch (e) {
          reply.send(_Failure('$e'));
        }
      case _CollectGarbage(:final reply):
        _replyPointer(reply, store, store.collectGarbage);
    }
  }
}

/// Begins the launch in [store], before any page shows: a baseline that is
/// newer than the active release is imported; a release staged before the
/// last exit activates (nextLaunch, or an app killed before its safe point);
/// the launch is counted. Returns the [WorkerLaunch], or what it threw.
Future<Object> _launch(
  SyncWorkerConfig config,
  ReleaseStore store,
  SyncEngine engine,
  BaselineReader? baseline,
) async {
  try {
    PluxException? refused;
    final kept = store.pointer;
    if (baseline != null && (kept.active == null || kept.staged == null)) {
      try {
        await importBaseline(
          read: baseline,
          store: store,
          keys: config.sync.keys,
          appId: config.sync.appId,
          environment: config.sync.environment,
          channel: config.sync.channel,
          limits: config.sync.verifierLimits,
          supportsFeature: config.sync.supportsFeature,
          heldBack: engine.holdsBack,
        );
      } on PluxException catch (e) {
        refused = e;
      }
    }
    if (store.pointer.staged != null) engine.activate();
    final before = store.pointer.active;
    store.beginLaunch();
    return WorkerLaunch._(before, store.pointer, refused);
  } on PluxException catch (e) {
    return e;
  } on Object catch (e) {
    return _Failure('$e');
  }
}

/// Runs [change] on [store] and replies the pointer, or what [change] threw.
void _replyPointer(SendPort reply, ReleaseStore store, void Function() change) {
  try {
    change();
    reply.send(store.pointer);
  } on PluxException catch (e) {
    reply.send(e);
  } on Object catch (e) {
    reply.send(_Failure('$e'));
  }
}

/// Runs [work] and replies its result; a failure that is not typed is
/// replied as a [DataFailure] naming only its type, since nothing it says is
/// known to be free of request content (SCH-012).
Future<void> _serve(SendPort reply, Future<Object> Function() work) async {
  try {
    reply.send(await work());
  } on DataFailure catch (f) {
    reply.send(f);
  } on Object catch (e) {
    reply.send(
      DataFailure(
        ActionErrorKind.custom,
        PluxErrorCode.dataSourceUnavailable,
        'the gateway call failed: ${e.runtimeType}',
      ),
    );
  }
}

/// Replies the request [make] authenticates, or what kept the device from
/// it. A failure that is not typed is replied by its type alone, as
/// [_serve] does.
Future<void> _authenticate(
  SendPort reply,
  Future<ObjectRequest> Function() make,
) async {
  try {
    reply.send(await make());
  } on ApiError catch (e) {
    reply.send(e);
  } on PluxException catch (e) {
    reply.send(e);
  } on Object catch (e) {
    reply.send(
      PluxException(
        PluxErrorCode.syncFailed,
        'the download could not be authenticated: ${e.runtimeType}',
      ),
    );
  }
}

/// The asset [key] of the host app, ready to send to another isolate;
/// null when the app has no such asset, and a [_Failure] when it cannot
/// be read, so the sync isolate never waits for an answer that will not
/// come.
Future<Object?> _loadAsset(String key) async {
  try {
    final data = await rootBundle.load(key);
    return TransferableTypedData.fromList([data]);
  } on FlutterError {
    return null;
  } on Object catch (e) {
    return _Failure('$e');
  }
}

/// Reads the files of [baseline], which the UI isolate serves.
BaselineReader _servedBy(_ServedBaseline baseline) => (path) async {
  if (path == 'baseline.json' && baseline.index != null) return baseline.index;
  final reply = ReceivePort();
  baseline.assets.send((path, reply.sendPort));
  final answer = await reply.first;
  reply.close();
  if (answer is _Failure) {
    throw PluxException(
      PluxErrorCode.bundleMalformed,
      'baseline file $path cannot be read: ${answer.message}',
    );
  }
  return (answer as TransferableTypedData?)?.materialize().asUint8List();
};
