import 'package:flutter/foundation.dart';
import 'package:material_ui/material_ui.dart';
import 'package:nadeko_ui/nadeko_ui.dart'
    show AppTheme, ColorPickerDialog, ListChoice, ListSwitch, SectionHeader;

import 'package:nadekodon/utils/settings.dart';
import 'package:nadekodon/utils/platform_service.dart';

class SettingsUI extends StatelessWidget {
  const SettingsUI({super.key});

  @override
  Widget build(BuildContext context) {
    final colors = Theme.of(context).colorScheme;
    final textTheme = Theme.of(context).textTheme;

    return Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        SectionHeader(
          title: 'UI Settings',
          leading: Icon(
            Icons.palette_rounded,
            color: colors.onPrimaryContainer,
            size: AppTheme.iconMD * AppTheme.iconScale(context),
          ),
        ),
        ListChoice<ThemeMode>(
          title: "Theme Mode",
          subtitle: "Choose your theme mode",
          valueListenable: SettingsManager.themeMode,
          items: const [
            (ThemeMode.system, "System", Icons.settings_suggest_rounded),
            (ThemeMode.light, "Light", Icons.light_mode_rounded),
            (ThemeMode.dark, "Dark", Icons.dark_mode_rounded),
          ],
        ),
        ListSwitch(
          title: "Use Dynamic Color",
          subtitle: "Use system wallpaper colors",
          valueListenable: SettingsManager.useDynamicColor,
          defaultValue:
              SettingsManager.defaultFor('use_dynamic_color') as bool?,
        ),
        ValueListenableBuilder<bool>(
          valueListenable: SettingsManager.useDynamicColor,
          builder: (context, useDynamicColor, _) {
            if (useDynamicColor) return const SizedBox.shrink();
            return ValueListenableBuilder<int>(
              valueListenable: SettingsManager.customColor,
              builder: (context, customColorValue, _) {
                final color = Color(customColorValue);
                return ListTile(
                  title: Text("Custom Color", style: textTheme.bodyMedium),
                  subtitle: Text(
                    "Custom color for the app",
                    style: textTheme.bodySmall?.copyWith(
                      color: colors.onSurfaceVariant,
                    ),
                  ),
                  trailing: Container(
                    width: AppTheme.spaceXXL * AppTheme.spaceScale(context),
                    height: AppTheme.spaceXXL * AppTheme.spaceScale(context),
                    decoration: BoxDecoration(
                      color: color,
                      shape: BoxShape.circle,
                      border: Border.all(
                        width: 2,
                        color: Theme.of(context).colorScheme.outline,
                      ),
                    ),
                  ),
                  onTap: () async {
                    final picked = await showDialog<Color>(
                      context: context,
                      builder: (context) => ColorPickerDialog(initial: color),
                    );
                    if (picked != null) {
                      SettingsManager.customColor.value = picked.toARGB32();
                    }
                  },
                );
              },
            );
          },
        ),
        if (!kIsWeb && PlatformService.isDesktop)
          ListSwitch(
            title: "Close to system tray",
            subtitle:
                "Minimize to system tray instead of exiting the application",
            valueListenable: SettingsManager.retreatToTray,
            defaultValue:
                SettingsManager.defaultFor('retreat_to_tray') as bool?,
          ),
      ],
    );
  }
}
