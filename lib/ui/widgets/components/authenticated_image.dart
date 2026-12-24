import 'dart:typed_data';

import 'package:material_ui/material_ui.dart';

import 'package:nadekodon/models/image_bytes_cache.dart';

class AuthenticatedImage extends StatefulWidget {
  const AuthenticatedImage({
    super.key,
    required this.url,
    this.fit = BoxFit.contain,
    this.placeholder = const SizedBox.shrink(),
    this.errorBuilder,
  });

  final String url;
  final BoxFit fit;
  final Widget placeholder;
  final WidgetBuilder? errorBuilder;

  @override
  State<AuthenticatedImage> createState() => _AuthenticatedImageState();
}

class _AuthenticatedImageState extends State<AuthenticatedImage> {
  Uint8List? _bytes;
  bool _loaded = false;
  int _generation = 0;

  @override
  void initState() {
    super.initState();
    _load();
  }

  @override
  void didUpdateWidget(AuthenticatedImage oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (oldWidget.url != widget.url) {
      _load();
    }
  }

  Future<void> _load() async {
    final generation = ++_generation;
    final cached = ImageBytesCache.instance.peek(widget.url);
    if (cached != null) {
      _bytes = cached;
      _loaded = true;
      return;
    }
    _bytes = null;
    _loaded = false;
    final bytes = await ImageBytesCache.instance.fetch(widget.url);
    if (!mounted || generation != _generation) return;
    setState(() {
      _bytes = bytes;
      _loaded = true;
    });
  }

  Widget _buildError(BuildContext context) =>
      widget.errorBuilder?.call(context) ??
      const Icon(Icons.broken_image, color: Colors.grey);

  @override
  Widget build(BuildContext context) {
    final bytes = _bytes;
    if (bytes != null) {
      return Image.memory(
        bytes,
        fit: widget.fit,
        gaplessPlayback: true,
        errorBuilder: (context, error, stackTrace) => _buildError(context),
      );
    }
    if (!_loaded) {
      return widget.placeholder;
    }
    return _buildError(context);
  }
}
