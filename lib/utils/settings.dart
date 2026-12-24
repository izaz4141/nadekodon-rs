import 'dart:async';
import 'dart:convert';

import 'package:flutter/foundation.dart';
import 'package:flutter/services.dart';
import 'package:material_ui/material_ui.dart';
import 'package:nadeko_ui/nadeko_ui.dart' show LogLevel, log;
import 'package:toml/toml.dart';

import 'package:nadekodon/models/account.dart';
import 'package:nadekodon/utils/bridge_service.dart';
import 'package:nadekodon/utils/io_service.dart';
import 'package:nadekodon/utils/platform_service.dart';
import 'package:nadekodon/utils/speed_scheduler.dart';
import 'package:nadekodon/utils/system_service.dart';

class _SettingBinding {
  final String path;
  final ValueNotifier<dynamic> notifier;
  final dynamic Function(dynamic raw) decode;
  final dynamic Function(dynamic value) encode;

  const _SettingBinding(
    this.path,
    this.notifier, {
    this.decode = _identity,
    this.encode = _identity,
  });

  static dynamic _identity(dynamic value) => value;
}

enum StoredSignInOutcome { success, failed, rejected, superseded }

class SettingsManager {
  static const String schemaAsset = 'assets/docs/settings_schema.toml';

  static int _sessionEpoch = 0;
  static int beginSessionTransition() => ++_sessionEpoch;
  static bool isCurrentSession(int epoch) => epoch == _sessionEpoch;
  static int get sessionEpoch => _sessionEpoch;

  static IOService? _ioServiceInstance;
  static IOService get _ioService =>
      _ioServiceInstance ??= IOServiceFactory.create();

  static bool isFirstRun = false;
  static Map<String, dynamic> defaults = {};
  static final Set<String> _deviceKeys = {};
  static bool _defaultsLoaded = false;

  static final retreatToTray = ValueNotifier<bool>(!kIsWeb);
  static final downloadFolder = ValueNotifier<String>('');
  static final serverHost = ValueNotifier<String>('127.0.0.1');
  static final serverPort = ValueNotifier<int>(8080);
  static final username = ValueNotifier<String>('admin');
  static final activeAccount = ValueNotifier<String>('');

  static final accounts = ValueNotifier<List<Account>>([]);
  static final Map<ValueNotifier, VoidCallback> _autoSaveListeners = {};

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

  static final themeMode = ValueNotifier<ThemeMode>(ThemeMode.system);
  static final useDynamicColor = ValueNotifier<bool>(true);
  static final customColor = ValueNotifier<int>(0xFFFF4081);
  static final checkNightly = ValueNotifier<bool>(false);
  static final requireLogin = ValueNotifier<bool>(kIsWeb);
  static final isLoggedIn = ValueNotifier<bool>(false);

  static Account? _currentAccount;
  static Account? get currentAccount => _currentAccount;

  static final _AuthChangeNotifier _authChanges = _AuthChangeNotifier([
    isLoggedIn,
    serverHost,
    serverPort,
  ]);
  static Listenable get authChanges => _authChanges;

  static const Duration saveDebounceWindow = Duration(milliseconds: 400);
  static final Map<String, dynamic> _pendingSaves = {};
  static Timer? _saveTimer;
  static Future<void> _flushChain = Future<void>.value();
  static bool _applyingBackend = false;

  static bool get isRemote => PlatformService().isRemote;
  static bool get _runsLocalServer => !kIsWeb && !isRemote;

  static final List<_SettingBinding> _bindings = [
    _SettingBinding('retreat_to_tray', retreatToTray),
    _SettingBinding('download_folder', downloadFolder),
    _SettingBinding('server_host', serverHost),
    _SettingBinding('server_port', serverPort, decode: _decodeInt),
    _SettingBinding('speed_limit', speedLimit, decode: _decodeDouble),
    _SettingBinding(
      'speed_mode',
      speedMode,
      decode: _decodeSpeedMode,
      encode: _encodeSpeedMode,
    ),
    _SettingBinding(
      'speed_schedule',
      speedSchedule,
      decode: _decodeSchedule,
      encode: _encodeSchedule,
    ),
    _SettingBinding('download_threads', downloadThreads, decode: _decodeInt),
    _SettingBinding('concurrency_limit', concurrencyLimit, decode: _decodeInt),
    _SettingBinding('download_timeout', downloadTimeout, decode: _decodeInt),
    _SettingBinding('download_retries', downloadRetries, decode: _decodeInt),
    _SettingBinding(
      'download_zip_cache_ttl',
      downloadZipCacheTtl,
      decode: _decodeInt,
    ),
    _SettingBinding('seeding_ratio', seedingRatio, decode: _decodeDouble),
    _SettingBinding('seeding_time', seedingTime, decode: _decodeInt),
    _SettingBinding('stalled_time', stalledTime, decode: _decodeInt),
    _SettingBinding(
      'theme_mode',
      themeMode,
      decode: _decodeThemeMode,
      encode: _encodeThemeMode,
    ),
    _SettingBinding('use_dynamic_color', useDynamicColor),
    _SettingBinding('custom_color', customColor, decode: _decodeColor),
    _SettingBinding('check_nightly', checkNightly),
    _SettingBinding('require_login', requireLogin),
    _SettingBinding('active_account', activeAccount),
    _SettingBinding(
      'accounts',
      accounts,
      decode: _decodeAccounts,
      encode: _encodeAccounts,
    ),
  ];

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
        _deviceKeys.clear();
        for (final entry in settings.entries) {
          if (entry.value is Map && (entry.value as Map)['scope'] == 'device') {
            _deviceKeys.add(entry.key);
          }
        }
      }
      _defaultsLoaded = true;
    } catch (e) {
      log('Error loading settings schema asset: $e', level: LogLevel.error);
    }
  }

  static Future<void> _ensureDefaults() async {
    if (!_defaultsLoaded) await loadDefaults();
  }

  static dynamic defaultFor(String key) => defaults[key];

  static bool isDevicePath(String path) =>
      _deviceKeys.contains(path) ||
      (path.startsWith('accounts') && _deviceKeys.contains('accounts'));

  static int _decodeInt(dynamic raw) {
    if (raw is num) return raw.toInt();
    return 0;
  }

  static double _decodeDouble(dynamic raw) {
    if (raw is num) return raw.toDouble();
    return 0.0;
  }

  static SpeedMode _decodeSpeedMode(dynamic raw) {
    if (raw is num &&
        raw.toInt() >= 0 &&
        raw.toInt() < SpeedMode.values.length) {
      return SpeedMode.values[raw.toInt()];
    }
    return SpeedMode.fixed;
  }

  static int _encodeSpeedMode(dynamic value) =>
      value is SpeedMode ? value.index : 0;

  static List<ScheduleRule> _decodeSchedule(dynamic raw) {
    if (raw is! List) return [];
    return [
      for (final item in raw)
        if (item is Map<String, dynamic>) ScheduleRule.fromJson(item),
    ];
  }

  static List<dynamic> _encodeSchedule(dynamic value) {
    final list = value is List ? value : const [];
    return [
      for (final rule in list)
        if (rule is ScheduleRule) rule.toJson(),
    ];
  }

  static ThemeMode _decodeThemeMode(dynamic raw) {
    if (raw is num &&
        raw.toInt() >= 0 &&
        raw.toInt() < ThemeMode.values.length) {
      return ThemeMode.values[raw.toInt()];
    }
    if (raw is String) {
      return switch (raw) {
        'light' => ThemeMode.light,
        'dark' => ThemeMode.dark,
        _ => ThemeMode.system,
      };
    }
    return ThemeMode.system;
  }

  static int _encodeThemeMode(dynamic value) =>
      value is ThemeMode ? value.index : 0;

  static int _decodeColor(dynamic raw) {
    if (raw is int) return 0xFF000000 | (raw & 0xFFFFFF);
    if (raw is String && RegExp(r'^#[0-9a-fA-F]{6}$').hasMatch(raw)) {
      return 0xFF000000 | int.parse(raw.substring(1), radix: 16);
    }
    return 0xFFFF4081;
  }

  static List<Account> _decodeAccounts(dynamic raw) {
    if (raw is! List) return [];
    return [
      for (final entry in raw)
        if (entry is Map) Account.fromJson(Map<String, dynamic>.from(entry)),
    ];
  }

  static List<dynamic> _encodeAccounts(dynamic value) {
    final list = value is List ? value : const [];
    return [
      for (final account in list)
        if (account is Account) account.toJson(),
    ];
  }

  static Future<void> init() async {
    _ioServiceInstance = IOServiceFactory.create();
    await _ensureDefaults();

    if (kIsWeb) {
      await detachAutoSave();
      await _loadLocalSettings();
      await attachAutoSave();
      SpeedScheduler.init();
      return;
    }

    final downloadsDir = await _ioService.getDownloadsDir();
    final defaultDownloadFolder = PlatformService.isAndroid
        ? '/storage/emulated/0/Download'
        : downloadsDir;

    if (defaultDownloadFolder.isNotEmpty) {
      final exists = await _ioService.directoryExists(defaultDownloadFolder);
      if (!exists) {
        await _ioService.createDirectory(
          defaultDownloadFolder,
          recursive: true,
        );
      }
    }

    final result = await BridgeService.initConfig();
    isFirstRun = result.isFirstRun;
    final data = result.settings;
    if (data != null) {
      await _applyFromJson(data);
    } else if (!result.success) {
      log('Failed to read config: ${result.error}', level: LogLevel.error);
      await applyDefaultSettings();
    }

    if (isFirstRun) {
      downloadFolder.value = defaultDownloadFolder;
      await saveAll();
    }

    if (isRemote || activeAccount.value.isNotEmpty) {
      final hadRemote = isRemote || _findMarkedAccount() != null;
      if (await _restoreRemoteSession()) {
        await loadFromBackend();
      } else if (hadRemote) {
        requireLogin.value = true;
      }
    }

    await attachAutoSave();
    SpeedScheduler.init();
  }

  static String _accountMarker(Account account) => jsonEncode({
    'host': account.host,
    'port': account.port,
    'username': account.username,
  });

  static Account? _findMarkedAccount() {
    final marker = activeAccount.value;
    if (marker.isEmpty) return null;
    try {
      final data = jsonDecode(marker);
      if (data is! Map) return null;
      final host = data['host'] as String?;
      final port = (data['port'] as num?)?.toInt();
      final username = data['username'] as String?;
      for (final account in accounts.value) {
        if (account.host == host &&
            account.port == port &&
            account.username == username) {
          return account;
        }
      }
    } catch (_) {
      return null;
    }
    return null;
  }

  static Future<bool> _restoreRemoteSession() async {
    Account? match = _findMarkedAccount();
    if (match == null && isRemote) {
      final host = serverHost.value.trim().replaceFirst(RegExp(r'/+$'), '');
      final port = serverPort.value;
      for (final account in accounts.value) {
        final accountHost = account.host.trim().replaceFirst(
          RegExp(r'/+$'),
          '',
        );
        if (accountHost == host && account.port == port) {
          match = account;
          break;
        }
      }
    }
    if (match == null) {
      if (activeAccount.value.isNotEmpty) {
        activeAccount.value = '';
        saveChanged('active_account', '');
      }
      return false;
    }
    serverHost.value = match.host;
    serverPort.value = match.port;
    username.value = match.username;
    _currentAccount = match;
    final outcome = await signInStoredAccount(match);
    if (outcome != StoredSignInOutcome.success) return false;
    final marker = _accountMarker(match);
    if (activeAccount.value != marker) {
      activeAccount.value = marker;
      saveChanged('active_account', marker);
    }
    return true;
  }

  static Future<void> _loadLocalSettings() async {
    final data = await _ioService.readLocalSettings();
    final local = Map<String, dynamic>.fromEntries(
      data.entries.where((entry) => isDevicePath(entry.key)),
    );
    if (local.isEmpty) return;
    await _applyFromJson(local);
  }

  static Future<void> _applyFromJson(
    Map<String, dynamic> json, {
    bool fromBackend = false,
  }) async {
    for (final binding in _bindings) {
      if (fromBackend &&
          (isDevicePath(binding.path) ||
              binding.path == 'server_host' ||
              binding.path == 'server_port')) {
        continue;
      }
      if (!json.containsKey(binding.path)) continue;
      var raw = json[binding.path];
      if (binding.path == 'retreat_to_tray' && kIsWeb) raw = false;
      try {
        binding.notifier.value = binding.decode(raw);
      } catch (e) {
        log(
          'Ignoring unusable value for ${binding.path}: $e',
          level: LogLevel.warning,
        );
      }
    }
    if (json.containsKey('username')) {
      final user = json['username'] as String?;
      username.value = (user == null || user.isEmpty)
          ? (defaults['username'] as String? ?? 'admin')
          : user;
    }
  }

  static void _applyDefaultsToNotifiers() {
    for (final binding in _bindings) {
      if (binding.path == 'download_folder') continue;
      var raw = defaults[binding.path];
      if (binding.path == 'retreat_to_tray' && kIsWeb) raw = false;
      binding.notifier.value = binding.decode(raw);
    }
    username.value = defaults['username'] as String? ?? 'admin';
  }

  static Map<String, dynamic> _toJsonFlat() => {
    for (final binding in _bindings)
      binding.path: binding.encode(binding.notifier.value),
  };

  static Future<void> reloadConfig() async {
    await flushPendingSaves();
    final data = await BridgeService.getGlobalSettings();
    if (data != null) {
      _applyingBackend = true;
      try {
        await _applyFromJson(data, fromBackend: isRemote);
      } finally {
        _applyingBackend = false;
      }
    }
  }

  static Future<void> saveAll() async {
    await flushPendingSaves();
    final flat = _toJsonFlat();
    if (_runsLocalServer) {
      final result = await BridgeService.saveSettings(flat);
      if (!result) {
        log('Failed to save settings', level: LogLevel.error);
      }
      return;
    }
    await _saveLocalFlat(flat);
    await _saveToBackendFlat(flat);
  }

  static void saveChanged(String path, dynamic value) {
    _pendingSaves[path] = value;
    _saveTimer?.cancel();
    _saveTimer = Timer(saveDebounceWindow, () {
      _saveTimer = null;
      unawaited(flushPendingSaves());
    });
  }

  static Future<void> flushPendingSaves() {
    _saveTimer?.cancel();
    _saveTimer = null;
    final pending = Map<String, dynamic>.from(_pendingSaves);
    _pendingSaves.clear();
    if (pending.isEmpty) return _flushChain;
    _flushChain = _flushChain.then((_) async {
      try {
        await _writePending(pending);
      } catch (error) {
        log('Failed to flush pending settings: $error', level: LogLevel.error);
      }
    });
    return _flushChain;
  }

  static Future<void> _writePending(Map<String, dynamic> pending) async {
    if (_runsLocalServer) {
      await BridgeService.saveSettings(pending);
      return;
    }
    final localFlat = <String, dynamic>{};
    final globalFlat = <String, dynamic>{};
    for (final entry in pending.entries) {
      if (isDevicePath(entry.key)) {
        localFlat[entry.key] = entry.value;
      } else {
        globalFlat[entry.key] = entry.value;
      }
    }
    await _saveLocalFlat(localFlat);
    if (globalFlat.isNotEmpty) {
      await _saveToBackendFlat(globalFlat);
    }
  }

  static Future<void> attachAutoSave() async {
    await detachAutoSave();
    for (final binding in _bindings) {
      if (binding.path == 'server_host' || binding.path == 'server_port') {
        continue;
      }
      void listener() {
        if (_applyingBackend) return;
        saveChanged(binding.path, binding.encode(binding.notifier.value));
      }

      binding.notifier.addListener(listener);
      _autoSaveListeners[binding.notifier] = listener;
    }
  }

  static Future<void> detachAutoSave() async {
    await flushPendingSaves();
    _autoSaveListeners.forEach((notifier, listener) {
      notifier.removeListener(listener);
    });
    _autoSaveListeners.clear();
  }

  static Future<void> applyDefaultSettings() async {
    _applyDefaultsToNotifiers();
  }

  static Future<void> sendAllSettings() async {
    if (_runsLocalServer) {
      await flushPendingSaves();
    }
  }

  static void sendSpeedLimit(double value) {
    if (kIsWeb) return;
    unawaited(BridgeService.saveSettings({'speed_limit': value}));
  }

  static Future<bool> regenerateApiKey() async {
    final success = await BridgeService.regenerateApiKey();
    if (!success) return false;
    if (!kIsWeb && isRemote) {
      final account = _currentAccount;
      if (account != null) {
        final key = await BridgeService.getApiKey();
        if (key != null && key.isNotEmpty) {
          BridgeService.setRemoteApiKey(key);
          await BridgeService.updateStoredAccountApiKey(
            host: account.host,
            port: account.port,
            username: account.username,
            apiKey: key,
          );
        }
      }
    }
    return true;
  }

  static Future<void> restartServer() async {
    if (isRemote) {
      await BridgeService.restartServer();
      return;
    }
    BridgeService.startServer(port: serverPort.value);
  }

  static Future<void> loadFromBackend() async {
    if (!isRemote) return;
    final epoch = sessionEpoch;
    await flushPendingSaves();
    if (!isCurrentSession(epoch)) return;
    final data = await BridgeService.getGlobalSettings();
    if (!isCurrentSession(epoch)) return;
    if (data != null) {
      _applyingBackend = true;
      try {
        await _applyFromJson(data, fromBackend: true);
      } finally {
        _applyingBackend = false;
      }
    } else {
      log('Failed to load settings from backend', level: LogLevel.error);
    }
  }

  static Future<void> _saveToBackendFlat(Map<String, dynamic> values) async {
    final payload = Map<String, dynamic>.from(values)
      ..removeWhere((path, _) => isDevicePath(path));
    if (isRemote) {
      payload.remove('server_host');
      payload.remove('server_port');
    }
    if (payload.isEmpty) return;
    final success = await BridgeService.saveSettings(payload);
    if (!success) {
      log('Failed to save settings to backend', level: LogLevel.error);
    }
  }

  static Future<void> _saveLocalFlat(Map<String, dynamic> values) async {
    if (values.isEmpty) return;
    if (kIsWeb) {
      final storable = Map<String, dynamic>.fromEntries(
        values.entries.where((e) => isDevicePath(e.key)),
      );
      if (storable.isEmpty) return;
      final saved = await _ioService.writeLocalSettings(storable);
      if (!saved) {
        log(
          'Failed to persist local settings in browser storage',
          level: LogLevel.error,
        );
      }
      return;
    }
    final local = Map<String, dynamic>.from(values);
    if (isRemote) {
      local.remove('server_host');
      local.remove('server_port');
    }
    if (local.isEmpty) return;
    await BridgeService.saveLocalConfig(local);
  }

  static void addAccount(Account account) {
    final index = accounts.value.indexWhere(
      (a) =>
          a.host == account.host &&
          a.port == account.port &&
          a.username == account.username,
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
        .where(
          (a) =>
              !(a.host == account.host &&
                  a.port == account.port &&
                  a.username == account.username),
        )
        .toList();
  }

  static Future<StoredSignInOutcome> signInStoredAccount(
    Account account, {
    int? epoch,
  }) async {
    final transition = epoch ?? beginSessionTransition();
    final install = BridgeService.sessionInstallVersion;
    final result = await BridgeService.signInStoredAccount(
      host: account.host,
      port: account.port,
      username: account.username,
    );
    if (!isCurrentSession(transition) ||
        install != BridgeService.sessionInstallVersion) {
      return StoredSignInOutcome.superseded;
    }
    if (!result.success || result.accessToken.isEmpty) {
      return result.unauthorized
          ? StoredSignInOutcome.rejected
          : StoredSignInOutcome.failed;
    }
    BridgeService.applySession(
      accessToken: result.accessToken,
      csrfToken: result.csrfToken,
      refreshToken: result.refreshToken,
      expiresIn: result.expiresIn,
      refreshExpiresIn: result.refreshExpiresIn,
      installVersion: install,
    );
    if (isRemote) {
      if (result.apiKey.isNotEmpty) {
        BridgeService.setRemoteApiKey(result.apiKey);
      } else {
        BridgeService.clearRemoteApiKey();
      }
    }
    _currentAccount = account;
    serverHost.value = account.host;
    serverPort.value = account.port;
    username.value = result.username;
    isLoggedIn.value = true;
    return StoredSignInOutcome.success;
  }

  static Future<void> switchAccount(Account account) async {
    final epoch = beginSessionTransition();
    BridgeService.invalidateSession();
    await detachAutoSave();
    if (!isCurrentSession(epoch)) return;
    isLoggedIn.value = false;
    await BridgeService.revokeSession();
    if (!isCurrentSession(epoch)) return;
    BridgeService.clearAuth();
    serverHost.value = account.host;
    serverPort.value = account.port;
    username.value = account.username;
    _currentAccount = account;
    final outcome = await signInStoredAccount(account, epoch: epoch);
    if (outcome != StoredSignInOutcome.success) return;
    if (!isCurrentSession(epoch)) return;
    activeAccount.value = _accountMarker(account);
    saveChanged('active_account', activeAccount.value);
    await loadFromBackend();
    if (!isCurrentSession(epoch)) return;
    await attachAutoSave();
    BridgeService.isOnline.value = false;
    BridgeService.serverVersion.value = null;
    SystemService().refreshVersions();
    BridgeService.restartPolling();
  }

  static Future<void> switchToLocal() async {
    if (kIsWeb) return;
    final epoch = beginSessionTransition();
    BridgeService.invalidateSession();
    await detachAutoSave();
    if (!isCurrentSession(epoch)) return;
    await BridgeService.revokeSession();
    if (!isCurrentSession(epoch)) return;
    BridgeService.clearAuth();
    BridgeService.clearRemoteApiKey();
    isLoggedIn.value = false;
    _currentAccount = null;
    final result = await BridgeService.initConfig();
    if (result.settings != null) {
      await _applyFromJson(result.settings!);
    } else {
      await applyDefaultSettings();
    }
    activeAccount.value = '';
    saveChanged('active_account', '');
    await flushPendingSaves();
    await attachAutoSave();
    BridgeService.isOnline.value = false;
    BridgeService.serverVersion.value = null;
    SystemService().refreshVersions();
    BridgeService.restartPolling();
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

  void suspend() => _suspendDepth++;

  void resume() {
    if (_suspendDepth == 0) return;
    _suspendDepth--;
    if (_suspendDepth == 0) notifyListeners();
  }
}
