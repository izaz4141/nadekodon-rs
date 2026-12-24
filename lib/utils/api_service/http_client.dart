import 'package:nadeko_ui/nadeko_ui.dart' show LogLevel, log;

import 'dart:async';
import 'dart:convert';

import 'package:flutter/foundation.dart';
import 'package:http/http.dart' as http;

import 'package:nadekodon/utils/io_service.dart';
import 'package:nadekodon/utils/settings.dart';

class HttpStreamException implements Exception {
  final int statusCode;

  const HttpStreamException(this.statusCode);

  @override
  String toString() => 'HTTP stream failed with status $statusCode';
}

class HttpTransport {
  static final ValueNotifier<bool> isOnline = ValueNotifier(false);
  static final ValueNotifier<String?> serverVersion = ValueNotifier(null);

  static Timer? _timer;
  static Timer? _debounce;

  static String _jwt = '';
  static String _csrfToken = '';
  static String _refreshToken = '';
  static String _remoteApiKey = '';
  static DateTime? _accessExpiresAt;
  static DateTime? _refreshExpiresAt;
  static Timer? _refreshTimer;
  static Future<bool>? _refreshing;
  static Future<bool>? _loggingIn;
  static int _sessionGeneration = 0;
  static int _sessionInstall = 0;

  static const Duration _authRequestTimeout = Duration(seconds: 10);

  static int get sessionInstallVersion => _sessionInstall;
  static bool get isAuthenticated => _jwt.isNotEmpty;
  static String get sessionCookieHeader =>
      kIsWeb || _jwt.isEmpty ? '' : 'nadekodon_jwt=$_jwt';

  static void setRemoteApiKey(String key) {
    _remoteApiKey = key.trim();
  }

  static void clearRemoteApiKey() {
    _remoteApiKey = '';
  }

  static String get baseUrl {
    if (kIsWeb) {
      return Uri.base.origin;
    }
    String host = SettingsManager.serverHost.value;
    if (!host.contains('://')) {
      host = 'http://$host';
    }
    final port = SettingsManager.serverPort.value;
    return '$host:$port';
  }

  static String wrapImageUrl(String externalUrl) {
    if (externalUrl.isEmpty) return externalUrl;
    if (!kIsWeb) return externalUrl;
    final encoded = Uri.encodeComponent(externalUrl);
    return '$baseUrl/api/nadeko/utils/img?url=$encoded';
  }

  static Future<Uint8List?> fetchImage(String externalUrl) async {
    if (externalUrl.isEmpty) return null;
    final target = Uri.tryParse(wrapImageUrl(externalUrl));
    if (target == null) return null;
    try {
      final response = await _getUri(target);
      if (response.statusCode == 200 && response.bodyBytes.isNotEmpty) {
        return response.bodyBytes;
      }
      log(
        'Image fetch failed with HTTP ${response.statusCode}',
        level: LogLevel.error,
      );
    } catch (e) {
      log('Image fetch failed: $e', level: LogLevel.error);
    }
    return null;
  }

  static bool isSameServerOrigin(Uri uri) {
    try {
      final base = Uri.parse(baseUrl);
      return uri.scheme == base.scheme &&
          uri.host == base.host &&
          uri.port == base.port;
    } catch (_) {
      return false;
    }
  }

  static bool _isPublicPath(String path) {
    return path == '/api/nadeko/auth/login' ||
        path == '/api/nadeko/auth/refresh' ||
        path == '/api/nadeko/auth/logout' ||
        path == '/api/nadeko/system/status' ||
        path == '/api/openapi.json' ||
        path == '/api/docs' ||
        path.startsWith('/api/docs/');
  }

  static Map<String, String> _authHeaders({Map<String, String>? extra}) {
    final headers = <String, String>{};
    if (kIsWeb) {
      final csrf = IOServiceFactory.create().getCookie('nadekodon_csrf');
      if (csrf != null && csrf.isNotEmpty) {
        headers['X-CSRF-TOKEN'] = csrf;
      }
    } else if (SettingsManager.isRemote) {
      if (_remoteApiKey.isNotEmpty) {
        headers['X-API-Key'] = _remoteApiKey;
      }
    } else {
      if (_jwt.isNotEmpty) {
        headers['Cookie'] = 'nadekodon_jwt=$_jwt';
      }
      if (_csrfToken.isNotEmpty) {
        headers['X-CSRF-TOKEN'] = _csrfToken;
      }
    }
    if (extra != null) headers.addAll(extra);
    return headers;
  }

  /// Auth headers for a target URI, scoped to the configured server origin.
  /// Public routes and foreign origins receive no credentials.
  static Map<String, String> headersFor(Uri uri, {Map<String, String>? extra}) {
    final headers = <String, String>{};
    if (isSameServerOrigin(uri) && !_isPublicPath(uri.path)) {
      headers.addAll(_authHeaders());
    }
    if (extra != null) headers.addAll(extra);
    return headers;
  }

  static bool _isAuthenticatedRequest(Map<String, String>? headers) {
    if (headers == null) return false;
    if (headers.containsKey('Authorization')) return false;
    return headers.containsKey('Cookie') ||
        headers.containsKey('X-API-Key') ||
        headers.containsKey('X-Refresh-Token') ||
        headers.containsKey('X-CSRF-TOKEN');
  }

  static Map<String, String>? _withFreshAuth(Map<String, String>? headers) {
    if (headers == null) return null;
    final extra = Map<String, String>.from(headers)
      ..remove('Cookie')
      ..remove('X-CSRF-TOKEN')
      ..remove('X-API-Key');
    return {
      if (extra.containsKey('Content-Type'))
        'Content-Type': extra.remove('Content-Type')!,
      ..._authHeaders(extra: extra),
    };
  }

  static Future<http.Response> _authed(
    Future<http.Response> Function(Map<String, String>? headers) send,
    Map<String, String>? headers,
  ) async {
    final generation = _sessionGeneration;
    final first = await send(headers);
    if (first.statusCode != 401 ||
        !_isAuthenticatedRequest(headers) ||
        generation != _sessionGeneration) {
      return first;
    }
    if (!await _refreshAccessToken()) return first;
    return send(_withFreshAuth(headers));
  }

  static Future<http.Response> get(
    String path, {
    Map<String, String>? headers,
  }) {
    return _getUri(Uri.parse('$baseUrl$path'), headers: headers);
  }

  static Future<http.Response> _getUri(
    Uri url, {
    Map<String, String>? headers,
  }) {
    final merged = headersFor(url, extra: headers);
    return _authed((h) => http.get(url, headers: h), merged);
  }

  static Future<http.Response> post(
    String path, {
    dynamic body,
    Map<String, String>? headers,
  }) {
    final url = Uri.parse('$baseUrl$path');
    final merged = headersFor(
      url,
      extra: {
        if (body != null) 'Content-Type': 'application/json',
        ...?headers,
      },
    );
    return _authed(
      (h) => http.post(
        url,
        headers: h,
        body: body != null ? jsonEncode(body) : null,
      ),
      merged,
    );
  }

  static Stream<String> postNdjson(
    String path, {
    dynamic body,
    Map<String, String>? headers,
  }) {
    final abort = Completer<void>();
    http.Client? client;
    StreamSubscription<String>? lineSubscription;
    var cancelled = false;
    late final StreamController<String> controller;

    void closeClient() {
      client?.close();
      client = null;
    }

    Future<void> pump({bool retry = true}) async {
      client = http.Client();
      try {
        final url = Uri.parse('$baseUrl$path');
        final request = http.AbortableRequest(
          'POST',
          url,
          abortTrigger: abort.future,
        );
        request.headers.addAll(
          headersFor(
            url,
            extra: {
              if (body != null) 'Content-Type': 'application/json',
              ...?headers,
            },
          ),
        );
        if (body != null) request.body = jsonEncode(body);

        final response = await client!.send(request);
        if (response.statusCode == 401 && retry) {
          closeClient();
          if (!cancelled && await _refreshAccessToken()) {
            await pump(retry: false);
            return;
          }
        }
        if (response.statusCode != 200) {
          throw HttpStreamException(response.statusCode);
        }

        final lines = response.stream
            .transform(utf8.decoder)
            .transform(const LineSplitter());

        lineSubscription = lines.listen(
          (line) {
            final trimmed = line.trim();
            if (!cancelled && trimmed.isNotEmpty) {
              controller.add(trimmed);
            }
          },
          onError: (Object error, StackTrace stackTrace) {
            if (!cancelled) controller.addError(error, stackTrace);
          },
          onDone: () {
            closeClient();
            if (!cancelled) controller.close();
          },
          cancelOnError: false,
        );
      } catch (e, stackTrace) {
        closeClient();
        if (!cancelled && e is! http.RequestAbortedException) {
          controller.addError(e, stackTrace);
        }
        if (!cancelled) await controller.close();
      }
    }

    controller = StreamController<String>(
      onListen: () => unawaited(pump()),
      onCancel: () async {
        cancelled = true;
        if (!abort.isCompleted) abort.complete();
        await lineSubscription?.cancel();
        lineSubscription = null;
        closeClient();
      },
    );

    return controller.stream;
  }

  static Future<http.Response> _abortablePost(
    Uri url,
    Map<String, String> headers,
  ) {
    final abort = Completer<void>();
    final request = http.AbortableRequest(
      'POST',
      url,
      abortTrigger: abort.future,
    )..headers.addAll(headers);
    return _readResponse(request).timeout(
      _authRequestTimeout,
      onTimeout: () {
        if (!abort.isCompleted) abort.complete();
        throw TimeoutException('POST $url timed out');
      },
    );
  }

  static Future<http.Response> _readResponse(http.BaseRequest request) async {
    final streamed = await request.send();
    return http.Response.fromStream(streamed);
  }

  static Future<bool> _refreshAccessToken() {
    return _refreshing ??= _performRefresh()
        .catchError((Object e) {
          log('Token refresh failed: $e', level: LogLevel.error);
          return false;
        })
        .whenComplete(() {
          _refreshing = null;
        });
  }

  static Future<bool> _performRefresh() async {
    _refreshTimer?.cancel();
    _refreshTimer = null;
    final generation = _sessionGeneration;
    var unauthorized = false;

    if (kIsWeb || (!SettingsManager.isRemote && _refreshToken.isNotEmpty)) {
      final headers = <String, String>{};
      if (_refreshToken.isNotEmpty) {
        headers['X-Refresh-Token'] = _refreshToken;
      }
      if (kIsWeb) {
        final csrf = IOServiceFactory.create().getCookie('nadekodon_csrf');
        if (csrf != null && csrf.isNotEmpty) {
          headers['X-CSRF-TOKEN'] = csrf;
        }
      }
      try {
        final response = await _abortablePost(
          Uri.parse('$baseUrl/api/nadeko/auth/refresh'),
          headers,
        );
        if (response.statusCode == 200) {
          if (generation != _sessionGeneration) return false;
          final data = jsonDecode(response.body);
          if (data is Map<String, dynamic>) {
            final accessToken = data['access_token'] as String? ?? '';
            if (accessToken.isNotEmpty) {
              _applySessionJson(data);
              return true;
            }
          }
        } else if (response.statusCode == 401) {
          unauthorized = true;
        }
      } catch (e) {
        log('Token refresh failed: $e', level: LogLevel.error);
      }
    }

    if (generation != _sessionGeneration) return false;

    if (!kIsWeb) {
      final account = SettingsManager.currentAccount;
      if (account != null) {
        final outcome =
            await SettingsManager.signInStoredAccount(
              account,
              epoch: SettingsManager.sessionEpoch,
            ).timeout(
              _authRequestTimeout,
              onTimeout: () => StoredSignInOutcome.failed,
            );
        if (outcome == StoredSignInOutcome.success) return true;
        if (outcome == StoredSignInOutcome.superseded) return false;
        if (outcome == StoredSignInOutcome.rejected) unauthorized = true;
      }
    }

    if (unauthorized && generation == _sessionGeneration) {
      clearAuth();
      SettingsManager.isLoggedIn.value = false;
    }
    return false;
  }

  static void _applySessionJson(Map<String, dynamic> data) {
    final accessToken = data['access_token'] as String? ?? '';
    if (accessToken.isEmpty) return;
    applySession(
      accessToken: accessToken,
      csrfToken: data['csrf_token'] as String? ?? '',
      refreshToken: data['refresh_token'] as String? ?? '',
      expiresIn: (data['expires_in'] as num?)?.toInt() ?? 0,
      refreshExpiresIn: (data['refresh_expires_in'] as num?)?.toInt() ?? 0,
    );
  }

  static void _scheduleRefresh() {
    _refreshTimer?.cancel();
    _refreshTimer = null;
    final refreshExpiresAt = _refreshExpiresAt;
    if (refreshExpiresAt != null && !refreshExpiresAt.isAfter(DateTime.now())) {
      return;
    }
    final expiresAt = _accessExpiresAt;
    if (expiresAt == null) return;
    var delay =
        expiresAt.difference(DateTime.now()) - const Duration(seconds: 30);
    if (delay < const Duration(seconds: 5)) {
      delay = const Duration(seconds: 5);
    }
    _refreshTimer = Timer(delay, () {
      _refreshAccessToken();
    });
  }

  static Future<bool> login({
    required String username,
    required String password,
  }) async {
    final pending = _login(username: username, password: password);
    _loggingIn = pending;
    try {
      return await pending;
    } finally {
      if (identical(_loggingIn, pending)) _loggingIn = null;
    }
  }

  static Future<bool> _login({
    required String username,
    required String password,
  }) async {
    invalidateSession();
    final transition = SettingsManager.beginSessionTransition();
    try {
      final credentials = base64Encode(utf8.encode('$username:$password'));
      final requestHeaders = <String, String>{
        'Authorization': 'Basic $credentials',
      };
      if (kIsWeb) {
        final csrf = IOServiceFactory.create().getCookie('nadekodon_csrf');
        if (csrf != null && csrf.isNotEmpty) {
          requestHeaders['X-CSRF-TOKEN'] = csrf;
        }
      }
      final response = await _abortablePost(
        Uri.parse('$baseUrl/api/nadeko/auth/login'),
        requestHeaders,
      );
      if (!SettingsManager.isCurrentSession(transition)) return false;
      if (response.statusCode == 200) {
        final data = jsonDecode(response.body);
        if (data is Map<String, dynamic>) {
          _applySessionJson(data);
        }
        return _jwt.isNotEmpty;
      }
      log(
        'Login failed: ${response.statusCode} ${response.body}',
        level: LogLevel.error,
      );
    } catch (e, stack) {
      log('Login error: $e \n$stack', level: LogLevel.error);
    }
    return false;
  }

  static void invalidateSession() {
    _sessionGeneration++;
    _refreshTimer?.cancel();
    _refreshTimer = null;
    _refreshing = null;
  }

  static void clearAuth({bool keepRefreshToken = false}) {
    _sessionGeneration++;
    _jwt = '';
    _csrfToken = '';
    if (!keepRefreshToken) {
      _refreshToken = '';
      _remoteApiKey = '';
    }
    _accessExpiresAt = null;
    _refreshExpiresAt = null;
    _refreshTimer?.cancel();
    _refreshTimer = null;
    _refreshing = null;
  }

  static void applySession({
    required String accessToken,
    required String csrfToken,
    String refreshToken = '',
    int expiresIn = 0,
    int refreshExpiresIn = 0,
    int? installVersion,
  }) {
    if (installVersion != null && installVersion != _sessionInstall) return;
    _sessionInstall++;
    _sessionGeneration++;
    _jwt = accessToken;
    _csrfToken = csrfToken;
    if (refreshToken.isNotEmpty) {
      _refreshToken = refreshToken;
    }
    final now = DateTime.now();
    _accessExpiresAt = expiresIn > 0
        ? now.add(Duration(seconds: expiresIn))
        : null;
    _refreshExpiresAt = refreshExpiresIn > 0
        ? now.add(Duration(seconds: refreshExpiresIn))
        : null;
    _scheduleRefresh();
  }

  static Future<bool> revokeSession() async {
    final token = _refreshToken;
    if (token.isEmpty && !kIsWeb) return true;
    try {
      final headers = _authHeaders();
      if (!kIsWeb && token.isNotEmpty) {
        headers['X-Refresh-Token'] = token;
      }
      final response = await http
          .post(Uri.parse('$baseUrl/api/nadeko/auth/logout'), headers: headers)
          .timeout(_authRequestTimeout);
      if (response.statusCode >= 200 && response.statusCode < 300) {
        return true;
      }
      log(
        'Logout failed with HTTP ${response.statusCode}',
        level: LogLevel.error,
      );
    } catch (e) {
      log('Logout request failed: $e', level: LogLevel.error);
    }
    return false;
  }

  static Future<void> logout() async {
    final pendingLogin = _loggingIn;
    final pendingRefresh = _refreshing;
    invalidateSession();
    final epoch = SettingsManager.beginSessionTransition();
    final pending = <Future<bool>>[
      if (pendingLogin != null)
        pendingLogin.timeout(_authRequestTimeout, onTimeout: () => false),
      if (pendingRefresh != null)
        pendingRefresh.timeout(_authRequestTimeout, onTimeout: () => false),
    ];
    if (pending.isNotEmpty) {
      await Future.wait(pending).catchError((Object _) => const <bool>[]);
    }
    if (!SettingsManager.isCurrentSession(epoch)) return;
    final revoked = await revokeSession();
    if (!SettingsManager.isCurrentSession(epoch)) return;
    clearAuth(keepRefreshToken: !revoked);
    _remoteApiKey = '';
  }

  static Future<bool> verifyPassword(String password) async {
    try {
      final response = await post(
        '/api/nadeko/auth/verify-password',
        headers: {'X-Password': password},
      );
      if (response.statusCode == 200) return true;
      log(
        'Verify password failed: ${response.statusCode} ${response.body}',
        level: LogLevel.error,
      );
    } catch (e) {
      log('Verify password error: $e', level: LogLevel.error);
    }
    return false;
  }

  static Future<bool> regenerateApiKey() async {
    try {
      final response = await get('/api/nadeko/auth/generate-api');
      if (response.statusCode == 200) {
        final data = jsonDecode(response.body);
        if (data is Map<String, dynamic>) {
          _applySessionJson(data);
        }
        if (!kIsWeb && SettingsManager.isRemote && _jwt.isNotEmpty) {
          final keyResponse = await http.get(
            Uri.parse('$baseUrl/api/nadeko/auth/api-key'),
            headers: {
              'Cookie': 'nadekodon_jwt=$_jwt',
              if (_csrfToken.isNotEmpty) 'X-CSRF-TOKEN': _csrfToken,
            },
          );
          if (keyResponse.statusCode == 200) {
            final keyData = jsonDecode(keyResponse.body);
            if (keyData is Map<String, dynamic>) {
              final key = keyData['api_key'] as String? ?? '';
              if (key.isNotEmpty) setRemoteApiKey(key);
            }
          }
        }
        await SettingsManager.loadFromBackend();
        return true;
      }
      log(
        'Regen API-Key failed: ${response.statusCode} ${response.body}',
        level: LogLevel.error,
      );
    } catch (e) {
      log('Regen API-Key failed: $e', level: LogLevel.error);
    }
    return false;
  }

  static Future<String?> getApiKey() async {
    try {
      final response = await get('/api/nadeko/auth/api-key');
      if (response.statusCode == 200) {
        final data = jsonDecode(response.body);
        if (data is Map<String, dynamic>) {
          final key = data['api_key'] as String? ?? '';
          return key.isEmpty ? null : key;
        }
      }
      log(
        'Get API-Key failed: ${response.statusCode} ${response.body}',
        level: LogLevel.error,
      );
    } catch (e) {
      log('Get API-Key failed: $e', level: LogLevel.error);
    }
    return null;
  }

  static Future<Map<String, dynamic>?> getSettings() async {
    try {
      final response = await get('/api/nadeko/system/settings');
      if (response.statusCode == 200) {
        return jsonDecode(response.body) as Map<String, dynamic>;
      }
    } catch (e) {
      log('Error getting settings: $e', level: LogLevel.error);
    }
    return null;
  }

  static Future<bool> saveSettings(Map<String, dynamic> settings) async {
    try {
      final response = await post(
        '/api/nadeko/system/settings',
        body: settings,
      );
      if (response.statusCode == 200) return true;
      log(
        'Saving settings failed with HTTP ${response.statusCode}: ${response.body}',
        level: LogLevel.error,
      );
    } catch (e) {
      log('Error saving settings: $e', level: LogLevel.error);
    }
    return false;
  }

  static Future<bool> restartServer() async {
    try {
      final response = await post('/api/nadeko/system/restart');
      if (response.statusCode == 200) return true;
      log(
        'Server restart failed: ${response.statusCode} ${response.body}',
        level: LogLevel.error,
      );
    } catch (e) {
      log('Server restart failed: $e', level: LogLevel.error);
    }
    return false;
  }

  static Future<void> init() async {
    if (kIsWeb) {
      var success = await login(username: '', password: '');
      if (!success) {
        success = await _refreshAccessToken();
      }
      if (success) {
        SettingsManager.isLoggedIn.value = true;
        await SettingsManager.loadFromBackend();
        await SettingsManager.attachAutoSave();
      }
    }
    SettingsManager.isLoggedIn.addListener(_onLoginStateChanged);
    _onLoginStateChanged();
    SettingsManager.serverHost.addListener(restartPolling);
    SettingsManager.serverPort.addListener(restartPolling);
  }

  static void dispose() {
    _stopPolling();
    _refreshTimer?.cancel();
    SettingsManager.isLoggedIn.removeListener(_onLoginStateChanged);
    SettingsManager.serverHost.removeListener(restartPolling);
    SettingsManager.serverPort.removeListener(restartPolling);
  }

  static bool get _shouldPoll =>
      SettingsManager.isLoggedIn.value || !SettingsManager.isRemote;

  static void _startPolling() {
    _timer?.cancel();
    isOnline.value = false;
    serverVersion.value = null;
    _checkStatus();
    _timer = Timer.periodic(const Duration(seconds: 5), (_) => _checkStatus());
  }

  static void _stopPolling() {
    _timer?.cancel();
    _timer = null;
    _debounce?.cancel();
    _debounce = null;
    isOnline.value = false;
    serverVersion.value = null;
  }

  static void _onLoginStateChanged() {
    if (_shouldPoll) {
      _startPolling();
    } else {
      _stopPolling();
    }
  }

  static void restartPolling() {
    _debounce?.cancel();
    _debounce = Timer(const Duration(milliseconds: 200), () {
      _onLoginStateChanged();
    });
  }

  static Future<void> _checkStatus() async {
    try {
      final response = await http.get(
        Uri.parse('$baseUrl/api/nadeko/system/status'),
      );
      if (response.statusCode == 200) {
        isOnline.value = true;
        try {
          final data = jsonDecode(response.body);
          if (data is Map) {
            serverVersion.value = data['version'] as String?;
          }
        } catch (_) {}
      } else {
        isOnline.value = false;
        serverVersion.value = null;
        log(
          "Server status check failed: ${response.statusCode} ${response.body}",
        );
      }
    } catch (e) {
      if (isOnline.value) {
        log("Server status check failed: $e", level: LogLevel.error);
      }
      isOnline.value = false;
      serverVersion.value = null;
    }
  }

  static Future<String?> getServerVersion() async {
    await _checkStatus();
    return serverVersion.value;
  }
}
