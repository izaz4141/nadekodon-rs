import 'package:flutter/foundation.dart';
import 'package:nadeko_ui/nadeko_ui.dart' as nadeko;

import 'package:nadekodon/utils/notification_service.dart';
import 'package:nadekodon/utils/single_instance.dart';
import 'package:nadekodon/utils/window_service.dart';

void _showWindow() => WindowService.instance.focusWindow();

final nadeko.TrayService _tray = nadeko.TrayService(
  config: nadeko.TrayConfig(
    appId: 'id.glicole.nadekodon',
    tooltip: 'Nadeko~don',
    iconWindows: 'assets/icons/nadeko-don.ico',
    iconOther: 'assets/icons/nadeko-don-32.png',
    actions: [
      nadeko.TrayAction(id: 'show', label: 'Show', onSelected: _showWindow),
      nadeko.TrayAction(id: 'exit', label: 'Close', onSelected: closeApp),
    ],
    onIconClicked: _showWindow,
  ),
);

Future<void> initTray() => _tray.init();

Future<void> removeTray() => _tray.dispose();

Future<void> cleanupIntegrations() async {
  if (kIsWeb) return;
  await SingleInstance.dispose();
  NotificationService().stopListening();
  await removeTray();
}

Future<void> closeApp() async {
  if (kIsWeb) return;
  await cleanupIntegrations();
  WindowService.instance.forceClose();
}
