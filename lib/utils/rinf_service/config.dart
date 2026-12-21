import 'package:nadeko_ui/nadeko_ui.dart' show LogLevel, log;

import 'dart:convert';

import 'package:nadekodon/src/bindings/bindings.dart';

import 'signal_helper.dart';

Future<bool> setNadekoHome(String path, String deviceId) async {
  try {
    final id = newSignalId();
    final signal = await awaitRustPush<SetNadekoHomeResponse>(
      SetNadekoHomeResponse.rustSignalStream,
      matches: (m) => m.id == id,
      send: () => SetNadekoHome(
        id: id,
        path: path,
        deviceId: deviceId,
      ).sendSignalToRust(),
    );
    return signal?.success ?? false;
  } catch (e) {
    log("Error setting Nadeko home: $e", level: LogLevel.error);
    return false;
  }
}

Future<bool> initDatabase() async {
  try {
    final id = newSignalId();
    final signal = await awaitRustPush<InitDatabaseResponse>(
      InitDatabaseResponse.rustSignalStream,
      matches: (m) => m.id == id,
      send: () => InitDatabase(id: id).sendSignalToRust(),
    );
    return signal?.success ?? false;
  } catch (e) {
    log("Error initializing database: $e", level: LogLevel.error);
    return false;
  }
}

Future<bool> generateMasterKey() async {
  try {
    final id = newSignalId();
    final signal = await awaitRustPush<GenerateMasterKeyResponse>(
      GenerateMasterKeyResponse.rustSignalStream,
      matches: (m) => m.id == id,
      send: () => GenerateMasterKeyRequest(id: id).sendSignalToRust(),
    );
    return signal?.success ?? false;
  } catch (e) {
    log("Error generating master key: $e", level: LogLevel.error);
    return false;
  }
}

Future<
  ({
    bool success,
    String? error,
    Map<String, dynamic>? settings,
    bool isFirstRun,
  })
>
initConfig() async {
  try {
    final id = newSignalId();
    final signal = await awaitRustPush<InitConfigResponse>(
      InitConfigResponse.rustSignalStream,
      matches: (m) => m.id == id,
      send: () => InitConfig(id: id).sendSignalToRust(),
    );
    if (signal == null) {
      return (
        success: false,
        error: 'hub did not respond',
        settings: null,
        isFirstRun: false,
      );
    }
    Map<String, dynamic>? settings;
    final json = signal.settingsJson;
    if (signal.success && json != null && json.isNotEmpty) {
      try {
        settings = jsonDecode(json) as Map<String, dynamic>;
      } catch (_) {}
    }
    return (
      success: signal.success,
      error: signal.error,
      settings: settings,
      isFirstRun: signal.isFirstRun,
    );
  } catch (e) {
    log("Error initializing config: $e", level: LogLevel.error);
    return (
      success: false,
      error: e.toString(),
      settings: null,
      isFirstRun: false,
    );
  }
}

Future<Map<String, dynamic>?> getGlobalSettings() async {
  try {
    final id = newSignalId();
    final signal = await awaitRustPush<GlobalSettingsResponse>(
      GlobalSettingsResponse.rustSignalStream,
      matches: (m) => m.id == id,
      send: () => GetGlobalSettingsRequest(id: id).sendSignalToRust(),
    );
    final json = signal?.settingsJson;
    if (json != null && json.isNotEmpty) {
      return jsonDecode(json) as Map<String, dynamic>;
    }
  } catch (e) {
    log("Error reading global settings: $e", level: LogLevel.error);
  }
  return null;
}

Future<({bool success, String? error})> saveConfig(
  Map<String, dynamic> settings,
) async {
  try {
    final id = newSignalId();
    final signal = await awaitRustPush<SaveConfigResponse>(
      SaveConfigResponse.rustSignalStream,
      matches: (m) => m.id == id,
      send: () => SaveConfigRequest(
        id: id,
        settingsJson: jsonEncode(settings),
      ).sendSignalToRust(),
    );
    if (signal == null) {
      return (success: false, error: 'hub did not respond');
    }
    return (success: signal.success, error: signal.error);
  } catch (e) {
    log("Error saving config: $e", level: LogLevel.error);
    return (success: false, error: e.toString());
  }
}
