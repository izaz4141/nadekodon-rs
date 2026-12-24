import 'dart:typed_data';

import 'package:nadekodon/src/bindings/bindings.dart';
import 'package:nadekodon/utils/api_service/api_service.dart';
import 'package:nadekodon/utils/bridge/contract.dart';
import 'package:nadekodon/utils/rinf_service/auth.dart';
import 'package:nadekodon/utils/rinf_service/download.dart';
import 'package:nadekodon/utils/rinf_service/native.dart';
import 'package:nadekodon/utils/rinf_service/signal_helper.dart';
import 'package:nadekodon/utils/rinf_service/system.dart';
import 'package:nadekodon/utils/rinf_service/utils.dart';
import 'package:nadekodon/utils/rinf_service/version.dart';
import 'package:nadekodon/utils/settings.dart';

export 'signal_helper.dart';
export 'config.dart'
    show
        setNadekoHome,
        initDatabase,
        generateMasterKey,
        initConfig,
        saveConfig,
        getGlobalSettings;
export 'tagging.dart' show x0, d0;

export 'package:nadekodon/src/bindings/bindings.dart';

class RinfApiService
    with
        AuthRinfApi,
        DownloadRinfApi,
        NativeRinfApi,
        SystemRinfApi,
        UtilsRinfApi,
        VersionRinfApi
    implements ApiServiceContract {
  static final HttpApiService _http = HttpApiService();

  @override
  Stream<AddDownloadRequest> get addDownloadRequests =>
      AddDownloadRequest.rustSignalStream.map((pack) => pack.message);

  @override
  Stream<DownloadList> get downloadListStream =>
      DownloadList.rustSignalStream.map((pack) => pack.message);

  @override
  Future<void> init() async => HttpTransport.init();

  @override
  void dispose() => HttpTransport.dispose();

  @override
  String get baseUrl => _http.baseUrl;

  @override
  Future<bool> login({required String username, required String password}) =>
      _http.login(username: username, password: password);

  @override
  Future<bool> testLogin({
    required String host,
    required int port,
    required String username,
    required String password,
    required String apiKey,
  }) async {
    final result = await testLoginSignal(
      host: host,
      port: port,
      username: username,
      password: password,
      apiKey: apiKey,
    );
    return result.success;
  }

  @override
  Future<String?> getApiKey() async {
    final result = await getApiKeySignal();
    return result.success && result.apiKey.isNotEmpty ? result.apiKey : null;
  }

  @override
  Future<bool> regenerateApiKey() async {
    final result = await regenerateApiKeySignal();
    if (result.success) {
      await SettingsManager.reloadConfig();
    }
    return result.success;
  }

  @override
  Future<bool> changeCredentials({
    required String currentPassword,
    String? newUsername,
    String? newPassword,
    int? serverPort,
  }) async {
    final result = await updateCredentialsSignal(
      currentPassword: currentPassword,
      newUsername: newUsername,
      newPassword: newPassword,
      serverPort: serverPort,
    );
    return result.success;
  }

  @override
  Future<bool> verifyPassword(String password) async {
    final username = SettingsManager.username.value;
    final result = await loginSignal(
      iuser: username,
      ipass: password,
      ruser: username,
      rpass: password,
    );
    return result.success;
  }

  @override
  String getDownloadUrl(String id) => _http.getDownloadUrl(id);

  @override
  Future<Uint8List?> fetchImage(String externalUrl) =>
      _http.fetchImage(externalUrl);
}
