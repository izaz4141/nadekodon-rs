import 'package:nadeko_ui/nadeko_ui.dart' as nadeko;

import 'package:nadekodon/utils/io_service.dart';

class SingleInstance {
  static nadeko.SingleInstance? _instance;

  /// Initializes the single instance mechanism.
  ///
  /// If another instance is already running, the relevant command is forwarded
  /// to it and this process exits. Otherwise this process becomes the main
  /// instance and starts listening for commands.
  ///
  /// [onFocus] runs when a focus signal arrives with no target to open.
  /// [onOpen] runs when another instance hands over something to open.
  ///
  /// [startupTarget] is what this process was launched with, or `null`. Only
  /// meaningful on the main instance, since a second instance exits before
  /// reaching the caller.
  static Future<void> init({
    required Future<void> Function() onFocus,
    required Future<void> Function(String target) onOpen,
    String? startupTarget,
  }) async {
    final io = IOServiceFactory.create();
    final instance = nadeko.SingleInstance(
      io: io,
      lockPath: () async => '${await io.getConfigDir()}/.instance_lock',
    );
    _instance = instance;

    await instance.init(() => onFocus(), (targets) {
      if (targets.isNotEmpty) onOpen(targets.first);
    }, startupTargets: startupTarget == null ? const [] : [startupTarget]);
  }

  static Future<void> dispose() async {
    await _instance?.dispose();
    _instance = null;
  }
}
