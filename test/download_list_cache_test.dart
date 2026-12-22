import 'package:flutter_test/flutter_test.dart';

import 'package:nadekodon/models/download_list_cache.dart';

void main() {
  DownloadListCache<String> cache({int chunkSize = 5, int maxChunks = 4}) {
    return DownloadListCache<String>(
      idOf: (row) => row,
      chunkSize: chunkSize,
      maxCachedChunks: maxChunks,
    );
  }

  List<String> ids(int count, {int start = 0}) =>
      List.generate(count, (i) => 'id${start + i}');

  test('merges rows by absolute index', () {
    final list = cache();
    list.applyWindow(
      revision: 'r1',
      startIndex: 0,
      totalCount: 10,
      ids: ids(10),
      rows: ids(5),
    );

    expect(list.totalCount, 10);
    expect(list.itemAt(0), 'id0');
    expect(list.itemAt(4), 'id4');
    expect(list.itemAt(5), isNull);
    expect(list.isChunkComplete(0), isTrue);
    expect(list.isChunkComplete(1), isFalse);
    expect(list.chunksToLoad(0, 9), [1]);
  });

  test('keeps rows when the order shifts', () {
    final list = cache();
    list.applyWindow(
      revision: 'r1',
      startIndex: 0,
      totalCount: 4,
      ids: ids(4),
      rows: ids(4),
    );

    // "id0" disappears: everything after it shifts up by one index.
    list.applyWindow(
      revision: 'r2',
      startIndex: 0,
      totalCount: 3,
      ids: ['id1', 'id2', 'id3'],
      rows: const [],
    );

    expect(list.totalCount, 3);
    expect(list.itemAt(0), 'id1');
    expect(list.itemAt(2), 'id3');
    expect(list.isChunkComplete(0), isTrue);
    expect(list.stale, isFalse);
  });

  test('marks itself stale when the revision changes without ids', () {
    final list = cache();
    list.applyWindow(
      revision: 'r1',
      startIndex: 0,
      totalCount: 3,
      ids: ids(3),
      rows: ids(3),
    );

    list.applyWindow(
      revision: 'r2',
      startIndex: 0,
      totalCount: 3,
      ids: null,
      rows: const [],
    );

    expect(list.stale, isTrue);
  });

  test('drops rows that no longer exist after an order update', () {
    final list = cache();
    list.applyWindow(
      revision: 'r1',
      startIndex: 0,
      totalCount: 3,
      ids: ids(3),
      rows: ids(3),
    );

    list.applyWindow(
      revision: 'r2',
      startIndex: 0,
      totalCount: 1,
      ids: ['id2'],
      rows: const [],
    );

    expect(list.itemAt(0), 'id2');
    expect(list.itemById('id0'), isNull);
    expect(list.cachedItems, ['id2']);
  });

  test('ignores a window past the end of the order', () {
    final list = cache();
    list.applyWindow(
      revision: 'r1',
      startIndex: 0,
      totalCount: 3,
      ids: ids(3),
      rows: ids(3),
    );

    list.applyWindow(
      revision: 'r1',
      startIndex: 10,
      totalCount: 3,
      ids: null,
      rows: ids(2, start: 10),
    );

    expect(list.totalCount, 3);
    expect(list.itemAt(0), 'id0');
    expect(list.itemById('id10'), isNull);
  });

  test('prunes rows far away from the viewport', () {
    final list = cache(chunkSize: 5, maxChunks: 2);
    list.applyWindow(
      revision: 'r1',
      startIndex: 0,
      totalCount: 20,
      ids: ids(20),
      rows: ids(20),
    );

    list.prune(centerChunk: 3);

    expect(list.itemAt(0), isNull);
    expect(list.itemAt(5), isNull);
    expect(list.itemAt(15), 'id15');
    expect(list.itemAt(19), 'id19');
  });

  test('falls back to index addressing without a revision', () {
    final list = cache();
    list.applyWindow(
      revision: null,
      startIndex: 0,
      totalCount: 5,
      ids: null,
      rows: ids(2),
    );

    expect(list.revision, isNull);
    expect(list.totalCount, 5);
    expect(list.itemAt(0), 'id0');
    expect(list.itemAt(1), 'id1');
    expect(list.itemAt(2), isNull);

    list.applyWindow(
      revision: null,
      startIndex: 0,
      totalCount: 2,
      ids: null,
      rows: ids(2),
    );

    expect(list.totalCount, 2);
  });

  test('dedupes in-flight chunks', () {
    final list = cache();
    list.applyWindow(
      revision: 'r1',
      startIndex: 0,
      totalCount: 10,
      ids: ids(10),
      rows: const [],
    );

    expect(list.chunksToLoad(0, 9), [0, 1]);
    list.markLoading(0);
    expect(list.chunksToLoad(0, 9), [1]);

    list.applyWindow(
      revision: 'r1',
      startIndex: 0,
      totalCount: 10,
      ids: null,
      rows: ids(5),
    );
    expect(list.chunkState(0), DownloadChunkState.idle);
    expect(list.chunksToLoad(0, 9), [1]);
  });
}
