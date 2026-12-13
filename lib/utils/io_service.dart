import 'package:nadeko_ui/nadeko_ui.dart' as nadeko;
import 'package:nadekodon/utils/platform_service.dart';

export 'package:nadeko_ui/nadeko_ui.dart'
    show IOService, PickFileResult, directoryPathFromUri;

class IOServiceFactory {
  static final nadeko.IOService _instance = nadeko.createIOService(
    picker: nadeko.createDefaultPickerIO(
      isRemote: () => PlatformService().isRemote,
    ),
    settingsPrefix: 'nadekodon.settings.',
  );

  static nadeko.IOService create() => _instance;
}
