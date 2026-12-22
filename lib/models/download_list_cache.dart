import 'dart:math' as math;

/// Loading state of one chunk of the download list.
enum DownloadChunkState { idle, loading, error }

/// Sparse, chunked cache over the server's ordered download list.
///
/// Rows are stored by id while [order] maps absolute indexes to ids, so a
/// server-side reorder (a download moving between tabs, an insert or a delete)
/// never misplaces cached rows. Chunks are only a unit of fetching: a chunk is
/// complete once every id it covers has row data.
class DownloadListCache<T> {
  DownloadListCache({
    required this.idOf,
    this.chunkSize = defaultChunkSize,
    this.maxCachedChunks = defaultMaxCachedChunks,
  }) : assert(chunkSize > 0),
       assert(maxCachedChunks > 0);

  static const int defaultChunkSize = 50;
  static const int defaultMaxCachedChunks = 32;

  final String Function(T) idOf;
  final int chunkSize;
  final int maxCachedChunks;

  String? _revision;
  bool _stale = false;
  List<String> _order = [];
  final Map<String, T> _rows = {};
  final Map<int, DownloadChunkState> _states = {};

  /// Fingerprint of the ordered id sequence this cache was built from.
  String? get revision => _revision;

  /// True when the last frame could not be matched against [order], so the
  /// cache needs a frame that carries the ordered id list.
  bool get stale => _stale;

  int get totalCount => _order.length;

  int get chunkCount => (totalCount + chunkSize - 1) ~/ chunkSize;

  int chunkOfIndex(int index) => index ~/ chunkSize;

  T? itemAt(int index) {
    if (index < 0 || index >= _order.length) return null;
    final id = _order[index];
    if (id.isEmpty) return null;
    return _rows[id];
  }

  T? itemById(String id) => _rows[id];

  Iterable<T> get cachedItems sync* {
    for (final id in _order) {
      final row = _rows[id];
      if (row != null) yield row;
    }
  }

  DownloadChunkState chunkState(int chunk) =>
      _states[chunk] ?? DownloadChunkState.idle;

  bool isChunkComplete(int chunk) {
    if (chunk < 0 || chunk >= chunkCount) return true;
    final start = chunk * chunkSize;
    final end = math.min(start + chunkSize, totalCount);
    for (var index = start; index < end; index++) {
      final id = _order[index];
      if (id.isEmpty || !_rows.containsKey(id)) return false;
    }
    return true;
  }

  /// Chunks inside `[firstIndex, lastIndex]` that still need a request.
  List<int> chunksToLoad(int firstIndex, int lastIndex, {int prefetch = 0}) {
    if (totalCount == 0) return const [];
    final first = math.max(0, firstIndex);
    final last = math.min(totalCount - 1, lastIndex);
    if (first > last) return const [];

    final firstChunk = math.max(0, chunkOfIndex(first) - prefetch);
    final lastChunk = math.min(chunkCount - 1, chunkOfIndex(last) + prefetch);
    final chunks = <int>[];
    for (var chunk = firstChunk; chunk <= lastChunk; chunk++) {
      if (isChunkComplete(chunk)) continue;
      if (chunkState(chunk) == DownloadChunkState.loading) continue;
      chunks.add(chunk);
    }
    return chunks;
  }

  void markLoading(int chunk) {
    _states[chunk] = DownloadChunkState.loading;
  }

  void markError(int chunk) {
    _states[chunk] = DownloadChunkState.error;
  }

  /// Merges a server window into the cache.
  ///
  /// [ids] carries the full ordered id list and is only sent by the server when
  /// the order changed. Without it rows are merged at their absolute index.
  void applyWindow({
    required String? revision,
    required int startIndex,
    required int totalCount,
    required List<String>? ids,
    required List<T> rows,
  }) {
    final nextRevision = (revision == null || revision.isEmpty)
        ? null
        : revision;

    if (ids != null && nextRevision != null) {
      _order = List<String>.of(ids);
      _revision = nextRevision;
      _stale = false;
      _retain(ids);
    } else if (nextRevision == null) {
      // Server without revisions: fall back to index addressing.
      _revision = null;
      if (totalCount != _order.length) {
        _order = List<String>.filled(totalCount, '');
        _rows.clear();
        _states.clear();
      }
    } else {
      if (_revision != nextRevision || totalCount != _order.length) {
        _stale = true;
      }
      _revision = nextRevision;
    }

    for (var offset = 0; offset < rows.length; offset++) {
      final index = startIndex + offset;
      if (index < 0 || index >= _order.length) continue;
      final row = rows[offset];
      final id = idOf(row);
      final expected = _order[index];
      if (expected.isEmpty) {
        _order[index] = id;
      } else if (expected != id) {
        // The cached order disagrees with the server window.
        _stale = true;
        _rows[id] = row;
        continue;
      }
      _rows[id] = row;
    }

    if (rows.isNotEmpty) {
      final firstChunk = chunkOfIndex(startIndex);
      final lastChunk = chunkOfIndex(
        math.min(startIndex + rows.length - 1, totalCount - 1),
      );
      for (var chunk = firstChunk; chunk <= lastChunk; chunk++) {
        if (isChunkComplete(chunk)) _states.remove(chunk);
      }
    }
  }

  /// Drops row data for chunks far away from [centerChunk].
  void prune({required int centerChunk}) {
    final keep = maxCachedChunks ~/ 2;
    final low = centerChunk - keep;
    final high = centerChunk + keep;
    final evicted = <String>[];
    for (var index = 0; index < _order.length; index++) {
      final chunk = index ~/ chunkSize;
      if (chunk >= low && chunk <= high) continue;
      final id = _order[index];
      if (id.isNotEmpty) evicted.add(id);
    }
    for (final id in evicted) {
      _rows.remove(id);
    }
  }

  void clear() {
    _revision = null;
    _stale = false;
    _order = [];
    _rows.clear();
    _states.clear();
  }

  void _retain(List<String> ids) {
    final keep = ids.toSet();
    _rows.removeWhere((id, _) => !keep.contains(id));
  }
}
