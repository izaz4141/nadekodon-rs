import 'package:material_ui/material_ui.dart';
import 'package:nadeko_ui/nadeko_ui.dart' as nadeko;

import 'package:nadekodon/utils/window_service.dart';

class WindowControls extends StatefulWidget {
  const WindowControls({super.key, this.windowId});

  final WindowId? windowId;

  @override
  State<WindowControls> createState() => _WindowControlsState();
}

class _WindowControlsState extends State<WindowControls> {
  ListenerId? _listenerId;
  WindowId? _subscribedWindowId;
  bool _isMaximized = false;

  @override
  void initState() {
    super.initState();
    _subscribe();
  }

  @override
  void didUpdateWidget(covariant WindowControls oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (oldWidget.windowId != widget.windowId) {
      _unsubscribe();
      _subscribe();
    }
  }

  @override
  void dispose() {
    _unsubscribe();
    super.dispose();
  }

  void _subscribe() {
    final service = WindowService.instance;
    _subscribedWindowId = widget.windowId;
    _isMaximized = service.window(id: widget.windowId)?.isMaximized ?? false;
    _listenerId = service.addListener(_onWindowEvent, id: widget.windowId);
  }

  void _unsubscribe() {
    final listenerId = _listenerId;
    if (listenerId != null) {
      WindowService.instance.removeListener(
        listenerId,
        id: _subscribedWindowId,
      );
    }
    _listenerId = null;
    _subscribedWindowId = null;
  }

  void _onWindowEvent(WindowEvent event) {
    if (event is! WindowMaximizedEvent && event is! WindowRestoredEvent) {
      return;
    }

    final isMaximized =
        WindowService.instance.window(id: widget.windowId)?.isMaximized ??
        false;
    if (mounted && isMaximized != _isMaximized) {
      setState(() => _isMaximized = isMaximized);
    }
  }

  void _toggleMaximize() {
    final service = WindowService.instance;
    if (_isMaximized) {
      service.unmaximize(id: widget.windowId);
    } else {
      service.maximize(id: widget.windowId);
    }
  }

  @override
  Widget build(BuildContext context) {
    return nadeko.WindowControls(
      isMaximized: _isMaximized,
      onMinimize: () => WindowService.instance.minimize(id: widget.windowId),
      onToggleMaximize: _toggleMaximize,
      onClose: () => WindowService.instance.close(id: widget.windowId),
    );
  }
}
