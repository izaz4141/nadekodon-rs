import 'package:flutter/services.dart';
import 'package:material_ui/material_ui.dart';
import 'package:nadeko_ui/nadeko_ui.dart'
    show
        AppSnackBar,
        AppTheme,
        ListTextField,
        SectionHeader,
        SnackType,
        SpinBox;

import 'package:nadekodon/utils/settings.dart';
import 'package:nadekodon/ui/widgets/dialog/verify_password_dialog.dart';
import 'package:nadekodon/utils/bridge_service.dart';

class SettingsSec extends StatefulWidget {
  const SettingsSec({super.key});

  @override
  State<SettingsSec> createState() => _SettingsSecState();
}

class _SettingsSecState extends State<SettingsSec> {
  bool _isLocked = true;
  bool _isSaving = false;
  bool _isObscuredApiKey = true;
  bool _loadingApiKey = false;
  String _apiKey = '';

  final _localRequireLogin = ValueNotifier<bool>(
    SettingsManager.requireLogin.value,
  );
  final _localServerPort = ValueNotifier<int>(SettingsManager.serverPort.value);
  final _localUsername = ValueNotifier<String>(SettingsManager.username.value);
  final _localPassword = ValueNotifier<String>('');

  String _currentPassword = '';

  @override
  void initState() {
    super.initState();
    _loadApiKey();
  }

  @override
  void dispose() {
    _localRequireLogin.dispose();
    _localServerPort.dispose();
    _localUsername.dispose();
    _localPassword.dispose();
    super.dispose();
  }

  Future<void> _loadApiKey() async {
    if (_loadingApiKey) return;
    _loadingApiKey = true;
    final key = await BridgeService.getApiKey();
    if (!mounted) return;
    setState(() {
      _apiKey = key ?? '';
      _loadingApiKey = false;
    });
  }

  Future<void> _handleLockToggle() async {
    if (_isLocked) {
      final typedPassword = await showDialog<String>(
        context: context,
        builder: (context) => const VerifyPasswordDialog(),
      );
      if (typedPassword != null) {
        _currentPassword = typedPassword;
        _localRequireLogin.value = SettingsManager.requireLogin.value;
        _localServerPort.value = SettingsManager.serverPort.value;
        _localUsername.value = SettingsManager.username.value;
        _localPassword.value = '';
        setState(() {
          _isLocked = false;
        });
        await _loadApiKey();
      }
    } else {
      setState(() {
        _isLocked = true;
      });
      _currentPassword = '';
    }
  }

  Future<void> _saveChanges() async {
    setState(() {
      _isSaving = true;
    });

    final oldPort = SettingsManager.serverPort.value;
    final newPassword = _localPassword.value;
    final result = await BridgeService.updateCredentials(
      currentPassword: _currentPassword,
      newUsername: _localUsername.value,
      newPassword: newPassword.isEmpty ? null : newPassword,
      serverPort: _localServerPort.value,
    );

    if (!mounted) return;

    if (result.success) {
      SettingsManager.requireLogin.value = _localRequireLogin.value;
      SettingsManager.saveChanged('require_login', _localRequireLogin.value);
      await SettingsManager.reloadConfig();
      if (!mounted) return;

      setState(() {
        _isLocked = true;
        _isSaving = false;
        _localPassword.value = '';
      });
      _currentPassword = '';

      if (oldPort != _localServerPort.value) {
        await SettingsManager.restartServer();
      }

      if (!mounted) return;
      AppSnackBar.show(
        context,
        "Settings saved successfully",
        type: SnackType.success,
      );
    } else {
      setState(() {
        _isSaving = false;
      });
      AppSnackBar.show(
        context,
        result.error ?? "Failed to save settings",
        type: SnackType.error,
      );
    }
  }

  Future<void> _regenerateApiKey() async {
    final confirmed = await showDialog<bool>(
      context: context,
      builder: (ctx) => AlertDialog(
        title: const Text("Regenerate API Key?"),
        content: const Text(
          "Regenerating replaces the current API key. Other clients using "
          "the old key will need to update.",
        ),
        actions: [
          TextButton(
            onPressed: () => Navigator.pop(ctx, false),
            child: const Text("Cancel"),
          ),
          FilledButton(
            onPressed: () => Navigator.pop(ctx, true),
            child: const Text("Regenerate"),
          ),
        ],
      ),
    );
    if (confirmed != true || !mounted) return;

    setState(() {
      _isSaving = true;
    });
    final success = await SettingsManager.regenerateApiKey();
    if (!mounted) return;
    final key = success ? await BridgeService.getApiKey() : null;
    if (!mounted) return;
    setState(() {
      if (success) {
        _apiKey = key ?? '';
        _isObscuredApiKey = true;
      }
      _isSaving = false;
    });
    AppSnackBar.show(
      context,
      success ? "API Key regenerated" : "Failed to regenerate API Key",
      type: success ? SnackType.success : SnackType.error,
    );
  }

  @override
  Widget build(BuildContext context) {
    final textTheme = Theme.of(context).textTheme;
    final colors = Theme.of(context).colorScheme;
    final isEnabled = !_isLocked;

    return Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        SectionHeader(
          title: 'Security Settings',
          leading: IconButton(
            icon: Icon(
              _isLocked ? Icons.lock : Icons.lock_open,
              color: colors.onPrimaryContainer,
            ),
            iconSize: AppTheme.iconMD * AppTheme.iconScale(context),
            tooltip: _isLocked ? "Unlock settings" : "Lock settings",
            onPressed: _handleLockToggle,
          ),
          trailing: Row(
            mainAxisSize: MainAxisSize.min,
            children: [
              ValueListenableBuilder<bool>(
                valueListenable: BridgeService.isOnline,
                builder: (context, isOnline, _) {
                  return IconButton(
                    icon: Icon(
                      Icons.refresh,
                      color: isOnline
                          ? colors.onPrimaryContainer
                          : colors.error,
                    ),
                    iconSize: AppTheme.iconMD * AppTheme.iconScale(context),
                    tooltip: isOnline ? "Server Online" : "Server Offline",
                    onPressed: () {
                      SettingsManager.restartServer();
                      BridgeService.restartPolling();
                      AppSnackBar.show(context, "Server restarted");
                    },
                  );
                },
              ),
            ],
          ),
        ),
        ValueListenableBuilder<bool>(
          valueListenable: _localRequireLogin,
          builder: (context, value, _) {
            return ListTile(
              title: Text("Require Login", style: textTheme.bodyMedium),
              subtitle: Text(
                "Show login screen on startup",
                style: textTheme.bodySmall?.copyWith(
                  color: colors.onSurfaceVariant,
                ),
              ),
              trailing: Transform.scale(
                scale: AppTheme.iconScale(context),
                alignment: Alignment.centerRight,
                child: Switch(
                  value: value,
                  onChanged: isEnabled
                      ? (newValue) {
                          _localRequireLogin.value = newValue;
                        }
                      : null,
                ),
              ),
            );
          },
        ),
        SpinBox(
          title: "Server Port",
          subtitle: "Port to listen on",
          valueListenable: _localServerPort,
          min: 1024,
          max: 65535,
          enabled: isEnabled,
        ),
        AutofillGroup(
          child: Column(
            children: [
              ListTextField(
                title: "Username",
                subtitle: "API username",
                valueListenable: _localUsername,
                autofillHints: AutofillHints.newUsername,
                enabled: isEnabled,
              ),
              ListTextField(
                title: "Password",
                subtitle: "API password",
                valueListenable: _localPassword,
                isObscured: true,
                autofillHints: AutofillHints.newPassword,
                keyboardType: TextInputType.visiblePassword,
                enabled: isEnabled,
              ),
            ],
          ),
        ),
        _buildApiKeyDisplay(context, textTheme, colors, isEnabled),
        if (!_isLocked) _buildSaveButton(context, colors),
      ],
    );
  }

  Widget _buildApiKeyDisplay(
    BuildContext context,
    TextTheme textTheme,
    ColorScheme colors,
    bool isEnabled,
  ) {
    final apiKey = _apiKey;
    final display = apiKey.isEmpty
        ? (_loadingApiKey ? "Loading..." : "No API key available")
        : _isObscuredApiKey
        ? List.filled(apiKey.length, '•').join()
        : apiKey;
    return ListTile(
      title: Text("API Key", style: textTheme.bodyMedium),
      subtitle: Text(
        display,
        style: textTheme.bodySmall?.copyWith(
          color: colors.onSurfaceVariant,
          fontFamily: 'monospace',
        ),
      ),
      trailing: Row(
        mainAxisSize: MainAxisSize.min,
        children: [
          IconButton(
            icon: Icon(
              _isObscuredApiKey ? Icons.visibility : Icons.visibility_off,
            ),
            iconSize: AppTheme.iconMD * AppTheme.iconScale(context),
            tooltip: _isObscuredApiKey ? "Show API Key" : "Hide API Key",
            onPressed: apiKey.isEmpty
                ? null
                : () {
                    setState(() {
                      _isObscuredApiKey = !_isObscuredApiKey;
                    });
                  },
          ),
          IconButton(
            icon: const Icon(Icons.copy),
            iconSize: AppTheme.iconMD * AppTheme.iconScale(context),
            tooltip: "Copy API Key",
            onPressed: apiKey.isEmpty
                ? null
                : () async {
                    await Clipboard.setData(ClipboardData(text: apiKey));
                    if (!context.mounted) return;
                    AppSnackBar.show(
                      context,
                      "API key copied",
                      type: SnackType.success,
                    );
                  },
          ),
          IconButton(
            icon: const Icon(Icons.refresh),
            iconSize: AppTheme.iconMD * AppTheme.iconScale(context),
            tooltip: "Regenerate API Key",
            onPressed: isEnabled && !_isSaving ? _regenerateApiKey : null,
          ),
        ],
      ),
    );
  }

  Widget _buildSaveButton(BuildContext context, ColorScheme colors) {
    final textTheme = Theme.of(context).textTheme;
    return Padding(
      padding: EdgeInsets.all(AppTheme.spaceMD * AppTheme.spaceScale(context)),
      child: SizedBox(
        width: double.infinity,
        height: 2 * AppTheme.textMD * AppTheme.textScale(context),
        child: FilledButton.icon(
          onPressed: _isSaving ? null : _saveChanges,
          icon: _isSaving
              ? SizedBox(
                  width: 20,
                  height: 20,
                  child: CircularProgressIndicator(
                    strokeWidth: 2,
                    color: colors.onPrimary,
                  ),
                )
              : Icon(
                  Icons.save,
                  size: AppTheme.iconMD * AppTheme.iconScale(context),
                ),
          label: Text(
            _isSaving ? "Saving..." : "Save Changes",
            style: textTheme.bodyMedium,
          ),
        ),
      ),
    );
  }
}
