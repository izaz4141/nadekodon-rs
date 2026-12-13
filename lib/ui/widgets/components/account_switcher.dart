import 'package:material_ui/material_ui.dart';
import 'package:nadeko_ui/nadeko_ui.dart' as nadeko;

import 'package:nadekodon/utils/settings.dart';
import 'package:nadekodon/ui/widgets/dialog/account_manager_dialog.dart';

class AccountSwitcher extends StatelessWidget {
  final VoidCallback? onAccountSwitch;

  const AccountSwitcher({super.key, this.onAccountSwitch});

  @override
  Widget build(BuildContext context) {
    return ValueListenableBuilder<String>(
      valueListenable: SettingsManager.serverHost,
      builder: (context, host, _) => nadeko.AccountSwitcher(
        username: SettingsManager.username.value,
        host: host,
        onTap: () => _showAccountManager(context),
        onSwitch: onAccountSwitch,
      ),
    );
  }

  void _showAccountManager(BuildContext context) {
    showDialog(
      context: context,
      builder: (ctx) => const AccountManagerDialog(),
    );
  }
}
