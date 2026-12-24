import 'dart:collection';
import 'dart:typed_data';

import 'package:nadekodon/utils/bridge_service.dart';

class ImageBytesCache {
  static final ImageBytesCache instance = ImageBytesCache._();
  ImageBytesCache._();

  static const int _maxEntries = 256;
  final LinkedHashMap<String, Uint8List> _cache =
      LinkedHashMap<String, Uint8List>();
  final Map<String, Future<Uint8List?>> _inflight = {};

  Uint8List? peek(String url) {
    final cached = _cache.remove(url);
    if (cached == null) return null;
    _cache[url] = cached;
    return cached;
  }

  Future<Uint8List?> fetch(String url) {
    final cached = peek(url);
    if (cached != null) return Future.value(cached);
    final pending = _inflight[url];
    if (pending != null) return pending;
    final future = _load(url);
    _inflight[url] = future;
    future.whenComplete(() {
      if (identical(_inflight[url], future)) _inflight.remove(url);
    });
    return future;
  }

  Future<Uint8List?> _load(String url) async {
    final bytes = await BridgeService.fetchImage(url);
    if (bytes == null) return null;
    _cache.remove(url);
    _cache[url] = bytes;
    while (_cache.length > _maxEntries) {
      _cache.remove(_cache.keys.first);
    }
    return bytes;
  }

  void clear() {
    _cache.clear();
    _inflight.clear();
  }
}
