import 'dart:async';

import 'package:material_ui/material_ui.dart';
import 'package:nadeko_ui/nadeko_ui.dart' show AppTheme;
import 'package:nadekodon/models/download_list_cache.dart';
import 'package:nadekodon/ui/widgets/components/download_card.dart';
import 'package:nadekodon/ui/widgets/components/web_context_menu.dart';
import 'package:nadekodon/ui/widgets/dialog/delete_download.dart';

import 'package:nadekodon/utils/helper.dart';
import 'package:nadekodon/utils/bridge_service.dart';
import 'package:nadekodon/utils/settings.dart';
import 'package:nadekodon/ui/widgets/dialog/add_download.dart';
import 'package:nadekodon/ui/widgets/dialog/download_context_menu.dart';

class DownloadPage extends StatefulWidget {
  const DownloadPage({super.key});

  static const _chunkRetryDelay = Duration(seconds: 3);

  static const activeStatuses = {
    DownloadStatus.queued,
    DownloadStatus.running,
    DownloadStatus.seeding,
    DownloadStatus.stalledDL,
    DownloadStatus.stalledUP,
    DownloadStatus.paused,
  };

  static const completedStatuses = {
    DownloadStatus.completed,
    DownloadStatus.cancelled,
    DownloadStatus.failed,
  };

  @override
  State<DownloadPage> createState() => _DownloadPageState();
}

class _DownloadListState {
  _DownloadListState({required this.statuses, required this.tag});

  final Set<DownloadStatus> statuses;
  final int tag;

  final DownloadListCache<DownloadItem> cache = DownloadListCache<DownloadItem>(
    idOf: (item) => item.id,
  );
  final ScrollController scrollController = ScrollController();
  final Set<String> selectedIds = {};

  StreamSubscription<DownloadList>? streamSubscription;
  String? streamId;
  int? windowStartChunk;
  int? windowEndChunk;
  bool connecting = true;
  bool authBlocked = false;
  bool refreshingOrder = false;
  int generation = 0;
  final Map<int, DateTime> chunkRetryAt = {};
  Timer? rangeDebounce;
  Timer? retryTimer;

  bool get isSelectionMode => selectedIds.isNotEmpty;
}

class _DownloadPageState extends State<DownloadPage>
    with SingleTickerProviderStateMixin {
  late TabController _tabController;

  final _activeState = _DownloadListState(
    statuses: DownloadPage.activeStatuses,
    tag: 0,
  );
  final _completedState = _DownloadListState(
    statuses: DownloadPage.completedStatuses,
    tag: 1,
  );

  // Search and Sort State
  String _searchQuery = "";
  int _sortBy = 0; // 0: Date, 1: Name, 2: Size, 3: Speed
  bool _ascending = false;
  bool _isSearching = false;
  final TextEditingController _searchController = TextEditingController();

  @override
  void initState() {
    super.initState();
    _tabController = TabController(length: 2, vsync: this);

    _activeState.scrollController.addListener(_onActiveScroll);
    _completedState.scrollController.addListener(_onCompletedScroll);

    SettingsManager.authChanges.addListener(_onAuthChanged);

    // Start the long-lived list streams once the first frame is laid out.
    Future.delayed(Duration.zero, _startAllStreams);
  }

  @override
  void dispose() {
    SettingsManager.authChanges.removeListener(_onAuthChanged);
    _activeState.scrollController.removeListener(_onActiveScroll);
    _completedState.scrollController.removeListener(_onCompletedScroll);
    for (final state in [_activeState, _completedState]) {
      state.rangeDebounce?.cancel();
      state.retryTimer?.cancel();
      state.streamSubscription?.cancel();
    }
    _tabController.dispose();
    _activeState.scrollController.dispose();
    _completedState.scrollController.dispose();
    _searchController.dispose();
    super.dispose();
  }

  void _onDownloadListReceived(DownloadList message) {
    final tag = message.tag; // 0 for active, 1 for completed

    if (tag == null) return;
    if (tag != 0 && tag != 1) return;
    if (!mounted) return;

    final state = tag == 0 ? _activeState : _completedState;
    if (state.streamId != null && message.id != state.streamId) return;

    _mergeFrame(state, message);
    state.connecting = false;
    setState(() {});

    // The viewport may have moved while the frame was in flight.
    if (!_windowCoversVisible(state) &&
        !(state.rangeDebounce?.isActive ?? false)) {
      _scheduleRangeCheck(state);
    }
  }

  void _mergeFrame(_DownloadListState state, DownloadList message) {
    state.cache.applyWindow(
      revision: message.revision,
      startIndex: message.startIndex.toInt(),
      totalCount: message.totalCount.toInt(),
      ids: message.ids,
      rows: message.list.map(_toItem).toList(),
    );
    state.cache.prune(centerChunk: _visibleChunks(state).centerChunk);
    if (state.cache.stale) _refreshOrder(state);
  }

  DownloadItem _toItem(DownloadGlance glance) {
    return DownloadItem(
      id: glance.id,
      downloadType: glance.downloadType,
      name: glance.name,
      dest: glance.dest,
      downloaded: glance.downloaded.toInt(),
      total: glance.totalSize?.toInt(),
      status: parseDownloadStatus(glance.state),
      dspeed: glance.dspeed,
      uspeed: glance.uspeed,
      referer: glance.referer,
    );
  }

  /// Fetches a frame that carries the ordered id list, used when a merge could
  /// not be matched against the cached order.
  void _refreshOrder(_DownloadListState state) {
    if (state.refreshingOrder) return;
    state.refreshingOrder = true;
    final generation = state.generation;
    unawaited(() async {
      try {
        final list = await BridgeService.getDownloadList(
          offsetIndex: 0,
          before: 0,
          after: 0,
          statuses: _statusStrings(state.statuses),
          tag: state.tag,
          searchQuery: _searchQuery.isNotEmpty ? _searchQuery : null,
          sortBy: _sortBy,
          ascending: _ascending,
          categories: const [],
          revision: null,
        );
        if (!mounted || state.generation != generation || list == null) return;
        _mergeFrame(state, list);
        setState(() {});
      } finally {
        state.refreshingOrder = false;
      }
    }());
  }

  void _onActiveScroll() => _scheduleRangeCheck(_activeState);
  void _onCompletedScroll() => _scheduleRangeCheck(_completedState);

  void _scheduleRangeCheck(_DownloadListState state) {
    state.rangeDebounce?.cancel();
    state.rangeDebounce = Timer(const Duration(milliseconds: 150), () {
      if (!mounted) return;
      _ensureWindow(state);
    });
  }

  void _ensureWindow(_DownloadListState state) {
    if (!mounted || state.authBlocked) return;

    final desired = _desiredChunkWindow(state);
    if (_windowCoversVisible(state)) {
      _loadMissingChunks(state);
      return;
    }

    _startListStream(state, desired.first, desired.last);
    _loadMissingChunks(state);
  }

  bool _windowCoversVisible(_DownloadListState state) {
    final currentFirst = state.windowStartChunk;
    final currentLast = state.windowEndChunk;
    if (state.streamSubscription == null ||
        currentFirst == null ||
        currentLast == null) {
      return false;
    }
    final desired = _desiredChunkWindow(state);
    return desired.first >= currentFirst && desired.last <= currentLast;
  }

  void _loadMissingChunks(_DownloadListState state) {
    final visible = _visibleChunks(state);
    for (final chunk in state.cache.chunksToLoad(visible.first, visible.last)) {
      _requestChunk(state, chunk);
    }
  }

  void _requestChunk(_DownloadListState state, int chunk) {
    final cache = state.cache;
    if (cache.isChunkComplete(chunk) ||
        cache.chunkState(chunk) == DownloadChunkState.loading) {
      return;
    }
    final retryAt = state.chunkRetryAt[chunk];
    if (retryAt != null && DateTime.now().isBefore(retryAt)) return;
    // Chunks inside the subscribed window arrive with the stream.
    final windowFirst = state.windowStartChunk;
    final windowLast = state.windowEndChunk;
    if (state.streamSubscription != null &&
        windowFirst != null &&
        windowLast != null &&
        chunk >= windowFirst &&
        chunk <= windowLast) {
      return;
    }
    cache.markLoading(chunk);
    final generation = state.generation;
    final chunkSize = DownloadListCache.defaultChunkSize;
    unawaited(() async {
      final list = await BridgeService.getDownloadList(
        offsetIndex: chunk * chunkSize,
        before: 0,
        after: chunkSize - 1,
        statuses: _statusStrings(state.statuses),
        tag: state.tag,
        searchQuery: _searchQuery.isNotEmpty ? _searchQuery : null,
        sortBy: _sortBy,
        ascending: _ascending,
        categories: const [],
        revision: cache.revision,
      );
      if (!mounted || state.generation != generation) return;
      if (list == null) {
        cache.markError(chunk);
        state.chunkRetryAt[chunk] = DateTime.now().add(
          DownloadPage._chunkRetryDelay,
        );
        state.retryTimer ??= Timer(DownloadPage._chunkRetryDelay, () {
          state.retryTimer = null;
          if (!mounted) return;
          _loadMissingChunks(state);
        });
        return;
      }
      state.chunkRetryAt.remove(chunk);
      _mergeFrame(state, list);
      setState(() {});
    }());
  }

  void _onAuthChanged() {
    if (!mounted) return;
    _activeState.authBlocked = false;
    _completedState.authBlocked = false;
    _startAllStreams();
  }

  void _startAllStreams() {
    if (!mounted) return;
    _ensureWindow(_activeState);
    _ensureWindow(_completedState);
  }

  double _estimatedItemExtent() {
    final scale = AppTheme.spaceScale(context);
    final textHeight =
        (Theme.of(context).textTheme.bodyMedium?.fontSize ?? AppTheme.textMD) *
        1.4;
    return AppTheme.spaceXS * 2 * scale +
        AppTheme.spaceSM * 2 * scale +
        textHeight +
        AppTheme.spaceSM * 3 * scale +
        AppTheme.iconLG * AppTheme.iconScale(context);
  }

  ({int first, int last, int centerChunk}) _visibleChunks(
    _DownloadListState state,
  ) {
    final total = state.cache.totalCount;
    final position = state.scrollController.hasClients
        ? state.scrollController.position
        : null;
    final extent = _estimatedItemExtent();
    final offset = position?.pixels ?? 0.0;
    final viewport =
        position?.viewportDimension ?? MediaQuery.sizeOf(context).height;

    var first = (offset / extent).floor();
    var last = ((offset + viewport) / extent).ceil();
    if (total > 0) {
      first = first.clamp(0, total - 1);
      last = last.clamp(0, total - 1);
    } else {
      first = 0;
      last = 0;
    }

    const chunkSize = DownloadListCache.defaultChunkSize;
    final firstChunk = first ~/ chunkSize;
    final lastChunk = last ~/ chunkSize;
    return (
      first: first,
      last: last,
      centerChunk: (firstChunk + lastChunk) ~/ 2,
    );
  }

  ({int first, int last}) _desiredChunkWindow(_DownloadListState state) {
    const chunkSize = DownloadListCache.defaultChunkSize;
    const preloadChunks = 1;
    final chunkCount = state.cache.chunkCount;
    if (chunkCount == 0) return (first: 0, last: 0);

    final visible = _visibleChunks(state);
    final first = (visible.first ~/ chunkSize - preloadChunks).clamp(
      0,
      chunkCount - 1,
    );
    final last = (visible.last ~/ chunkSize + preloadChunks).clamp(
      0,
      chunkCount - 1,
    );
    return (first: first, last: last);
  }

  void _startListStream(
    _DownloadListState state,
    int firstChunk,
    int lastChunk,
  ) {
    if (!mounted) return;
    // Authorization failures wait for an auth change before reconnecting.
    if (state.authBlocked) return;

    state.streamSubscription?.cancel();
    state.streamSubscription = null;
    state.connecting = true;
    state.windowStartChunk = firstChunk;
    state.windowEndChunk = lastChunk;

    const chunkSize = DownloadListCache.defaultChunkSize;
    final streamId =
        '${DateTime.now().microsecondsSinceEpoch}-${state.tag}-$_sortBy-$_ascending';
    state.streamId = streamId;

    state.streamSubscription =
        BridgeService.streamDownloadList(
          id: streamId,
          offsetIndex: firstChunk * chunkSize,
          before: 0,
          after: (lastChunk - firstChunk + 1) * chunkSize - 1,
          statuses: _statusStrings(state.statuses),
          tag: state.tag,
          searchQuery: _searchQuery.isNotEmpty ? _searchQuery : null,
          sortBy: _sortBy,
          ascending: _ascending,
          categories: const [],
          interval: const Duration(milliseconds: 500),
          revision: state.cache.revision,
        ).listen(
          _onDownloadListReceived,
          onError: (Object error, StackTrace stackTrace) {
            if (!mounted || state.streamId != streamId) return;
            // Only authorization failures terminate the stream; block
            // reconnects until the credentials change.
            state.connecting = false;
            state.streamSubscription = null;
            state.authBlocked = true;
            debugPrint('Download list stream error: $error');
          },
          onDone: () {
            if (!mounted || state.streamId != streamId) return;
            state.streamSubscription = null;
            state.connecting = false;
          },
        );
  }

  List<String> _statusStrings(Set<DownloadStatus> statuses) {
    return statuses.map((s) {
      switch (s) {
        case DownloadStatus.queued:
          return "Queued";
        case DownloadStatus.running:
          return "Running";
        case DownloadStatus.seeding:
          return "Seeding";
        case DownloadStatus.stalledDL:
          return "StalledDL";
        case DownloadStatus.stalledUP:
          return "StalledUP";
        case DownloadStatus.paused:
          return "Paused";
        case DownloadStatus.completed:
          return "Completed";
        case DownloadStatus.cancelled:
          return "Cancelled";
        case DownloadStatus.failed:
          return "Error";
      }
    }).toList();
  }

  void _toggleSelection(_DownloadListState state, String id) {
    setState(() {
      if (state.selectedIds.contains(id)) {
        state.selectedIds.remove(id);
      } else {
        state.selectedIds.add(id);
      }
    });
  }

  void _toggleSelectAll(_DownloadListState state) {
    setState(() {
      final allIds = state.cache.cachedItems.map((e) => e.id).toSet();

      if (state.selectedIds.containsAll(allIds) && allIds.isNotEmpty) {
        state.selectedIds.clear();
      } else {
        state.selectedIds.addAll(allIds);
      }
    });
  }

  void _unselectAll(_DownloadListState state) {
    setState(() {
      state.selectedIds.clear();
    });
  }

  void _cancelSelected(_DownloadListState state) {
    final selectedItems = state.cache.cachedItems
        .where((item) => state.selectedIds.contains(item.id))
        .toList();

    if (selectedItems.isEmpty) return;

    for (final item in selectedItems) {
      if (DownloadPage.activeStatuses.contains(item.status)) {
        BridgeService.cancelDownload(item.id);
      }
    }
    _unselectAll(state);
  }

  Future<void> _deleteSelected(_DownloadListState state) async {
    final selectedItems = state.cache.cachedItems
        .where((item) => state.selectedIds.contains(item.id))
        .toList();

    if (selectedItems.isEmpty) return;

    await showDeleteDownloadsDialog(
      context,
      selectedItems,
      onDeleted: () => _unselectAll(state),
    );
  }

  String _getSortLabel(int sort) {
    switch (sort) {
      case 0:
        return "Date";
      case 1:
        return "Name";
      case 2:
        return "Size";
      case 3:
        return "Speed";
      default:
        return "Date";
    }
  }

  void _resetList() {
    setState(() {
      for (final state in [_activeState, _completedState]) {
        state.streamSubscription?.cancel();
        state.streamSubscription = null;
        state.streamId = null;
        state.windowStartChunk = null;
        state.windowEndChunk = null;
        state.connecting = false;
        state.rangeDebounce?.cancel();
        state.retryTimer?.cancel();
        state.retryTimer = null;
        state.chunkRetryAt.clear();
        state.generation++;
        state.cache.clear();
        state.selectedIds.clear();
      }
    });
    _startAllStreams();
  }

  @override
  Widget build(BuildContext context) {
    final colors = Theme.of(context).colorScheme;
    final textTheme = Theme.of(context).textTheme;
    final isDesktop = AppTheme.isDesktop(context);

    return Scaffold(
      appBar: AppBar(
        toolbarHeight: isDesktop ? null : 0,
        title: isDesktop
            ? Text("Downloads", style: textTheme.titleLarge)
            : null,
        bottom: TabBar(
          controller: _tabController,
          labelStyle: textTheme.bodyMedium?.copyWith(color: colors.primary),
          unselectedLabelStyle: textTheme.bodyMedium,
          splashBorderRadius: BorderRadius.vertical(
            top: Radius.circular(AppTheme.radiusLG),
          ),
          tabs: const [
            Tab(text: "Active"),
            Tab(text: "Completed"),
          ],
        ),
      ),
      body: Column(
        children: [
          // Filter Bar
          Padding(
            padding: EdgeInsets.fromLTRB(
              AppTheme.spaceMD * AppTheme.spaceScale(context),
              AppTheme.spaceMD * AppTheme.spaceScale(context),
              AppTheme.spaceMD * AppTheme.spaceScale(context),
              0,
            ),
            child: Row(
              children: [
                // Search
                if (_isSearching)
                  Expanded(
                    child: TextField(
                      controller: _searchController,
                      autofocus: true,
                      decoration: InputDecoration(
                        hintText: "Search downloads...",
                        prefixIcon: Icon(
                          Icons.search,
                          size: AppTheme.iconSM * AppTheme.iconScale(context),
                        ),
                        suffixIcon: IconButton(
                          icon: Icon(
                            Icons.close,
                            size: AppTheme.iconSM * AppTheme.iconScale(context),
                          ),
                          onPressed: () {
                            setState(() {
                              _isSearching = false;
                              _searchQuery = "";
                              _searchController.clear();
                              _resetList();
                            });
                          },
                        ),
                        border: OutlineInputBorder(
                          borderRadius: BorderRadius.circular(
                            AppTheme.radiusLG * AppTheme.radiusScale(context),
                          ),
                        ),
                        filled: true,
                        fillColor: colors.surfaceContainer,
                        isDense: true,
                        contentPadding: EdgeInsets.symmetric(
                          horizontal:
                              AppTheme.spaceMD * AppTheme.spaceScale(context),
                          vertical:
                              AppTheme.spaceXS * AppTheme.spaceScale(context),
                        ),
                      ),
                      style: textTheme.bodyMedium,
                      onChanged: (value) {
                        _searchQuery = value;
                        _resetList();
                      },
                    ),
                  )
                else ...[
                  ActionChip(
                    avatar: Icon(
                      Icons.search,
                      size: AppTheme.iconSM * AppTheme.iconScale(context),
                      color: colors.onSurfaceVariant,
                    ),
                    label: Text("Search", style: textTheme.bodyMedium),
                    onPressed: () {
                      setState(() {
                        _isSearching = true;
                      });
                    },
                    backgroundColor: colors.surfaceContainer,
                    side: BorderSide.none,
                    shape: RoundedRectangleBorder(
                      borderRadius: BorderRadius.circular(
                        AppTheme.radiusLG * AppTheme.radiusScale(context),
                      ),
                    ),
                    padding: EdgeInsets.symmetric(
                      horizontal:
                          AppTheme.spaceXS * AppTheme.spaceScale(context),
                      vertical: AppTheme.spaceXS * AppTheme.spaceScale(context),
                    ),
                  ),
                  SizedBox(
                    width: AppTheme.spaceSM * AppTheme.spaceScale(context),
                  ),
                  // Sort
                  Builder(
                    builder: (context) {
                      return ActionChip(
                        avatar: Icon(
                          _ascending
                              ? Icons.arrow_upward
                              : Icons.arrow_downward,
                          size: AppTheme.iconSM * AppTheme.iconScale(context),
                          color: colors.onSurfaceVariant,
                        ),
                        label: Text(
                          _getSortLabel(_sortBy),
                          style: textTheme.bodyMedium,
                        ),
                        onPressed: () {
                          final RenderBox button =
                              context.findRenderObject() as RenderBox;
                          final RenderBox overlay =
                              Overlay.of(context).context.findRenderObject()
                                  as RenderBox;
                          final RelativeRect position = RelativeRect.fromRect(
                            Rect.fromPoints(
                              button.localToGlobal(
                                Offset.zero,
                                ancestor: overlay,
                              ),
                              button.localToGlobal(
                                button.size.bottomRight(Offset.zero),
                                ancestor: overlay,
                              ),
                            ),
                            Offset.zero & overlay.size,
                          );

                          showMenu<int>(
                            context: context,
                            position: position,
                            color: colors.surfaceContainer,
                            shape: RoundedRectangleBorder(
                              borderRadius: BorderRadius.circular(
                                AppTheme.radiusMD *
                                    AppTheme.radiusScale(context),
                              ),
                            ),
                            items: [
                              PopupMenuItem(
                                value: 0,
                                child: Text(
                                  "Date",
                                  style: textTheme.bodyMedium,
                                ),
                              ),
                              PopupMenuItem(
                                value: 1,
                                child: Text(
                                  "Name",
                                  style: textTheme.bodyMedium,
                                ),
                              ),
                              PopupMenuItem(
                                value: 2,
                                child: Text(
                                  "Size",
                                  style: textTheme.bodyMedium,
                                ),
                              ),
                              PopupMenuItem(
                                value: 3,
                                child: Text(
                                  "Speed",
                                  style: textTheme.bodyMedium,
                                ),
                              ),
                            ],
                          ).then((value) {
                            if (value != null) {
                              if (_sortBy == value) {
                                setState(() {
                                  _ascending = !_ascending;
                                });
                              } else {
                                setState(() {
                                  _sortBy = value;
                                  // Preserve current direction when switching sort type
                                });
                              }
                              _resetList();
                            }
                          });
                        },
                        backgroundColor: colors.surfaceContainer,
                        side: BorderSide.none,
                        shape: RoundedRectangleBorder(
                          borderRadius: BorderRadius.circular(
                            AppTheme.radiusLG * AppTheme.radiusScale(context),
                          ),
                        ),
                        padding: EdgeInsets.symmetric(
                          horizontal:
                              AppTheme.spaceXS * AppTheme.spaceScale(context),
                          vertical:
                              AppTheme.spaceXS * AppTheme.spaceScale(context),
                        ),
                      );
                    },
                  ),
                ],
              ],
            ),
          ),
          Expanded(
            child: TabBarView(
              controller: _tabController,
              children: [
                _DownloadListTab(
                  state: _activeState,
                  emptyMessage: _searchQuery.isNotEmpty
                      ? "No results found"
                      : "No active downloads",
                  onItemMissing: (index) => _requestChunk(
                    _activeState,
                    _activeState.cache.chunkOfIndex(index),
                  ),
                  onToggleSelection: (id) => _toggleSelection(_activeState, id),
                  onToggleSelectAll: () => _toggleSelectAll(_activeState),
                  onCancelSelected: () => _cancelSelected(_activeState),
                  onDeleteSelected: () => _deleteSelected(_activeState),
                ),
                _DownloadListTab(
                  state: _completedState,
                  emptyMessage: _searchQuery.isNotEmpty
                      ? "No results found"
                      : "No completed downloads",
                  onItemMissing: (index) => _requestChunk(
                    _completedState,
                    _completedState.cache.chunkOfIndex(index),
                  ),
                  onToggleSelection: (id) =>
                      _toggleSelection(_completedState, id),
                  onToggleSelectAll: () => _toggleSelectAll(_completedState),
                  onCancelSelected: () => _cancelSelected(_completedState),
                  onDeleteSelected: () => _deleteSelected(_completedState),
                ),
              ],
            ),
          ),
        ],
      ),
      floatingActionButton:
          (_activeState.isSelectionMode || _completedState.isSelectionMode)
          ? null
          : Padding(
              padding: const EdgeInsets.all(AppTheme.spaceMD),
              child: FloatingActionButton(
                onPressed: () => showAddDownloadDialog(context),
                tooltip: 'Add download',
                child: const Icon(Icons.add),
              ),
            ),
      floatingActionButtonLocation: FloatingActionButtonLocation.endFloat,
    );
  }
}

class _DownloadListTab extends StatefulWidget {
  final _DownloadListState state;
  final String emptyMessage;
  final void Function(int index) onItemMissing;
  final Function(String) onToggleSelection;
  final VoidCallback onToggleSelectAll;
  final VoidCallback onCancelSelected;
  final VoidCallback onDeleteSelected;

  const _DownloadListTab({
    required this.state,
    required this.emptyMessage,
    required this.onItemMissing,
    required this.onToggleSelection,
    required this.onToggleSelectAll,
    required this.onCancelSelected,
    required this.onDeleteSelected,
  });

  @override
  State<_DownloadListTab> createState() => _DownloadListTabState();
}

class _DownloadListTabState extends State<_DownloadListTab>
    with AutomaticKeepAliveClientMixin {
  @override
  bool get wantKeepAlive => true;

  @override
  Widget build(BuildContext context) {
    super.build(context);
    final textTheme = Theme.of(context).textTheme;
    final colors = Theme.of(context).colorScheme;
    final state = widget.state;

    // Determine if all loaded items are selected
    final loadedItems = state.cache.cachedItems.toList();
    final allIds = loadedItems.map((e) => e.id).toSet();
    final isAllSelected =
        loadedItems.isNotEmpty && state.selectedIds.containsAll(allIds);

    return Stack(
      children: [
        if (state.connecting && state.cache.totalCount == 0)
          const Center(child: CircularProgressIndicator())
        else if (state.cache.totalCount == 0)
          Center(
            child: Column(
              mainAxisSize: MainAxisSize.min,
              children: [
                Icon(
                  Icons.file_download_off_rounded,
                  size: AppTheme.iconXXL * AppTheme.iconScale(context),
                  color: colors.outline,
                ),
                Text(
                  widget.emptyMessage,
                  style: textTheme.bodyMedium?.copyWith(color: colors.outline),
                ),
              ],
            ),
          )
        else
          ListView.builder(
            controller: state.scrollController,
            padding: const EdgeInsets.only(
              top: AppTheme.spaceSM,
              bottom: 100, // Add padding for floating menu
            ),
            itemCount: state.cache.totalCount,
            itemBuilder: (context, index) {
              final item = state.cache.itemAt(index);

              if (item == null) {
                // Placeholder for a chunk that has not arrived yet.
                widget.onItemMissing(index);
                return SizedBox(
                  height: 80,
                  child: Center(
                    child: SizedBox(
                      width: 20,
                      height: 20,
                      child: CircularProgressIndicator(strokeWidth: 2),
                    ),
                  ),
                );
              }

              final isSelected = state.selectedIds.contains(item.id);

              return DisableWebContextMenu(
                child: DownloadCard(
                  item: item,
                  isSelected: isSelected,
                  isSelectionMode: state.isSelectionMode,
                  onTap: () {
                    if (state.isSelectionMode) {
                      widget.onToggleSelection(item.id);
                    }
                  },
                  onLongPress: () {
                    widget.onToggleSelection(item.id);
                  },
                  onSecondaryTapDown: (details) {
                    showDownloadContextMenu(
                      context,
                      details.globalPosition,
                      item,
                      onDelete:
                          (state.isSelectionMode &&
                              state.selectedIds.contains(item.id))
                          ? widget.onDeleteSelected
                          : null,
                    );
                  },
                  onMenuPressed: (details) {
                    showDownloadContextMenu(
                      context,
                      details.globalPosition,
                      item,
                      onDelete:
                          (state.isSelectionMode &&
                              state.selectedIds.contains(item.id))
                          ? widget.onDeleteSelected
                          : null,
                    );
                  },
                  onPauseResume: () {
                    if (item.status == DownloadStatus.running ||
                        item.status == DownloadStatus.seeding ||
                        item.status == DownloadStatus.queued) {
                      BridgeService.pauseDownload(item.id);
                    } else {
                      BridgeService.resumeDownload(item.id);
                    }
                  },
                  onCancel: () {
                    if (DownloadPage.activeStatuses.contains(item.status)) {
                      BridgeService.cancelDownload(item.id);
                    }
                  },
                ),
              );
            },
          ),
        // Floating Selection Menu
        if (state.isSelectionMode)
          Positioned(
            bottom: AppTheme.spaceLG,
            left: AppTheme.spaceLG,
            right: AppTheme.spaceLG,
            child: Center(
              child: ConstrainedBox(
                constraints: const BoxConstraints(maxWidth: 600),
                child: Card(
                  elevation: 4,
                  shape: RoundedRectangleBorder(
                    borderRadius: BorderRadius.circular(AppTheme.radiusLG),
                  ),
                  color: colors.surfaceContainer,
                  child: Padding(
                    padding: const EdgeInsets.symmetric(
                      horizontal: AppTheme.spaceMD,
                      vertical: AppTheme.spaceXS,
                    ),
                    child: Row(
                      mainAxisSize: MainAxisSize.min,
                      children: [
                        TextButton.icon(
                          onPressed: widget.onCancelSelected,
                          icon: Icon(
                            Icons.stop,
                            size: AppTheme.iconMD * AppTheme.iconScale(context),
                          ),
                          label: Text("Stop", style: textTheme.bodyMedium),
                        ),
                        SizedBox(
                          height:
                              AppTheme.spaceLG * AppTheme.spaceScale(context),
                          child: VerticalDivider(color: colors.outlineVariant),
                        ),
                        TextButton.icon(
                          onPressed: widget.onToggleSelectAll,
                          icon: Icon(
                            isAllSelected ? Icons.deselect : Icons.select_all,
                            size: AppTheme.iconMD * AppTheme.iconScale(context),
                          ),
                          label: Text(
                            isAllSelected ? "Unselect All" : "Select All",
                            style: textTheme.bodyMedium,
                          ),
                        ),
                        SizedBox(
                          height:
                              AppTheme.spaceLG * AppTheme.spaceScale(context),
                          child: VerticalDivider(color: colors.outlineVariant),
                        ),
                        TextButton.icon(
                          onPressed: widget.onDeleteSelected,
                          icon: Icon(
                            Icons.delete,
                            size: AppTheme.iconMD * AppTheme.iconScale(context),
                          ),
                          label: Text("Delete", style: textTheme.bodyMedium),
                          style: TextButton.styleFrom(
                            foregroundColor: colors.error,
                          ),
                        ),
                      ],
                    ),
                  ),
                ),
              ),
            ),
          ),
      ],
    );
  }
}
