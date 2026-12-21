import 'dart:async';

import 'package:flutter/foundation.dart';
import 'package:material_ui/material_ui.dart';
import 'package:flutter/services.dart';
import 'package:nadeko_ui/nadeko_ui.dart'
    show LogLevel, LogService, getDeviceId, log, logLevelFromString;
import 'package:nadekodon/src/bindings/bindings.dart';
import 'package:nadekodon/ui/app.dart';
import 'package:nadekodon/utils/app_lifecycle.dart';
import 'package:nadekodon/utils/bridge_service.dart';
import 'package:nadekodon/utils/cli_args.dart';
import 'package:nadekodon/utils/file_association_service.dart';
import 'package:nadekodon/utils/io_service.dart';
import 'package:nadekodon/utils/notification_service.dart';
import 'package:nadekodon/utils/platform_service.dart';
import 'package:nadekodon/utils/settings.dart';
import 'package:nadekodon/utils/single_instance.dart';
import 'package:nadekodon/utils/system_service.dart';
import 'package:nadekodon/utils/updater.dart';
import 'package:nadekodon/utils/window_service.dart';
import 'package:rinf/rinf.dart';

Future<void> main(List<String> args) async {
  runZonedGuarded(
    () async {
      WidgetsFlutterBinding.ensureInitialized();

      LicenseRegistry.addLicense(() async* {
        final licenseText = await rootBundle.loadString(
          'assets/licenses/AGPLv3-LICENSE',
        );
        yield LicenseEntryWithLineBreaks(['Nadeko~don'], licenseText);
      });

      String? startupTarget;

      if (!kIsWeb) {
        await LogService.init(io: IOServiceFactory.create());
        await initializeRust(assignRustSignal);
        _initRustSignalLogger();

        final io = IOServiceFactory.create();
        final action = await parseCliArgs(args, io);
        await action.run();

        if (action is OpenTarget) startupTarget = action.target;
      }

      if (PlatformService.isDesktop) {
        await SingleInstance.init(
          onFocus: () async {
            WindowService.instance.focusWindow();
          },
          onOpen: (target) async {
            OpenTargetService.instance.deliver(target);
          },
          startupTarget: startupTarget,
        );
        OpenTargetService.instance.setStartupTarget(startupTarget);
      }

      if (!kIsWeb) {
        final io = IOServiceFactory.create();
        final configDir = await io.getConfigDir();
        final deviceId = await getDeviceId();
        if (!await BridgeService.setNadekoHome(configDir, deviceId)) {
          log(
            'Failed to initialize Nadeko home at $configDir',
            level: LogLevel.error,
          );
          io.exit(1);
          return;
        }
        if (!await BridgeService.initDatabase()) {
          log('Failed to initialize the database', level: LogLevel.error);
          io.exit(1);
          return;
        }
      }

      await BridgeService.init();
      await SettingsManager.init();
      await SystemService().init();

      if (!kIsWeb) {
        await cleanupOldFiles();
        await _registerFileAssociation();
        NotificationService().startListening();
        BridgeService.startServer(port: SettingsManager.serverPort.value);
      }

      if (PlatformService.isDesktop) {
        await WindowService.instance.initWindow(
          onReady: () async {
            WindowService.instance.focusWindow();
          },
        );

        if (SettingsManager.retreatToTray.value) {
          await initTray();
        }

        SettingsManager.retreatToTray.addListener(() async {
          if (SettingsManager.retreatToTray.value) {
            await initTray();
          } else {
            await removeTray();
          }
        });
      }

      runApp(const NadekoDon());
    },
    (error, stack) {
      log('Error: $error', level: LogLevel.error);
      log('Stack: $stack', level: LogLevel.error);
    },
    zoneSpecification: ZoneSpecification(
      print: (Zone self, ZoneDelegate parent, Zone zone, String line) {
        LogService.recordLog(line);
        parent.print(zone, line);
      },
    ),
  );
}

Future<void> _registerFileAssociation() async {
  if (!PlatformService.isWindows) return;
  try {
    final service = FileAssociationServiceFactory.create();
    if (service.isRegistered()) return;
    await service.register();
  } catch (e) {
    log('Could not register the file association: $e', level: LogLevel.error);
  }
}

void _initRustSignalLogger() {
  BridgeService.rustLogMessages.listen((message) {
    log(message.message, level: logLevelFromString(message.level));
  });
}
