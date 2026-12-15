import 'dart:async';

import 'package:flutter/foundation.dart';
import 'package:material_ui/material_ui.dart';
import 'package:nadeko_ui/nadeko_ui.dart' show LogLevel, log;
import 'package:flutter/services.dart';
import 'package:toml/toml.dart';

import 'package:nadekodon/utils/platform_service.dart';
import 'package:nadekodon/utils/speed_scheduler.dart';
import 'package:nadekodon/utils/io_service.dart';
import 'package:nadekodon/utils/bridge_service.dart';
import 'package:nadekodon/utils/system_service.dart';
import 'package:nadekodon/utils/helper.dart';
import 'package:nadekodon/models/account.dart';

class SettingsManager {
  static const String masterKeyFile = 'master.key';
  static const String schemaAsset = 'assets/docs/settings_schema.toml';
  static late IOService _ioService;
  static late String configPath;
  static bool isFirstRun = false;
  static Map<String, dynamic> defaults = {};

  // Your ValueNotifiers
  static final retreatToTray = ValueNotifier<bool>(true);
  static final downloadFolder = ValueNotifier<String>('');
  static final serverHost = ValueNotifier<String>('127.0.0.1');
  static final serverPort = ValueNotifier<int>(8080);
  static final serverApiKey = ValueNotifier<String>('');
  static final encryptedServerApiKey = ValueNotifier<String>('');
  static final username = ValueNotifier<String>('');
  static final password = ValueNotifier<String>('');
  static final hashedPassword = ValueNotifier<String>('');

  static final accounts = ValueNotifier<List<Account>>([]);
  static final Map<ValueNotifier, VoidCallback> _autoSaveListeners = {};

  // Speed Scheduler
  static final speedLimit = ValueNotifier<double>(0.0);
  static final speedMode = ValueNotifier<SpeedMode>(SpeedMode.fixed);
  static final speedSchedule = ValueNotifier<List<ScheduleRule>>([]);

  static final downloadThreads = ValueNotifier<int>(8);
  static final concurrencyLimit = ValueNotifier<int>(3);
  static final downloadTimeout = ValueNotifier<int>(30);
  static final downloadRetries = ValueNotifier<int>(5);
  static final downloadZipCacheTtl = ValueNotifier<int>(86400);
  static final seedingRatio = ValueNotifier<double>(1.0);
  static final seedingTime = ValueNotifier<int>(30);
  static final stalledTime = ValueNotifier<int>(30);

  // Theme Settings
  static final themeMode = ValueNotifier<ThemeMode>(ThemeMode.system);
  static final useDynamicColor = ValueNotifier<bool>(true);
  static final customColor = ValueNotifier<int>(0xFFFF4081);

  static final checkNightly = ValueNotifier<bool>(false);

  // Login Settings
  static final requireLogin = ValueNotifier<bool>(kIsWeb);
  static final isLoggedIn = ValueNotifier<bool>(false);

  static final _AuthChangeNotifier _authChanges = _AuthChangeNotifier([
    serverApiKey,
    isLoggedIn,
    serverHost,
    serverPort,
  ]);

  /// Fires when the credentials or endpoint used for authenticated requests
  /// change. Long-lived streams listen to this to reconnect with the new
  /// authorization instead of retrying with rejected credentials.
  ///
  /// Account switches suspend this while host, port and API key are installed
  /// so listeners never observe a half-updated endpoint/credential pair.
  static Listenable get authChanges => _authChanges;

  static Future<void> loadDefaults() async {
    try {
      final raw = TomlDocument.parse(await rootBundle.loadString(schemaAsset))
          .toMap();
      final settings = raw['settings'];
      if (settings is Map<String, dynamic>) {
        defaults = {
          for (final entry in settings.entries)
            if (entry.value is Map &&
                (entry.value as Map).containsKey('default'))
              entry.key: (entry.value as Map)['default'],
        };
      }
    } catch (e) {
      log('Error loading settings schema asset: $e', level: LogLevel.error);
    }
  }

  /// Returns the manifest default for a flat settings key.
  static dynamic defaultFor(String key) => defaults[key];

  static Future<void> init() async {
    _ioService = IOServiceFactory.create();
    await loadDefaults();

    if (kIsWeb) {
      SpeedScheduler.init();
      return;
    }

    final downloadsDir = await _ioService.getDownloadsDir();
    final configDir = await _ioService.getConfigDir();

    String defaultDownloadFolder = '';
    if (PlatformService.isAndroid) {
      defaultDownloadFolder = '/storage/emulated/0/Download';
    } else {
      defaultDownloadFolder = downloadsDir;
    }

    if (defaultDownloadFolder.isNotEmpty) {
      final exists = await _ioService.directoryExists(defaultDownloadFolder);
      if (!exists) {
        await _ioService.createDirectory(
          defaultDownloadFolder,
          recursive: true,
        );
      }
    }

    configPath = '$configDir/config/config.toml';
    final legacyExists = await _ioService.fileExists('$configDir/config.json');
    final configExists = await _ioService.fileExists(configPath);
    isFirstRun = !configExists && !legacyExists;

    final result = await BridgeService.readLocalConfig(configPath);

    if (result.settings != null) {
      final Map<String, dynamic> data = result.settings!;
      serverHost.value =
          data['server_host'] ?? (defaults['server_host'] ?? '127.0.0.1');
      serverPort.value =
          data['server_port'] ?? (defaults['server_port'] ?? 8080);
      await _applyFromJson(data);
      await _saveAll();
    } else if (result.success) {
      isFirstRun = true;
      downloadFolder.value = defaultDownloadFolder;
      await applyDefaultSettings();
      await regenerateApiKey();
      await _saveAll();
    } else {
      // Don't overwrite an unreadable config; run on in-memory defaults.
      log('Failed to read config: ${result.error}', level: LogLevel.error);
      await applyDefaultSettings();
    }

    attachAutoSave();
    SpeedScheduler.init();
  }

  static Future<void> _applyFromJson(Map<String, dynamic> json) async {
    retreatToTray.value =
        json['retreat_to_tray'] ?? defaults['retreat_to_tray'];
    downloadFolder.value = json['download_folder'] ?? '';

    final isRemote = PlatformService().isRemote;
    final storedApiKey = json['server_api_key'] as String? ?? '';

    if (!isRemote) {
      if (storedApiKey.isEmpty) {
        await regenerateApiKey();
      } else {
        final configDir = await _ioService.getConfigDir();
        final masterKeyPath = '$configDir/$masterKeyFile';
        final masterKeyExists = await _ioService.fileExists(masterKeyPath);
        String? masterKey;
        if (masterKeyExists) {
          final encoded = await _ioService.readFile(masterKeyPath);
          masterKey = await BridgeService.d0(encoded);
        }
        if (masterKey != null) {
          if (storedApiKey.startsWith('NDK:')) {
            final decrypted = await decryptKey(storedApiKey, masterKey);
            if (decrypted != null) {
              serverApiKey.value = decrypted;
              encryptedServerApiKey.value = storedApiKey;
            } else {
              await regenerateApiKey();
            }
          } else if (storedApiKey.isNotEmpty) {
            final encrypted = await encryptKey(storedApiKey, masterKey);
            if (encrypted != null) {
              serverApiKey.value = storedApiKey;
              encryptedServerApiKey.value = encrypted;
              await saveChanged('server_api_key', encrypted);
            } else {
              await regenerateApiKey();
            }
          } else {
            await regenerateApiKey();
          }
        } else {
          await regenerateApiKey();
        }
      }
    }

    if (json.containsKey('username')) {
      final user = json['username'] as String?;
      username.value = (user == null || user.isEmpty)
          ? defaults['username']
          : user;
    }

    if (!isRemote) {
      final encodedPassword = json['password'] as String?;
      if (encodedPassword != null &&
          encodedPassword.isNotEmpty &&
          isValidHash(encodedPassword)) {
        password.value = encodedPassword;
        hashedPassword.value = encodedPassword;
      } else {
        password.value = await hashPassword(defaults['password']);
        hashedPassword.value = password.value;
      }
    }

    // Speed Scheduler
    speedLimit.value = (json['speed_limit'] ?? defaults['speed_limit'])
        .toDouble();
    speedMode.value =
        SpeedMode.values[json['speed_mode'] ?? defaults['speed_mode']];
    if (json['speed_schedule'] != null) {
      speedSchedule.value = (json['speed_schedule'] as List)
          .map((e) => ScheduleRule.fromJson(e))
          .toList();
    }

    downloadThreads.value =
        json['download_threads'] ?? defaults['download_threads'];
    concurrencyLimit.value =
        json['concurrency_limit'] ?? defaults['concurrency_limit'];
    downloadTimeout.value =
        json['download_timeout'] ?? defaults['download_timeout'];
    downloadRetries.value =
        json['download_retries'] ?? defaults['download_retries'];
    downloadZipCacheTtl.value =
        json['download_zip_cache_ttl'] ?? defaults['download_zip_cache_ttl'];

    seedingRatio.value = (json['seeding_ratio'] ?? defaults['seeding_ratio'])
        .toDouble();
    seedingTime.value = json['seeding_time'] ?? defaults['seeding_time'];
    stalledTime.value = json['stalled_time'] ?? defaults['stalled_time'];

    // Theme Settings
    if (json['theme_mode'] != null) {
      themeMode.value = ThemeMode.values[json['theme_mode']];
    } else if (defaults['theme_mode'] != null) {
      themeMode.value = ThemeMode.values[defaults['theme_mode']];
    }
    useDynamicColor.value =
        json['use_dynamic_color'] ?? defaults['use_dynamic_color'];
    customColor.value = json['custom_color'] ?? defaults['custom_color'];
    checkNightly.value = json['check_nightly'] ?? defaults['check_nightly'];
    if (json.containsKey('require_login')) {
      requireLogin.value = json['require_login'] ?? false;
    }

    if (json['accounts'] != null) {
      final accountList = <Account>[];
      for (final accJson in json['accounts']) {
        accountList.add(await Account.fromJson(accJson));
      }
      accounts.value = accountList;
    }
  }

  static Future<Map<String, dynamic>> _toJson() async => {
    'retreat_to_tray': retreatToTray.value,
    'download_folder': downloadFolder.value,
    'server_host': serverHost.value,
    'server_port': serverPort.value,
    'server_api_key': encryptedServerApiKey.value,
    'username': username.value,
    'password': hashedPassword.value,
    'speed_limit': speedLimit.value,
    'speed_mode': speedMode.value.index,
    'speed_schedule': speedSchedule.value.map((e) => e.toJson()).toList(),
    'download_threads': downloadThreads.value,
    'concurrency_limit': concurrencyLimit.value,
    'download_timeout': downloadTimeout.value,
    'stalled_time': stalledTime.value,
    'download_retries': downloadRetries.value,
    'download_zip_cache_ttl': downloadZipCacheTtl.value,
    'seeding_ratio': seedingRatio.value,
    'seeding_time': seedingTime.value,
    'theme_mode': themeMode.value.index,
    'use_dynamic_color': useDynamicColor.value,
    'custom_color': customColor.value,
    'check_nightly': checkNightly.value,
    'require_login': requireLogin.value,
    'accounts': accounts.value.map((e) => e.toJson()).toList(),
  };

  static Future<void> reloadConfig() async {
    if (PlatformService().isRemote) return await loadFromBackend();

    final configDir = await _ioService.getConfigDir();
    configPath = '$configDir/config/config.toml';
    final result = await BridgeService.readLocalConfig(configPath);
    final data = result.settings;
    if (data != null) {
      serverHost.value =
          data['server_host'] ?? (defaults['server_host'] ?? '127.0.0.1');
      serverPort.value =
          data['server_port'] ?? (defaults['server_port'] ?? 8080);
      await _applyFromJson(data);
    } else if (!result.success) {
      log('Failed to read config: ${result.error}', level: LogLevel.error);
    }
  }

  static Future<void> _saveAll() async {
    if (kIsWeb) {
      await _saveToBackend();
      return;
    }
    await _persistLocal(await _toJson());
  }

  /// Persists [settings] into the config document via the hub (Rust owns all
  /// writes).
  static Future<void> _persistLocal(Map<String, dynamic> settings) async {
    final success = await BridgeService.writeLocalConfig(configPath, settings);
    if (!success) {
      log('Failed to persist settings to config', level: LogLevel.error);
    }
  }

  static Future<void> saveChanged(String key, dynamic value) async {
    if (PlatformService().isRemote) {
      if (key != 'accounts') {
        await _saveToBackend();
      }
    } else {
      _sendSettings(key, value);
    }
    if (kIsWeb) return;

    if (key == 'password') {
      final hashed = await hashPassword(value);
      hashedPassword.value = hashed;
      await _persistLocal({key: hashed});
    } else {
      await _persistLocal({key: value});
    }
  }

  static void attachAutoSave() {
    detachAutoSave();

    void add(ValueNotifier n, String key, [dynamic Function()? getValue]) {
      void listener() =>
          saveChanged(key, getValue != null ? getValue() : n.value);
      n.addListener(listener);
      _autoSaveListeners[n] = listener;
    }

    add(retreatToTray, 'retreat_to_tray');
    add(downloadFolder, 'download_folder');
    add(serverHost, 'server_host');
    add(speedLimit, 'speed_limit');
    add(speedMode, 'speed_mode', () => speedMode.value.index);
    add(
      speedSchedule,
      'speed_schedule',
      () => speedSchedule.value.map((e) => e.toJson()).toList(),
    );
    add(downloadThreads, 'download_threads');
    add(concurrencyLimit, 'concurrency_limit');
    add(downloadTimeout, 'download_timeout');
    add(downloadRetries, 'download_retries');
    add(downloadZipCacheTtl, 'download_zip_cache_ttl');
    add(seedingRatio, 'seeding_ratio');
    add(seedingTime, 'seeding_time');
    add(stalledTime, 'stalled_time');
    add(themeMode, 'theme_mode', () => themeMode.value.index);
    add(useDynamicColor, 'use_dynamic_color');
    add(customColor, 'custom_color');
    add(checkNightly, 'check_nightly');
    add(
      accounts,
      'accounts',
      () => accounts.value.map((e) => e.toJson()).toList(),
    );
  }

  static void detachAutoSave() {
    _autoSaveListeners.forEach((notifier, listener) {
      notifier.removeListener(listener);
    });
    _autoSaveListeners.clear();
  }

  static void _sendSettings(String key, dynamic value) {
    switch (key) {
      case 'download_folder':
        BridgeService.updateSettings(downloadDir: value);
        break;
      case 'speed_limit':
        if (speedMode.value == SpeedMode.fixed) {
          sendSpeedLimit(value);
        }
        break;
      case 'download_threads':
        BridgeService.updateSettings(downloadThreads: value);
        break;
      case 'concurrency_limit':
        BridgeService.updateSettings(concurrencyLimit: value);
        break;
      case 'download_retries':
        BridgeService.updateSettings(downloadRetries: value);
        break;
      case 'download_timeout':
        BridgeService.updateSettings(downloadTimeout: value);
        break;
      case 'seeding_ratio':
        BridgeService.updateSettings(seedingRatio: value);
        break;
      case 'seeding_time':
        BridgeService.updateSettings(seedingTime: value);
        break;
      case 'stalled_time':
        BridgeService.updateSettings(stalledTime: value);
        break;
    }
  }

  static Future<void> sendAllSettings() async {
    if (kIsWeb) return;
    await BridgeService.updateSettings(
      downloadDir: downloadFolder.value,
      speedLimit: (SpeedScheduler.currentSpeed.value * 1024 * 1024).round(),
      downloadThreads: downloadThreads.value,
      concurrencyLimit: concurrencyLimit.value,
      downloadRetries: downloadRetries.value,
      downloadTimeout: downloadTimeout.value,
      seedingRatio: seedingRatio.value,
      seedingTime: seedingTime.value,
      stalledTime: stalledTime.value,
    );
  }

  static void sendSpeedLimit(double value) {
    if (kIsWeb) return;
    BridgeService.updateSettings(speedLimit: (value * 1024 * 1024).round());
  }

  static Future<void> applyDefaultSettings() async {
    retreatToTray.value = defaults['retreat_to_tray'] ?? true;
    // downloadFolder is usually not reset to default from asset as it's environment dependent
    username.value = defaults['username'];
    password.value = await hashPassword(defaults['password']);
    hashedPassword.value = password.value;
    serverHost.value = defaults['server_host'] ?? '127.0.0.1';
    serverPort.value = defaults['server_port'] ?? 8080;
    speedLimit.value = (defaults['speed_limit'] ?? 0.0).toDouble();
    downloadThreads.value = defaults['download_threads'] ?? 8;
    concurrencyLimit.value = defaults['concurrency_limit'] ?? 3;
    downloadTimeout.value = defaults['download_timeout'] ?? 30;
    stalledTime.value = defaults['stalled_time'] ?? 30;
    downloadRetries.value = defaults['download_retries'] ?? 5;
    downloadZipCacheTtl.value = defaults['download_zip_cache_ttl'] ?? 86400;
    seedingRatio.value = (defaults['seeding_ratio'] ?? 1.0).toDouble();
    seedingTime.value = defaults['seeding_time'] ?? 30;

    if (defaults['theme_mode'] != null) {
      themeMode.value = ThemeMode.values[defaults['theme_mode']];
    }
    useDynamicColor.value = defaults['use_dynamic_color'] ?? true;
    customColor.value = defaults['custom_color'] ?? 0xFFFF4081;
    checkNightly.value = defaults['check_nightly'] ?? false;

    speedMode.value = SpeedMode.values[defaults['speed_mode'] ?? 0];
    speedSchedule.value = [];
  }

  static Future<String> getDatabasePath() async {
    final configDir = await _ioService.getConfigDir();
    return '$configDir/nadekodon.db';
  }

  static Future<String> getTorrentPersistencePath() async {
    final configDir = await _ioService.getConfigDir();
    return '$configDir/torrent_data';
  }

  static Future<String?> decryptKey(String encryptedKey, String masterKey) =>
      BridgeService.decryptKey(encryptedKey, masterKey);

  static Future<String?> encryptKey(
    String plainKey,
    String? existingMasterKey,
  ) => BridgeService.encryptKey(plainKey, existingMasterKey);

  static Future<void> regenerateApiKey() async {
    await BridgeService.regenerateApiKey();
  }

  static Future<void> restartServer() async {
    await BridgeService.restartServer();
  }

  static Future<String> hashPassword(String plainText) async {
    if (plainText.isEmpty) return '';
    try {
      final hashed = await BridgeService.hashPassword(plainText);
      return hashed ?? plainText;
    } catch (e) {
      log("Hashing error: $e", level: LogLevel.error);
      return plainText;
    }
  }

  static Future<void> loadFromBackend() async {
    if (!PlatformService().isRemote) return;
    final data = await BridgeService.getSettings();
    if (data != null) {
      await _applyFromJson(data);
    } else {
      log('Failed to load settings from backend', level: LogLevel.error);
    }
  }

  static Future<void> _saveToBackend() async {
    final jsonMap = await _toJson();
    jsonMap.remove('accounts');
    if (PlatformService().isRemote) {
      // Device-local: never push host/port to the remote server.
      jsonMap.remove('server_host');
      jsonMap.remove('server_port');
    }
    final success = await BridgeService.saveSettings(jsonMap);
    if (!success) {
      log('Failed to save settings to backend', level: LogLevel.error);
    }
  }

  static void addAccount(Account account) {
    final index = accounts.value.indexWhere(
      (a) => a.host == account.host && a.port == account.port,
    );
    if (index != -1) {
      final newAccounts = List<Account>.from(accounts.value);
      newAccounts[index] = account;
      accounts.value = newAccounts;
    } else {
      accounts.value = [...accounts.value, account];
    }
  }

  static void removeAccount(Account account) {
    accounts.value = accounts.value
        .where((a) => !(a.host == account.host && a.port == account.port))
        .toList();
  }

  static Future<void> switchAccount(Account account) async {
    _authChanges.suspend();
    try {
      isLoggedIn.value = false;
      detachAutoSave();
      serverHost.value = account.host;
      serverPort.value = account.port;
      username.value = account.username;

      var apiKey = account.apiKey;
      try {
        final masterKey = await getMasterKey();
        if (masterKey != null && account.apiKey.startsWith('NDK:')) {
          apiKey = await decryptKey(account.apiKey, masterKey) ?? apiKey;
        }
      } catch (e) {
        log('Failed to decrypt account API key: $e', level: LogLevel.error);
      }
      serverApiKey.value = apiKey;
      encryptedServerApiKey.value = account.encryptedApiKey;

      BridgeService.isOnline.value = false;
      BridgeService.serverVersion.value = null;
      SystemService().refreshVersions();
      await loadFromBackend();
      attachAutoSave();
      BridgeService.restartPolling();
    } finally {
      _authChanges.resume();
    }
  }

  static Future<void> switchToLocal() async {
    if (kIsWeb) return;
    _authChanges.suspend();
    try {
      if (PlatformService().isRemote) {
        isLoggedIn.value = false;
      }
      detachAutoSave();
      final result = await BridgeService.readLocalConfig(configPath);
      final data = result.settings;
      if (data != null) {
        serverHost.value =
            data['server_host'] ?? (defaults['server_host'] ?? '127.0.0.1');
        serverPort.value =
            data['server_port'] ?? (defaults['server_port'] ?? 8080);
        await _applyFromJson(data);
      } else {
        if (!result.success) {
          log('Failed to read config: ${result.error}', level: LogLevel.error);
        }
        await applyDefaultSettings();
      }
      BridgeService.isOnline.value = false;
      BridgeService.serverVersion.value = null;
      SystemService().refreshVersions();
      attachAutoSave();
      BridgeService.restartPolling();
    } finally {
      _authChanges.resume();
    }
  }
}

class _AuthChangeNotifier extends ChangeNotifier {
  _AuthChangeNotifier(List<Listenable> sources) {
    for (final source in sources) {
      source.addListener(_handleSourceChange);
    }
  }

  int _suspendDepth = 0;

  void _handleSourceChange() {
    if (_suspendDepth > 0) return;
    notifyListeners();
  }

  void suspend() {
    _suspendDepth++;
  }

  void resume() {
    if (_suspendDepth == 0) return;
    _suspendDepth--;
    if (_suspendDepth == 0) notifyListeners();
  }
}
