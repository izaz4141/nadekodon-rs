import 'package:nadekodon/utils/api_service/api_service.dart';
import 'package:nadekodon/src/bindings/bindings.dart';

import 'config.dart';

final HttpApiService _http = HttpApiService();

mixin SystemRinfApi {
  Future<String?> getServerVersion() => _http.getServerVersion();

  Future<Map<String, dynamic>?> getSettings() => getGlobalSettings();

  Future<bool> saveSettings(Map<String, dynamic> settings) async {
    final result = await saveConfig(settings);
    return result.success;
  }

  Future<bool> restartServer() => _http.restartServer();

  void startServer({required int port}) {
    StartServer(port: port).sendSignalToRust();
  }
}
