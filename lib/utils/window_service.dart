import 'package:nadeko_ui/nadeko_ui.dart' as nadeko;

import 'package:nadekodon/utils/app_lifecycle.dart';
import 'package:nadekodon/utils/settings.dart';

export 'package:window_manager/window_manager.dart'
    show
        ListenerId,
        WindowEvent,
        WindowId,
        WindowMaximizedEvent,
        WindowRestoredEvent;

class WindowService extends nadeko.WindowService {
  WindowService._() : super(policy: const _NadekoWindowPolicy());

  static final WindowService instance = WindowService._();
}

class _NadekoWindowPolicy implements nadeko.WindowPolicy {
  const _NadekoWindowPolicy();

  @override
  bool get retreatToTray => SettingsManager.retreatToTray.value;

  @override
  Future<void> onCloseRequested() => closeApp();
}
