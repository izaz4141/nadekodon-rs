import 'package:material_ui/material_ui.dart';
import 'package:nadeko_ui/nadeko_ui.dart' show AppTheme;

import 'package:nadekodon/ui/widgets/view/settings_dm.dart';
import 'package:nadekodon/ui/widgets/view/settings_misc.dart';
import 'package:nadekodon/ui/widgets/view/settings_ui.dart';
import 'package:nadekodon/ui/widgets/view/settings_sec.dart';
import 'package:nadekodon/ui/widgets/components/settings_actions_bar.dart';

class SettingsPage extends StatefulWidget {
  const SettingsPage({super.key});

  @override
  State<SettingsPage> createState() => _SettingsPageState();
}

class _SettingsPageState extends State<SettingsPage>
    with SingleTickerProviderStateMixin {
  late final TabController _tabController = TabController(
    length: 4,
    vsync: this,
  );

  static const List<Tab> _tabs = [
    Tab(text: 'Downloads'),
    Tab(text: 'Appearance'),
    Tab(text: 'Security'),
    Tab(text: 'Misc'),
  ];

  static const List<Widget> _tabViews = [
    _SettingsTab(child: SettingsDM()),
    _SettingsTab(child: SettingsUI()),
    _SettingsTab(child: SettingsSec()),
    _SettingsTab(child: SettingsMisc()),
  ];

  @override
  void dispose() {
    _tabController.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final colors = Theme.of(context).colorScheme;
    final textTheme = Theme.of(context).textTheme;
    final isDesktop = AppTheme.isDesktop(context);

    final tabBar = TabBar(
      isScrollable: true,
      controller: _tabController,
      labelStyle: textTheme.bodyMedium?.copyWith(color: colors.primary),
      unselectedLabelStyle: textTheme.bodyMedium,
      splashBorderRadius: BorderRadius.vertical(
        top: Radius.circular(AppTheme.radiusLG),
      ),
      tabs: _tabs,
    );

    return Scaffold(
      appBar: AppBar(
        toolbarHeight: isDesktop ? null : 0,
        title: isDesktop ? Text('Settings', style: textTheme.titleLarge) : null,
        bottom: tabBar,
      ),
      body: Stack(
        children: [
          TabBarView(controller: _tabController, children: _tabViews),
          SettingsActionsBar(colors: colors),
        ],
      ),
    );
  }
}

class _SettingsTab extends StatelessWidget {
  final Widget child;

  const _SettingsTab({required this.child});

  @override
  Widget build(BuildContext context) {
    return ListView(
      padding: EdgeInsets.only(
        top: AppTheme.spaceSM,
        bottom: 120 * AppTheme.heightScale(context),
      ),
      children: [child],
    );
  }
}
