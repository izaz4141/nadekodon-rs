import 'package:flutter_test/flutter_test.dart';

import 'package:nadekodon/utils/settings.dart';

void main() {
  TestWidgetsFlutterBinding.ensureInitialized();

  test('settings defaults come from the schema asset', () async {
    await SettingsManager.loadDefaults();

    expect(SettingsManager.defaultFor('download_threads'), 8);
    expect(SettingsManager.defaultFor('retreat_to_tray'), isTrue);
    expect(SettingsManager.defaultFor('server_port'), 8080);
    expect(SettingsManager.defaultFor('seeding_ratio'), 1.0);
    expect(SettingsManager.defaultFor('missing_key'), isNull);
  });
}
