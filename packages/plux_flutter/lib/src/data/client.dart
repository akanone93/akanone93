// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

/// The REST and GraphQL client of data sources (DAT-001, ADR-0048). It
/// builds each request from the source's configuration and parameters,
/// checks it against the plugin's declared network domains before it
/// leaves (DAT-030, SEC-080), adds the auth delegate's token and refreshes
/// it once on 401 (HST-010), bounds request and response sizes and time
/// by the limits registry (LIM-004), and records `api_call` telemetry with
/// timing and status only (ANL-001, SCH-012).
///
/// A source's route decides where a request goes (SEC-030, ADR-0056): `plux`
/// through the Plux gateway with the device's token and DPoP proof, `direct`
/// to the origin as above, unless the security profile refuses direct calls
/// (`PLX-6063`). A mutating operation of a source with a transaction mapping
/// goes through the gateway only, with the user's confirmation (SEC-027,
/// SEC-032).
library;

import 'dart:async';
import 'dart:convert';
import 'dart:typed_data';

import 'package:plux_flutter/src/actions/action_error.dart';
import 'package:plux_flutter/src/assets/image_providers.dart'
    show domainAllowed;
import 'package:plux_flutter/src/core/config.dart' show PluxAuthDelegate;
import 'package:plux_flutter/src/data/failure.dart';
import 'package:plux_flutter/src/data/gateway.dart';
import 'package:plux_flutter/src/data/mapping.dart';
import 'package:plux_flutter/src/data/spec.dart';
import 'package:plux_flutter/src/data/stream_session.dart'
    show graphqlWsProtocol;
import 'package:plux_flutter/src/data/stream_transport.dart';
import 'package:plux_flutter/src/data/transport.dart';
import 'package:plux_flutter/src/devtools_api/dev_events.dart'
    show DevNetworkCall;
import 'package:plux_flutter/src/devtools_api/dev_session.dart'
    show kPluxDevtools;
import 'package:plux_flutter/src/errors/plux_exception.dart';
import 'package:plux_flutter/src/schema/limit_values.dart';
import 'package:plux_flutter/src/schema/limits.g.dart';
import 'package:plux_flutter/src/sealed/application_security.dart';
import 'package:plux_flutter/src/sealed/application_session.dart';
import 'package:plux_flutter/src/security/confirmation_words.dart';
import 'package:plux_flutter/src/security/content_authoriser.dart';
import 'package:plux_flutter/src/security/sca.dart';

/// The data limits in force (LIM-001): the app bundle's, else the
/// registry defaults.
final class DataLimits {
  /// Creates the limits.
  const DataLimits({
    required this.requestSize,
    required this.responseSize,
    required this.requestTimeout,
    required this.pageSize,
    required this.cacheBytes,
    required this.cacheEntries,
    required this.streamMessageSize,
    required this.streamsOpen,
    required this.streamBackoffMin,
    required this.streamBackoffMax,
    required this.outboxEntries,
    required this.outboxBytes,
    required this.outboxBackoffMin,
    required this.outboxBackoffMax,
    required this.uploadSize,
    required this.downloadSize,
  });

  /// The limits of [limits], an app bundle's values by key.
  factory DataLimits.of(Map<String, int> limits) {
    int of(PluxLimit l) => limits.valueOf(l);
    return DataLimits(
      requestSize: of(PluxLimit.dataRequestSize),
      responseSize: of(PluxLimit.dataResponseSize),
      requestTimeout: Duration(milliseconds: of(PluxLimit.dataRequestTimeout)),
      pageSize: of(PluxLimit.dataPageSize),
      cacheBytes: of(PluxLimit.dataCacheBytes),
      cacheEntries: of(PluxLimit.dataCacheEntries),
      streamMessageSize: of(PluxLimit.dataStreamMessageSize),
      streamsOpen: of(PluxLimit.dataStreamsOpen),
      streamBackoffMin: Duration(
        milliseconds: of(PluxLimit.dataStreamBackoffMin),
      ),
      streamBackoffMax: Duration(
        milliseconds: of(PluxLimit.dataStreamBackoffMax),
      ),
      outboxEntries: of(PluxLimit.dataOutboxEntries),
      outboxBytes: of(PluxLimit.dataOutboxBytes),
      outboxBackoffMin: Duration(
        milliseconds: of(PluxLimit.dataOutboxBackoffMin),
      ),
      outboxBackoffMax: Duration(
        milliseconds: of(PluxLimit.dataOutboxBackoffMax),
      ),
      uploadSize: of(PluxLimit.dataUploadSize),
      downloadSize: of(PluxLimit.dataDownloadSize),
    );
  }

  /// `data.requestSize`.
  final int requestSize;

  /// `data.responseSize`.
  final int responseSize;

  /// `data.requestTimeout`.
  final Duration requestTimeout;

  /// `data.pageSize`.
  final int pageSize;

  /// `data.cacheBytes`.
  final int cacheBytes;

  /// `data.cacheEntries`.
  final int cacheEntries;

  /// `data.streamMessageSize`.
  final int streamMessageSize;

  /// `data.streamsOpen`.
  final int streamsOpen;

  /// `data.streamBackoffMin`.
  final Duration streamBackoffMin;

  /// `data.streamBackoffMax`.
  final Duration streamBackoffMax;

  /// `data.outboxEntries`.
  final int outboxEntries;

  /// `data.outboxBytes`.
  final int outboxBytes;

  /// `data.outboxBackoffMin`.
  final Duration outboxBackoffMin;

  /// `data.outboxBackoffMax`.
  final Duration outboxBackoffMax;

  /// `data.uploadSize`.
  final int uploadSize;

  /// `data.downloadSize`.
  final int downloadSize;
}

/// The auth delegate's token, refreshed at most once at a time: requests
/// answered 401 together share one refresh (HST-010).
final class AuthSession {
  /// Creates the session over the delegate [delegate] returns.
  AuthSession(this.delegate);

  /// The host's auth delegate, or null.
  final PluxAuthDelegate? Function() delegate;

  Future<String?>? _refreshing;

  /// The current token, or null.
  Future<String?> token() async => delegate()?.accessToken();

  /// A fresh token after a 401, or null; joins a refresh in progress.
  Future<String?> refresh() {
    final d = delegate();
    if (d == null) return Future.value();
    return _refreshing ??= d.refresh().whenComplete(() => _refreshing = null);
  }
}

/// Records a telemetry event, as `TelemetryRecorder.record` does.
typedef DataRecord = void Function(
  String name, {
  Map<String, Object?> fields,
  String route,
  String pluginKey,
});

/// Who asks for a request: the plugin whose domains bound it.
final class DataCaller {
  /// Creates the caller.
  const DataCaller({
    required this.pluginKey,
    required this.domains,
    this.route = '',
    this.digest = '',
    this.language = _noLanguage,
  });

  static String _noLanguage() => '';

  /// The digest of the plugin's bundle, in hex.
  final String digest;

  /// The language of the page, a BCP 47 tag.
  final String Function() language;

  /// The plugin.
  final String pluginKey;

  /// Its declared network domains (SEC-080).
  final List<String> domains;

  /// The route of the page asking, for telemetry.
  final String route;
}

/// Calls [function] for the plugin [plugin] with [input], a JSON value, and
/// completes with its output; fails with an [ActionError].
typedef SourceFunction = Future<Object?> Function(
  String plugin,
  String function,
  Object? input,
);

/// Sends the requests of data sources and operations.
final class DataClient {
  /// Creates the client.
  DataClient({
    required this.transport,
    required this.auth,
    required this.limits,
    required this.environment,
    required this.record,
    required this.report,
    this.allowCleartext = false,
    this.onSuccess,
    this.gateway,
    this.authoriser,
    this.contentAuthoriser,
    this.allowDirect = _always,
    this.minimumTransport = _mapped,
    this.disabled = _never,
    this.onUser,
    this.functions,
    this.devTap,
  });

  static bool _always() => true;
  static PluxTransport _mapped() => PluxTransport.mapped;
  static bool _never(String sourceId) => false;

  /// Calls the function of a source of kind `function`; null where the
  /// runtime has none.
  final SourceFunction? functions;

  /// Told of a session with the application that a call started, changed or
  /// ended, before the call completes (SEC-111).
  final Future<void> Function(ApplicationUser user)? onUser;

  /// Receives one [DevNetworkCall] per request while a dev session listens
  /// (DEV-020); null otherwise, and then nothing is measured beyond the
  /// telemetry. Release builds never call it. The runtime sets and clears it
  /// as a dev session starts and ends, so it is read at call time.
  void Function(DevNetworkCall call)? devTap;

  /// Whether the control document switches off the source with the UUID it
  /// is given (REL-060): a request to it fails before anything is sent.
  final bool Function(String sourceId) disabled;

  /// Sends requests.
  final DataTransport transport;

  /// The auth delegate's token.
  final AuthSession auth;

  /// The limits.
  final DataLimits Function() limits;

  /// The environment key whose base URLs apply (DAT-003).
  final String environment;

  /// Records telemetry.
  final DataRecord record;

  /// Reports a problem (blocked requests).
  final void Function(PluxException error) report;

  /// Tests against a local server allow `http`; never set in apps.
  final bool allowCleartext;

  /// Called after each request that succeeded: the network works, so the
  /// outbox may replay (DAT-020).
  final void Function()? onSuccess;

  /// Carries the requests of `plux` sources through the gateway (SEC-030);
  /// without one they fail with `PLX-5108`, never going direct.
  final GatewayTransport? gateway;

  /// Has a person confirm the content of mutating operations of sources with
  /// a general confirmation (ADR-0145); without one they fail.
  final ContentAuthoriser? contentAuthoriser;

  /// Confirms the transactions of mutating operations of sources with a
  /// transaction mapping (SEC-027); without one they fail.
  final TransactionAuthoriser? authoriser;

  /// Whether the security profile allows `direct` sources
  /// (`allowDirectDataSources`, SEC-030), read for every request.
  final bool Function() allowDirect;

  /// The weakest way of a call that the host and the app allow (SEC-033).
  final PluxTransport Function() minimumTransport;

  /// Refuses a [way] weaker than [minimumTransport].
  void _checkWay(DataSourceSpec s, DataCaller caller, PluxTransport way) {
    final least = minimumTransport();
    if (way.index >= least.index) return;
    final f = DataFailure(
      ActionErrorKind.permission,
      PluxErrorCode.transportTooWeak,
      'the calls of ${s.name} are ${way.name}, and at least ${least.name} '
      'is allowed',
    );
    report(
      f.toException({
        'plugin': caller.pluginKey,
        'source': s.name,
        if (caller.route.isNotEmpty) 'route': caller.route,
      }),
    );
    throw f;
  }

  /// Whether the requests of [s] go through the gateway (SEC-030); false for
  /// a `direct` source. A `direct` source is refused with `PLX-6063` when
  /// the security profile forbids direct calls, and reported.
  bool viaGateway(
    DataSourceSpec s,
    DataCaller caller, {
    PluxTransport way = PluxTransport.mapped,
  }) {
    _checkWay(s, caller, way);
    if (s.route == DataRoute.plux) return true;
    if (allowDirect()) return false;
    final f = DataFailure(
      ActionErrorKind.permission,
      PluxErrorCode.directDataSourceRefused,
      'source ${s.name} calls its API directly, which the security profile '
      'refuses (allowDirectDataSources): route it through the gateway',
    );
    report(
      f.toException({
        'plugin': caller.pluginKey,
        'source': s.name,
        if (caller.route.isNotEmpty) 'route': caller.route,
      }),
    );
    throw f;
  }

  /// Authenticates a request of [s] to the gateway's HTTP route, the route
  /// of everything whose body is not one message: a stream, an event stream,
  /// a file (SEC-030). The base URL of a `plux` source lives on the server
  /// (SEC-031), so the device names the upstream and the path only; the
  /// connection itself is made by the caller, on the data isolate, with the
  /// route's URL and headers. [pathAndQuery] begins with a slash. [hostToken]
  /// is the auth delegate's token, when the source or the operation asks for
  /// it, which the gateway exchanges for the user token (SEC-026).
  Future<GatewayRoute> gatewayRoute(
    DataSourceSpec s,
    DataCaller caller,
    String method,
    String pathAndQuery, {
    String operation = '',
    String? hostToken,
  }) {
    final transport = gateway;
    if (transport == null) {
      throw DataFailure.unavailable(
        'source ${s.name} is routed through the gateway, which this runtime '
        'does not run',
      );
    }
    return transport.route(
      GatewayRouteRequest(
        upstream: s.name,
        method: method,
        path: pathAndQuery,
        operation: operation,
        plugin: caller.pluginKey,
        userToken: hostToken,
      ),
    );
  }

  /// Loads [s] with its parameters [params] (already evaluated) and the
  /// pagination parameters [page]; completes with the response's JSON,
  /// GraphQL's `data`.
  Future<Object?> load(
    DataSourceSpec s,
    DataCaller caller,
    Map<String, Object?> params, {
    Map<String, Object?> page = const {},
  }) {
    final all = {...params, ...page};
    if (s.kind == DataKind.function) return _function(s, caller, all);
    if (s.transport != PluxTransport.mapped) {
      return _application(s, caller, null, s.transport, s.call, all, s.auth);
    }
    return switch (s.kind) {
      DataKind.graphql => _exchange(
        s,
        caller,
        null,
        'POST',
        s.path,
        const {},
        {'query': s.query, 'variables': _json(s, all)},
        s.headers,
        s.auth,
        graphql: true,
      ),
      _ => _rest(s, caller, null, s.method, s.path, all, s.headers, s.auth),
    };
  }

  /// The output of the source's function (DAT-001, ADR-0156).
  Future<Object?> _function(
    DataSourceSpec s,
    DataCaller caller,
    Map<String, Object?> input,
  ) async {
    final watch = Stopwatch()..start();
    var result = 'error';
    try {
      if (disabled(s.id)) {
        throw DataFailure(
          ActionErrorKind.custom,
          PluxErrorCode.dataSourceSwitchedOff,
          'the data source ${s.name} is switched off',
        );
      }
      final call = functions;
      if (call == null) {
        throw const DataFailure.unavailable(
          'this runtime does not run functions',
        );
      }
      final out = await call(caller.pluginKey, s.function, _json(s, input));
      result = 'ok';
      return out;
    } on ActionError catch (e) {
      throw DataFailure(
        e.kind,
        e.code,
        e.message,
        errorCode: e.errorCode,
        messageKey: e.messageKey,
        params: e.params,
      );
    } finally {
      record(
        'api_call',
        route: caller.route,
        pluginKey: caller.pluginKey,
        fields: {
          'source': s.name,
          'kind': s.kind.name,
          'duration_ms': watch.elapsedMilliseconds,
          'result': result,
        },
      );
    }
  }

  /// Runs operation [op] of [s] with [input]; completes with the selected
  /// part of the response's JSON. [headers] are added to the request: the
  /// outbox's `Idempotency-Key` (DAT-020).
  ///
  /// A mutating operation of a source with a transaction mapping is a
  /// transaction (SEC-028): the user confirms it first, as they do the content
  /// of one with a general confirmation (ADR-0145).
  Future<Object?> call(
    DataSourceSpec s,
    OperationSpec op,
    DataCaller caller,
    Map<String, Object?> input, {
    Map<String, String> headers = const {},
    void Function(int status)? onStatus,
  }) {
    final way = op.transport ?? s.transport;
    if (way != PluxTransport.mapped) {
      return _application(
        s,
        caller,
        op.name,
        way,
        op.call,
        input,
        op.auth,
        onStatus: onStatus,
        content: op.mutates(s.kind) ? s.confirmation : null,
      );
    }
    final mapping = op.mutates(s.kind) ? s.transaction : null;
    final content = op.mutates(s.kind) ? s.confirmation : null;
    return switch (s.kind) {
      DataKind.graphql => _exchange(
        s,
        caller,
        op.name,
        'POST',
        s.path,
        const {},
        {'query': op.query, 'variables': _json(s, input)},
        {...s.headers, ...op.headers, ...headers},
        op.auth,
        graphql: true,
        onStatus: onStatus,
        transaction: mapping,
        content: content,
      ),
      _ => _rest(
        s,
        caller,
        op.name,
        op.method,
        op.path,
        input,
        {...s.headers, ...op.headers, ...headers},
        op.auth,
        onStatus: onStatus,
        transaction: mapping,
        content: content,
      ),
    };
  }

  /// A direct or sealed call (SEC-033): all [values] are its content.
  Future<Object?> _application(
    DataSourceSpec s,
    DataCaller caller,
    String? operation,
    PluxTransport way,
    String name,
    Map<String, Object?> values,
    bool withAuth, {
    void Function(int status)? onStatus,
    ConfirmationSpec? content,
  }) => _exchange(
    s,
    caller,
    operation,
    'POST',
    '/',
    const {},
    _json(s, values),
    const {},
    withAuth,
    onStatus: onStatus,
    content: content,
    way: way,
    application: ApplicationCall(
      name: name,
      sealed: way == PluxTransport.sealed,
      language: caller.language(),
      plugin: caller.pluginKey,
      digest: caller.digest,
      withSession: withAuth,
    ),
  );

  /// A REST request: placeholders of [path] from [values], the rest in
  /// the query for GET and DELETE, else in a JSON body.
  Future<Object?> _rest(
    DataSourceSpec s,
    DataCaller caller,
    String? operation,
    String method,
    String path,
    Map<String, Object?> values,
    Map<String, String> headers,
    bool withAuth, {
    void Function(int status)? onStatus,
    TransactionMapping? transaction,
    ConfirmationSpec? content,
  }) async {
    final (filled, rest) = fillPath(s, path, values);
    _keepMapped(s, values, rest, [
      if (transaction != null) ...[
        transaction.amount,
        transaction.currency,
        transaction.payee,
        ?transaction.summary,
      ],
      if (content != null) ...[content.content, ?content.evidence],
    ]);
    final inQuery = method == 'GET' || method == 'DELETE';
    final query = inQuery ? queryOf(s, rest) : <String, List<String>>{};
    return _exchange(
      s,
      caller,
      operation,
      method,
      filled,
      query,
      inQuery || rest.isEmpty ? null : _json(s, rest),
      headers,
      withAuth,
      onStatus: onStatus,
      transaction: transaction,
      content: content,
      pathTemplate: path,
    );
  }

  /// The URL of a request as the dev stream shows it: the declared path
  /// template and the names of the query parameters, never their values
  /// (SCH-012, DEV-020).
  static String _urlTemplate(
    String base,
    String path,
    Iterable<String> queryNames,
  ) {
    final names = queryNames.toList()..sort();
    final b = base.endsWith('/') && path.startsWith('/')
        ? base.substring(0, base.length - 1)
        : base;
    return '$b$path${names.isEmpty ? '' : '?${names.map((n) => '$n={$n}').join('&')}'}';
  }

  /// Fails when a path placeholder took a value one of [pointers] names: the
  /// summary is read from the body, so the user would confirm a summary
  /// without it, and a payee missing from the body is one the server binds
  /// (SEC-028, DAT-093).
  static void _keepMapped(
    DataSourceSpec s,
    Map<String, Object?> values,
    Map<String, Object?> rest,
    List<String> pointers,
  ) {
    for (final pointer in pointers) {
      final member = pointer
          .split('/')
          .elementAtOrNull(1)
          ?.replaceAll('~1', '/')
          .replaceAll('~0', '~');
      if (member != null &&
          values.containsKey(member) &&
          !rest.containsKey(member)) {
        throw DataFailure(
          ActionErrorKind.validation,
          PluxErrorCode.scaDynamicLinkingMismatch,
          'a path parameter of ${s.name} takes $member, which what the user '
          'confirms is read from; it is not sent',
        );
      }
    }
  }

  /// Fills the placeholders of [path] from [values]; returns the path
  /// and the values no placeholder took.
  static (String, Map<String, Object?>) fillPath(
    DataSourceSpec s,
    String path,
    Map<String, Object?> values,
  ) {
    final rest = Map.of(values);
    final filled = path.replaceAllMapped(
      RegExp(r'\{([A-Za-z_][A-Za-z0-9_]*)\}'),
      (m) {
        final v = rest.remove(m[1]);
        if (v == null) {
          throw DataFailure(
            ActionErrorKind.validation,
            PluxErrorCode.actionValueInvalid,
            'path parameter ${m[1]} of ${s.name} has no value',
          );
        }
        return Uri.encodeComponent(_text(wireJson(v, s.money)));
      },
    );
    return (filled, rest);
  }

  /// [values] as the query parameters of a URL.
  static Map<String, List<String>> queryOf(
    DataSourceSpec s,
    Map<String, Object?> values,
  ) {
    final query = <String, List<String>>{};
    for (final e in values.entries) {
      final v = wireJson(e.value, s.money);
      if (v == null) continue;
      query[e.key] = [
        for (final x in v is List ? v : [v])
          x is Map || x is List ? jsonEncode(x) : '$x',
      ];
    }
    return query;
  }

  /// The request that opens the stream of [s] for [caller], with the path
  /// filled from [params] and the rest in the query. A `direct` source
  /// connects to the base URL of the environment, checked against the
  /// plugin's domains like any request (DAT-030), with the auth delegate's
  /// token when the source asks for it. A `plux` source connects to the
  /// gateway's HTTP route with the device's proof for this connection
  /// (SEC-030). WebSocket URLs use `wss` (`ws` where cleartext is allowed).
  Future<StreamRequest> streamRequest(
    DataSourceSpec s,
    DataCaller caller,
    Map<String, Object?> params, {
    String? lastEventId,
    bool afresh = false,
  }) async {
    if (s.transport != PluxTransport.mapped) {
      return _applicationStream(s, caller, params, afresh: afresh);
    }
    final gateway = viaGateway(s, caller);
    final limits = this.limits();
    final graphql = s.kind == DataKind.graphql;
    final (path, rest) = fillPath(s, s.path, params);
    final query = graphql ? <String, List<String>>{} : queryOf(s, rest);
    final socket = s.kind != DataKind.sse;
    String? token;
    if (s.auth) {
      token = await auth.token();
      if (token == null) throw unauthorised(s, 'no signed-in user');
    }
    final Uri url;
    final Map<String, String> headers;
    if (gateway) {
      final route = await gatewayRoute(
        s,
        caller,
        'GET',
        Uri(
          path: path,
          queryParameters: query.isEmpty ? null : query,
        ).toString(),
        hostToken: token,
      );
      url = socket ? _asSocketUrl(route.url) : route.url;
      headers = {...s.headers, ...route.headers};
    } else {
      final base = s.baseUrls[environment];
      if (base == null) {
        throw DataFailure.unavailable(
          'source ${s.name} has no base URL for environment $environment',
        );
      }
      final b = Uri.parse(base);
      final plain = b.replace(
        path: '${b.path}$path',
        queryParameters: query.isEmpty ? null : query,
      );
      checkDomain(plain, s, caller);
      url = socket ? _asSocketUrl(plain) : plain;
      headers = {
        ...s.headers,
        if (token != null) 'authorization': 'Bearer $token',
      };
    }
    return StreamRequest(
      kind: socket ? StreamKind.webSocket : StreamKind.sse,
      url: url,
      headers: headers,
      protocols: graphql ? const [graphqlWsProtocol] : const [],
      lastEventId: lastEventId,
      maxMessageBytes: limits.streamMessageSize,
      connectTimeout: limits.requestTimeout,
    );
  }

  /// [url] with the WebSocket scheme of its own: `wss` for `https`, `ws`
  /// where cleartext is allowed.
  /// The request of a direct or sealed stream (SEC-033). It carries no last
  /// event ID, which would stand beside the body: the application continues
  /// from the parameters.
  Future<StreamRequest> _applicationStream(
    DataSourceSpec s,
    DataCaller caller,
    Map<String, Object?> params, {
    required bool afresh,
  }) async {
    viaGateway(s, caller, way: s.transport);
    if (s.kind != DataKind.sse) {
      throw DataFailure.unavailable(
        'only an sse stream can be ${s.transport.name}, and ${s.name} is '
        '${s.kind.name}',
      );
    }
    final transport = gateway;
    if (transport == null) {
      throw DataFailure.unavailable(
        'source ${s.name} is routed through the gateway, which this runtime '
        'does not run',
      );
    }
    final limits = this.limits();
    final route = await transport.route(
      GatewayRouteRequest(
        upstream: s.name,
        method: 'POST',
        path: '/',
        application: ApplicationCall(
          name: s.call,
          sealed: s.transport == PluxTransport.sealed,
          language: caller.language(),
          plugin: caller.pluginKey,
          digest: caller.digest,
          withSession: s.auth,
        ),
        content: utf8.encode(jsonEncode(_json(s, params))),
        afresh: afresh,
      ),
    );
    return StreamRequest(
      kind: StreamKind.sse,
      url: route.url,
      headers: route.headers,
      body: route.body,
      opener: route.opener,
      maxMessageBytes: limits.streamMessageSize,
      connectTimeout: limits.requestTimeout,
    );
  }

  static Uri _asSocketUrl(Uri url) =>
      url.replace(scheme: url.scheme == 'https' ? 'wss' : 'ws');

  /// Refreshes the auth delegate's token after a refused connection;
  /// whether a token came back.
  Future<bool> refreshToken() async => await auth.refresh() != null;

  Future<Object?> _exchange(
    DataSourceSpec s,
    DataCaller caller,
    String? operation,
    String method,
    String path,
    Map<String, List<String>> query,
    Object? body,
    Map<String, String> headers,
    bool withAuth, {
    bool graphql = false,
    void Function(int status)? onStatus,
    TransactionMapping? transaction,
    ConfirmationSpec? content,
    String? pathTemplate,
    PluxTransport way = PluxTransport.mapped,
    ApplicationCall? application,
  }) async {
    final limits = this.limits();
    final watch = Stopwatch()..start();
    // The tap is read once: the Dev tools may attach or detach it while the
    // request is on its way. The call is reported only to the tap it began
    // with, while that one is still attached (build log row 435).
    final tap = devTap;
    final startedAt = tap == null ? null : DateTime.now();
    var status = 0, bytes = 0, sent = 0;
    PluxException? failure;
    var viaPlux = false;
    var result = 'error';
    try {
      if (disabled(s.id)) {
        throw DataFailure(
          ActionErrorKind.custom,
          PluxErrorCode.dataSourceSwitchedOff,
          'the data source ${s.name} is switched off',
        );
      }
      final gateway = viaGateway(s, caller, way: way);
      viaPlux = gateway;
      final serverChecks = content != null && !content.ownChallenge;
      if ((transaction != null || serverChecks) && !gateway) {
        throw DataFailure(
          ActionErrorKind.permission,
          PluxErrorCode.transactionRequiresGateway,
          '${s.name}.$operation is a transaction, which only the gateway '
          'carries: route the source through it',
        );
      }
      final Uri url;
      if (gateway) {
        // The base URL of a `plux` source lives on the server (SEC-031):
        // the device sends the path and query only.
        url = Uri(path: path, queryParameters: query.isEmpty ? null : query);
      } else {
        final base = s.baseUrls[environment];
        if (base == null) {
          throw DataFailure.unavailable(
            'source ${s.name} has no base URL for environment $environment',
          );
        }
        final b = Uri.parse(base);
        url = b.replace(
          path: '${b.path}$path',
          queryParameters: query.isEmpty ? null : query,
        );
        checkDomain(url, s, caller);
      }
      final proof = content == null
          ? null
          : await _confirmContent(
              s,
              operation!,
              content,
              graphql ? _variables(body) : body,
            );
      final encoded = body == null
          ? null
          : Uint8List.fromList(utf8.encode(jsonEncode(body)));
      sent = encoded?.length ?? 0;
      if (encoded != null && encoded.length > limits.requestSize) {
        throw DataFailure(
          ActionErrorKind.validation,
          PluxErrorCode.dataSizeExceeded,
          'the request of ${s.name} is ${encoded.length} bytes, over '
          'data.requestSize = ${limits.requestSize}',
        );
      }
      Future<Confirmation> confirm(TransactionMapping t) =>
          _confirm(s, operation!, t, graphql ? _variables(body) : body);
      var confirmation = transaction == null
          ? null
          : await confirm(transaction);
      var reconfirmed = false;
      Future<DataResponse> send(String? token) async {
        if (gateway) {
          return _viaGateway(
            s,
            caller,
            operation,
            method,
            url,
            headers,
            encoded,
            token,
            confirmation,
            proof,
            limits,
            application,
          );
        }
        try {
          return await transport.send(
            DataRequest(
              method: method,
              url: url,
              headers: {
                'accept': 'application/json',
                if (encoded != null) 'content-type': 'application/json',
                ...headers,
                if (token != null) 'authorization': 'Bearer $token',
              },
              body: encoded,
              maxResponseBytes: limits.responseSize,
              timeout: limits.requestTimeout,
            ),
          );
        } on DataFailure catch (f) {
          // The domain is pinned and its certificate matches no pin
          // (SEC-042): a security event of its own, the host only; the
          // failure itself is reported where loads are.
          if (f.code == PluxErrorCode.certificatePinMismatch) {
            record('pin_failure', fields: {'host': url.host});
          }
          rethrow;
        }
      }

      String? token;
      // The user of a direct or sealed call is known to the application by
      // the session in its pass, never by a token that the gateway could
      // read.
      if (withAuth && application == null) {
        token = await auth.token();
        if (token == null) throw unauthorised(s, 'no signed-in user');
      }
      // The gateway refuses a host token its identity provider rejects with
      // PLX-6016: like a 401, the host refreshes it once (SEC-026). A
      // server-held value the user was shown changed before the call
      // (PLX-6066): the user confirms the transaction with the new value,
      // once, and it is sent with the new confirmation (DAT-093).
      Future<DataResponse> attempt(String? t) async {
        try {
          return await send(t);
        } on DataFailure catch (f) {
          if (gateway &&
              transaction != null &&
              !reconfirmed &&
              f.code == PluxErrorCode.boundValueChanged) {
            reconfirmed = true;
            confirmation = await confirm(transaction);
            return attempt(t);
          }
          if (!gateway || f.code != PluxErrorCode.userTokenInvalid) rethrow;
          return const DataResponse(401, null, 0);
        }
      }

      var res = await attempt(token);
      // A confirmation is single use: a transaction is never sent twice. One
      // with the phone's own challenge names its act in `ref`, which the
      // application accepts once, so it may follow a refused token.
      if (res.status == 401 &&
          withAuth &&
          application == null &&
          confirmation == null &&
          !serverChecks) {
        token = await auth.refresh();
        if (token == null) {
          throw unauthorised(s, 'the token was not refreshed');
        }
        res = await attempt(token);
        if (res.status == 401) {
          throw unauthorised(s, 'the refreshed token was refused');
        }
      }
      if (res.user case final user?) await onUser?.call(user);
      status = res.status;
      bytes = res.bytes;
      onStatus?.call(status);
      if (status < 200 || status >= 300) {
        throw DataFailure(
          ActionErrorKind.http,
          PluxErrorCode.dataHttpError,
          '${s.name}${operation == null ? '' : '.$operation'} was answered '
          'with $status',
          status: status,
        );
      }
      final json = graphql ? _graphqlData(s, res.json) : res.json;
      result = 'ok';
      onSuccess?.call();
      return json;
    } on DataFailure catch (f) {
      if (f.user case final user?) await onUser?.call(user);
      if (tap != null) failure = f.toException(const {});
      rethrow;
    } finally {
      if (kPluxDevtools &&
          tap != null &&
          startedAt != null &&
          identical(tap, devTap)) {
        tap(
          DevNetworkCall(
            method: method,
            urlTemplate: _urlTemplate(
              viaPlux ? '' : s.baseUrls[environment] ?? '',
              pathTemplate ?? path,
              query.keys,
            ),
            status: status,
            startedAt: startedAt,
            total: watch.elapsed,
            requestBytes: sent,
            responseBytes: bytes,
            error: failure,
          ),
        );
      }
      record(
        'api_call',
        route: caller.route,
        pluginKey: caller.pluginKey,
        fields: {
          'source': s.name,
          'operation': ?operation,
          'kind': s.kind.name,
          'status': status,
          'duration_ms': watch.elapsedMilliseconds,
          'bytes': bytes,
          'result': result,
        },
      );
    }
  }

  /// The request through the gateway (SEC-030): the data isolate is not
  /// involved, the sync isolate signs it with the device's key.
  Future<DataResponse> _viaGateway(
    DataSourceSpec s,
    DataCaller caller,
    String? operation,
    String method,
    Uri url,
    Map<String, String> headers,
    Uint8List? body,
    String? userToken,
    Confirmation? confirmation,
    ContentConfirmation? proof,
    DataLimits limits,
    ApplicationCall? application,
  ) {
    final transport = gateway;
    if (transport == null) {
      throw DataFailure.unavailable(
        'source ${s.name} is routed through the gateway, which this runtime '
        'does not run',
      );
    }
    return transport.call(
      GatewayRequest(
        upstream: s.name,
        operation: operation ?? '',
        method: method,
        path: url.toString(),
        headers: {
          'accept': 'application/json',
          if (body != null) 'content-type': 'application/json',
          ...headers,
        },
        body: body,
        maxRequestBytes: limits.requestSize,
        maxResponseBytes: limits.responseSize,
        timeout: limits.requestTimeout,
        plugin: caller.pluginKey,
        userToken: userToken,
        confirmation: confirmation,
        application: application,
        // Of the phone's own challenge the server knows nothing.
        content: proof == null || proof.challengeId.isEmpty ? null : proof,
      ),
    );
  }

  /// The user's confirmation of the transaction the request [body] sends
  /// (SEC-027, SEC-028). The summary is read from the body, what the server
  /// reads it from, so what the user confirms is what is sent; a mapped
  /// field that is not in the body fails the request before anything is
  /// asked, except a payee the operation binds to a server-held value
  /// (DAT-093).
  Future<Confirmation> _confirm(
    DataSourceSpec s,
    String operation,
    TransactionMapping mapping,
    Object? body,
  ) async {
    final authoriser = this.authoriser;
    if (authoriser == null) {
      throw DataFailure.unavailable(
        '${s.name}.$operation is a transaction, and this runtime cannot '
        'confirm one',
      );
    }
    return _asked(
      s,
      operation,
      () => authoriser.authorise(
        TransactionRequest(
          dataSource: s.name,
          operation: operation,
          summary: TransactionSummary.read(
            body,
            amount: mapping.amount,
            currency: mapping.currency,
            payee: mapping.payee,
            description: mapping.summary,
          ),
        ),
      ),
    );
  }

  /// The person's confirmation of the content in [input], what the operation
  /// sends (ADR-0145). Where the application checks it, the evidence is put
  /// into [input], at a place that must be free: nothing the plugin made is
  /// taken for evidence.
  Future<ContentConfirmation> _confirmContent(
    DataSourceSpec s,
    String operation,
    ConfirmationSpec spec,
    Object? input,
  ) async {
    final authoriser = contentAuthoriser;
    if (authoriser == null) {
      throw DataFailure.unavailable(
        '${s.name}.$operation asks for a confirmation, and this runtime '
        'cannot ask for one',
      );
    }
    final evidence = spec.evidence;
    final (place, member) = evidence == null
        ? (null, '')
        : _place(s, input, evidence);
    final proof = await _asked(
      s,
      operation,
      () => authoriser.authoriseContent(
        ContentRequest(
          dataSource: s.name,
          operation: operation,
          content: readPointer(input, spec.content),
          spec: spec,
          release: s.release,
        ),
      ),
    );
    place?[member] = proof.evidence;
    return proof;
  }

  /// The object that takes the evidence at [pointer] of [input], and the name
  /// of its member there.
  static (Map<String, Object?>, String) _place(
    DataSourceSpec s,
    Object? input,
    String pointer,
  ) {
    final cut = pointer.lastIndexOf('/');
    final parent = readPointer(input, pointer.substring(0, cut));
    final member = pointer
        .substring(cut + 1)
        .replaceAll('~1', '/')
        .replaceAll('~0', '~');
    if (parent is! Map<String, Object?> || parent.containsKey(member)) {
      throw DataFailure(
        ActionErrorKind.validation,
        PluxErrorCode.scaDynamicLinkingMismatch,
        'the input of ${s.name} has no free place for the evidence of the '
        'confirmation; it is not sent',
      );
    }
    return (parent, member);
  }

  /// Runs [ask], with its refusals as failures of the operation.
  static Future<T> _asked<T>(
    DataSourceSpec s,
    String operation,
    Future<T> Function() ask,
  ) async {
    try {
      return await ask();
    } on ScaDeclined {
      throw DataFailure(
        ActionErrorKind.cancelled,
        PluxErrorCode.actionCancelled,
        '${s.name}.$operation was declined by the user',
      );
    } on PluxException catch (e) {
      throw DataFailure(
        e.code == PluxErrorCode.scaDynamicLinkingMismatch
            ? ActionErrorKind.permission
            : ActionErrorKind.custom,
        e.code,
        e.message,
      );
    }
  }

  static Object? _variables(Object? body) =>
      body is Map<String, Object?> ? body['variables'] : null;

  /// Blocks a request to a host the plugin does not declare, or over
  /// anything but HTTPS, before it leaves, and reports it (DAT-030).
  void checkDomain(Uri url, DataSourceSpec s, DataCaller caller) {
    final scheme =
        url.scheme == 'https' || allowCleartext && url.scheme == 'http';
    if (scheme && domainAllowed(url.host, caller.domains)) return;
    final f = DataFailure(
      ActionErrorKind.permission,
      PluxErrorCode.dataDomainBlocked,
      'a request of ${s.name} to ${url.scheme}://${url.host} was blocked: '
      'not an HTTPS domain plugin ${caller.pluginKey} declares',
    );
    report(
      f.toException({
        'plugin': caller.pluginKey,
        'source': s.name,
        'host': url.host,
        if (caller.route.isNotEmpty) 'route': caller.route,
      }),
    );
    throw f;
  }

  static Object? _graphqlData(DataSourceSpec s, Object? body) {
    if (body is! Map<String, Object?>) {
      throw DataFailure.mapping(
        'the GraphQL response of ${s.name} is malformed',
      );
    }
    final data = body['data'];
    final errors = body['errors'];
    if (data == null && errors is List && errors.isNotEmpty) {
      // The messages may echo user data: only their count is reported.
      throw DataFailure(
        ActionErrorKind.http,
        PluxErrorCode.dataGraphqlError,
        'the GraphQL request of ${s.name} failed with ${errors.length} '
        'error(s)',
      );
    }
    return data;
  }

  /// The failure of a request that needs the user's token and has none
  /// (PLX-5107).
  static DataFailure unauthorised(DataSourceSpec s, String why) => DataFailure(
    ActionErrorKind.http,
    PluxErrorCode.dataUnauthorised,
    '${s.name} needs the user\'s token: $why',
    status: 401,
  );

  static Map<String, Object?> _json(DataSourceSpec s, Map<String, Object?> m) =>
      wireJson(m, s.money)! as Map<String, Object?>;

  /// A value in a path: a text as it is, anything else as before.
  static String _text(Object? v) => '$v';
}
