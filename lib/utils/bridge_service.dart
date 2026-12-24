import 'package:flutter/foundation.dart';
import 'package:tuple/tuple.dart';

import 'package:nadekodon/utils/api_service/api_service.dart' as http_impl;
import 'package:nadekodon/utils/bridge/contract.dart';
import 'package:nadekodon/utils/platform_service.dart';
import 'package:nadekodon/utils/rinf_service/rinf_service.dart'
    show
        AddDownloadRequest,
        DownloadList,
        DownloadDetails,
        UrlQueryOutput,
        YtdlQueryOutput,
        YtdlFormat,
        CategoryDisplay;
import 'package:nadekodon/utils/rinf_service/rinf_service.dart' as rinf_impl;
import 'package:nadekodon/utils/settings.dart';
import 'package:nadekodon/utils/system_service.dart';

export 'package:nadekodon/utils/rinf_service/rinf_service.dart'
    show
        DownloadList,
        DownloadGlance,
        DownloadDetails,
        PartInfo,
        AddDownloadRequest,
        UrlQueryOutput,
        YtdlQueryOutput,
        YtdlItem,
        YtdlFormat,
        CategoryDisplay;

class BridgeService {
  static final ValueNotifier<bool> isOnline = http_impl.HttpTransport.isOnline;
  static final ValueNotifier<String?> serverVersion =
      http_impl.HttpTransport.serverVersion;

  static ApiServiceContract? _impl;
  static ApiServiceContract? _localImpl;
  static bool _httpMode = false;

  static ApiServiceContract get impl {
    final httpMode = kIsWeb || PlatformService().isRemote;
    if (_impl == null || httpMode != _httpMode) {
      _httpMode = httpMode;
      _impl = httpMode
          ? http_impl.HttpApiService()
          : rinf_impl.RinfApiService();
    }
    return _impl!;
  }

  static ApiServiceContract get localImpl =>
      _localImpl ??= rinf_impl.RinfApiService();

  static Future<void> init() => impl.init();

  static void dispose() => impl.dispose();

  static Future<void> initNativeRuntime() => localImpl.initNativeRuntime();

  static void shutdownNative() => localImpl.shutdownNative();

  static Stream<({String level, String message})> get rustLogMessages =>
      localImpl.rustLogMessages;

  static int get sessionInstallVersion =>
      http_impl.HttpTransport.sessionInstallVersion;

  static String get sessionCookieHeader =>
      http_impl.HttpTransport.sessionCookieHeader;

  static void setRemoteApiKey(String apiKey) =>
      http_impl.HttpTransport.setRemoteApiKey(apiKey);

  static void clearRemoteApiKey() =>
      http_impl.HttpTransport.clearRemoteApiKey();

  static void applySession({
    required String accessToken,
    required String csrfToken,
    String refreshToken = '',
    int expiresIn = 0,
    int refreshExpiresIn = 0,
    int? installVersion,
  }) => http_impl.HttpTransport.applySession(
    accessToken: accessToken,
    csrfToken: csrfToken,
    refreshToken: refreshToken,
    expiresIn: expiresIn,
    refreshExpiresIn: refreshExpiresIn,
    installVersion: installVersion,
  );

  static void invalidateSession() =>
      http_impl.HttpTransport.invalidateSession();

  static void clearAuth({bool keepRefreshToken = false}) =>
      http_impl.HttpTransport.clearAuth(keepRefreshToken: keepRefreshToken);

  static Future<bool> revokeSession() =>
      http_impl.HttpTransport.revokeSession();

  static Future<void> logout() => http_impl.HttpTransport.logout();

  static String get baseUrl => impl.baseUrl;

  static Future<Uint8List?> fetchImage(String externalUrl) =>
      impl.fetchImage(externalUrl);

  static Stream<AddDownloadRequest> get addDownloadRequests =>
      impl.addDownloadRequests;

  static Stream<DownloadList> get downloadListStream => impl.downloadListStream;

  static void restartPolling() {
    _impl = null;
    http_impl.HttpTransport.restartPolling();
  }

  // ---------------------------------------------------------------------------
  // Runtime / configuration
  // ---------------------------------------------------------------------------

  static Future<bool> setNadekoHome(String path, String deviceId) async {
    if (kIsWeb) return true;
    return rinf_impl.setNadekoHome(path, deviceId);
  }

  static Future<bool> initDatabase() async {
    if (kIsWeb) return true;
    return rinf_impl.initDatabase();
  }

  static Future<bool> generateMasterKey() async {
    if (kIsWeb) return true;
    return rinf_impl.generateMasterKey();
  }

  static Future<
    ({
      bool success,
      String? error,
      Map<String, dynamic>? settings,
      bool isFirstRun,
    })
  >
  initConfig() async {
    if (kIsWeb) {
      return (
        success: false,
        error: 'Config is not managed in the browser',
        settings: null,
        isFirstRun: false,
      );
    }
    return rinf_impl.initConfig();
  }

  static Future<Map<String, dynamic>?> getGlobalSettings() async {
    if (kIsWeb || PlatformService().isRemote) {
      return impl.getSettings();
    }
    return rinf_impl.getGlobalSettings();
  }

  static Future<({bool success, String? error})> saveConfig(
    Map<String, dynamic> settings,
  ) async {
    if (kIsWeb) {
      final ok = await impl.saveSettings(settings);
      return (success: ok, error: ok ? null : 'Failed to save settings');
    }
    return rinf_impl.saveConfig(settings);
  }

  static Future<bool> saveSettings(Map<String, dynamic> settings) async {
    if (kIsWeb || PlatformService().isRemote) {
      return impl.saveSettings(settings);
    }
    final result = await rinf_impl.saveConfig(settings);
    return result.success;
  }

  static Future<bool> saveLocalConfig(Map<String, dynamic> settings) async {
    if (kIsWeb) return true;
    final result = await rinf_impl.saveConfig(settings);
    return result.success;
  }

  static void startServer({required int port}) {
    if (!kIsWeb) {
      rinf_impl.RinfApiService().startServer(port: port);
    }
  }

  static Future<bool> restartServer() => impl.restartServer();

  static Future<String?> getApiKey() async {
    if (!kIsWeb && !PlatformService().isRemote) {
      final local = localImpl;
      if (local is rinf_impl.RinfApiService) {
        return local.getApiKey();
      }
    }
    return impl.getApiKey();
  }

  static Future<bool> regenerateApiKey() async {
    if (!kIsWeb && !PlatformService().isRemote) {
      final local = localImpl;
      if (local is rinf_impl.RinfApiService) {
        return local.regenerateApiKey();
      }
    }
    return impl.regenerateApiKey();
  }

  static Future<bool> changeCredentials({
    required String currentPassword,
    String? newUsername,
    String? newPassword,
    int? serverPort,
  }) async {
    if (!kIsWeb && !PlatformService().isRemote) {
      final local = localImpl;
      if (local is rinf_impl.RinfApiService) {
        return local.changeCredentials(
          currentPassword: currentPassword,
          newUsername: newUsername,
          newPassword: newPassword,
          serverPort: serverPort,
        );
      }
    }
    return impl.changeCredentials(
      currentPassword: currentPassword,
      newUsername: newUsername,
      newPassword: newPassword,
      serverPort: serverPort,
    );
  }

  static Future<bool> verifyPassword(String password) =>
      impl.verifyPassword(password);

  // ---------------------------------------------------------------------------
  // Auth / accounts
  // ---------------------------------------------------------------------------

  static Future<bool> login({
    required String username,
    required String password,
  }) => impl.login(username: username, password: password);

  static Future<bool> testLogin({
    required String host,
    required int port,
    required String username,
    required String password,
    required String apiKey,
  }) async {
    if (!kIsWeb) {
      final local = localImpl;
      if (local is rinf_impl.RinfApiService) {
        final result = await local.testLoginSignal(
          host: host,
          port: port,
          username: username,
          password: password,
          apiKey: apiKey,
        );
        return result.success;
      }
    }
    return impl.testLogin(
      host: host,
      port: port,
      username: username,
      password: password,
      apiKey: apiKey,
    );
  }

  static Future<({bool success, String apiKey, String? error})> addAccount({
    required String host,
    required int port,
    required String username,
    required String password,
    required String apiKey,
    required String label,
  }) async {
    if (!kIsWeb) {
      final local = localImpl;
      if (local is rinf_impl.RinfApiService) {
        final result = await local.addAccountSignal(
          host: host,
          port: port,
          username: username,
          password: password,
          apiKey: apiKey,
          label: label,
        );
        if (result.success) await SettingsManager.reloadConfig();
        return result;
      }
    }
    return (
      success: false,
      apiKey: '',
      error: 'Account management requires the hub',
    );
  }

  static Future<({bool success, String? error})> removeAccount({
    required String host,
    required int port,
    required String username,
  }) async {
    if (!kIsWeb) {
      final local = localImpl;
      if (local is rinf_impl.RinfApiService) {
        final result = await local.removeAccountSignal(
          host: host,
          port: port,
          username: username,
        );
        if (result.success) await SettingsManager.reloadConfig();
        return result;
      }
    }
    return (success: false, error: 'Account management requires the hub');
  }

  static Future<({bool success, String? error})> updateStoredAccountApiKey({
    required String host,
    required int port,
    required String username,
    required String apiKey,
  }) async {
    if (!kIsWeb) {
      final local = localImpl;
      if (local is rinf_impl.RinfApiService) {
        return local.updateAccountApiKeySignal(
          host: host,
          port: port,
          username: username,
          apiKey: apiKey,
        );
      }
    }
    return (success: false, error: 'Account management requires the hub');
  }

  static Future<({bool success, String? error})> updateCredentials({
    required String currentPassword,
    String? newUsername,
    String? newPassword,
    int? serverPort,
  }) async {
    if (!kIsWeb) {
      final local = localImpl;
      if (local is rinf_impl.RinfApiService) {
        final result = await local.updateCredentialsSignal(
          currentPassword: currentPassword,
          newUsername: newUsername,
          newPassword: newPassword,
          serverPort: serverPort,
        );
        return result;
      }
    }
    final ok = await impl.changeCredentials(
      currentPassword: currentPassword,
      newUsername: newUsername,
      newPassword: newPassword,
      serverPort: serverPort,
    );
    return (success: ok, error: ok ? null : 'Failed to update credentials');
  }

  static Future<
    ({
      bool success,
      bool unauthorized,
      String accessToken,
      String csrfToken,
      int expiresIn,
      String refreshToken,
      int refreshExpiresIn,
      String username,
      String label,
      String apiKey,
      String? error,
    })
  >
  signInStoredAccount({
    required String host,
    required int port,
    required String username,
  }) async {
    if (kIsWeb) {
      return (
        success: false,
        unauthorized: false,
        accessToken: '',
        csrfToken: '',
        expiresIn: 0,
        refreshToken: '',
        refreshExpiresIn: 0,
        username: username,
        label: '',
        apiKey: '',
        error: 'Stored sign-in is not available in the browser',
      );
    }
    final local = localImpl;
    if (local is rinf_impl.RinfApiService) {
      return local.signInStoredAccountSignal(
        host: host,
        port: port,
        username: username,
      );
    }
    return (
      success: false,
      unauthorized: false,
      accessToken: '',
      csrfToken: '',
      expiresIn: 0,
      refreshToken: '',
      refreshExpiresIn: 0,
      username: username,
      label: '',
      apiKey: '',
      error: 'Stored sign-in is unavailable',
    );
  }

  static Future<String?> getServerVersion() => impl.getServerVersion();

  static Future<Map<String, dynamic>?> getSettings() => impl.getSettings();

  static Future<bool> restartServerHttp() => impl.restartServer();

  // ---------------------------------------------------------------------------
  // Downloads
  // ---------------------------------------------------------------------------

  static Future<DownloadList?> getDownloadList({
    String? id,
    int offsetIndex = 0,
    int before = 0,
    int after = 0,
    List<String> statuses = const [],
    int? tag,
    String? searchQuery,
    int? sortBy,
    bool? ascending,
    List<String> categories = const [],
    String? revision,
  }) => impl.getDownloadList(
    id: id,
    offsetIndex: offsetIndex,
    before: before,
    after: after,
    statuses: statuses,
    tag: tag,
    searchQuery: searchQuery,
    sortBy: sortBy,
    ascending: ascending,
    categories: categories,
    revision: revision,
  );

  static Stream<DownloadList> streamDownloadList({
    String? id,
    int offsetIndex = 0,
    int before = 0,
    int after = 0,
    List<String> statuses = const [],
    int? tag,
    String? searchQuery,
    int? sortBy,
    bool? ascending,
    List<String> categories = const [],
    Duration interval = const Duration(milliseconds: 500),
    String? revision,
  }) => impl.streamDownloadList(
    id: id,
    offsetIndex: offsetIndex,
    before: before,
    after: after,
    statuses: statuses,
    tag: tag,
    searchQuery: searchQuery,
    sortBy: sortBy,
    ascending: ascending,
    categories: categories,
    interval: interval,
    revision: revision,
  );

  static Future<DownloadDetails?> getDownloadDetails(String id) =>
      impl.getDownloadDetails(id);

  static String getDownloadUrl(String id) => impl.getDownloadUrl(id);

  static List<Tuple2<String, String>>? _headersForUrl(String? url) {
    if (url == null || url.isEmpty) return null;
    final uri = Uri.tryParse(url);
    if (uri == null) return null;
    final headers = http_impl.HttpTransport.headersFor(uri);
    if (headers.isEmpty) return null;
    return [
      for (final entry in headers.entries) Tuple2(entry.key, entry.value),
    ];
  }

  static Future<List<String>?> addDownload({
    String? url,
    required String dest,
    bool isYtdl = false,
    YtdlFormat? videoFormat,
    YtdlFormat? audioFormat,
    String? cookie,
    String? userAgent,
    String? referer,
    String? category,
    bool forceLocal = false,
  }) => (forceLocal ? localImpl : impl).addDownload(
    url: url,
    dest: dest,
    isYtdl: isYtdl,
    videoFormat: videoFormat,
    audioFormat: audioFormat,
    cookie: cookie,
    userAgent: userAgent,
    referer: referer,
    category: category,
    headers: _headersForUrl(url),
  );

  static Future<bool> pauseDownload(String id) => impl.pauseDownload(id);

  static Future<bool> resumeDownload(String id) => impl.resumeDownload(id);

  static Future<bool> updateUrl(String id, String newUrl) =>
      impl.updateUrl(id, newUrl);

  static Future<bool> cancelDownload(String id) => impl.cancelDownload(id);

  static Future<bool> deleteDownload(String id, bool deleteFile) =>
      impl.deleteDownload(id, deleteFile);

  static Future<List<CategoryDisplay>?> getCategories({String? id}) =>
      impl.getCategories(id: id);

  static Future<bool> updateCategories(List<CategoryDisplay> categories) =>
      impl.updateCategories(categories);

  static Future<UrlQueryOutput?> queryUrl({
    String? id,
    required String url,
    String? cookie,
    String? userAgent,
    String? referer,
    bool forceLocal = false,
  }) => (forceLocal ? localImpl : impl).queryUrl(
    id: id,
    url: url,
    cookie: cookie,
    userAgent: userAgent,
    referer: referer,
    headers: _headersForUrl(url),
  );

  static Future<YtdlQueryOutput?> queryYtdl({
    String? id,
    required String url,
    bool forceLocal = false,
  }) => (forceLocal ? localImpl : impl).queryYtdl(id: id, url: url);

  static Future<String?> getCurrentVersion(String app) =>
      impl.getCurrentVersion(app);

  static Future<VersionInfo?> getLatestVersion(
    String owner,
    String repo, {
    bool nightly = false,
    bool atomic = true,
  }) => impl.getLatestVersion(owner, repo, nightly: nightly, atomic: atomic);

  static Future<String?> compareVersions(List<String> versions) =>
      impl.compareVersions(versions);
}
