import 'package:nadeko_ui/nadeko_ui.dart' show LogLevel, log;

import 'dart:convert';

import 'package:http/http.dart' as http;

import 'package:nadekodon/utils/settings.dart';

import 'http_client.dart';

mixin AuthHttpApi {
  Future<bool> login({
    required String username,
    required String password,
  }) async {
    final success = await HttpTransport.login(
      username: username,
      password: password,
    );
    if (success) {
      SettingsManager.username.value = username;
      await SettingsManager.loadFromBackend();
      await SettingsManager.attachAutoSave();
    }
    return success;
  }

  Future<bool> testLogin({
    required String host,
    required int port,
    required String username,
    required String password,
  }) async {
    try {
      final credentials = base64Encode(utf8.encode('$username:$password'));
      final base = host.contains('://') ? host : 'http://$host';
      final response = await http.post(
        Uri.parse(
          '${base.replaceFirst(RegExp(r'/+$'), '')}:$port/api/nadeko/auth/login',
        ),
        headers: {'Authorization': 'Basic $credentials'},
      );
      return response.statusCode == 200;
    } catch (e) {
      log('Test login error: $e', level: LogLevel.error);
    }
    return false;
  }

  Future<bool> regenerateApiKey() => HttpTransport.regenerateApiKey();

  Future<bool> changeCredentials({
    required String currentPassword,
    String? newUsername,
    String? newPassword,
    int? serverPort,
  }) async {
    try {
      final verified = await HttpTransport.verifyPassword(currentPassword);
      if (!verified) return false;
      final patch = <String, dynamic>{
        'username': ?newUsername,
        if (newPassword != null && newPassword.isNotEmpty)
          'password': newPassword,
        'server_port': ?serverPort,
      };
      if (patch.isEmpty) return true;
      final ok = await HttpTransport.saveSettings(patch);
      if (ok) {
        await SettingsManager.reloadConfig();
      }
      return ok;
    } catch (e) {
      log('Change credentials error: $e', level: LogLevel.error);
    }
    return false;
  }

  Future<bool> verifyPassword(String password) =>
      HttpTransport.verifyPassword(password);
}
