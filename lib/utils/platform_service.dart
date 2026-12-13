import 'package:nadeko_ui/nadeko_ui.dart' show LogLevel, log;

import 'dart:async';
import 'dart:io';

import 'package:flutter/foundation.dart';
import 'package:file_share_intent/file_share_intent.dart';
import 'package:app_links/app_links.dart';
import 'package:nadekodon/utils/settings.dart';
import 'package:nadekodon/utils/window_service.dart';

class PlatformService {
  static final PlatformService _instance = PlatformService._internal();
  factory PlatformService() => _instance;
  PlatformService._internal();

  StreamSubscription? _intentStreamSubscription;
  StreamSubscription? _linkSubscription;

  void init({
    required Function(String url) onUrlReceived,
    required Function(List<SharedMediaFile> media) onMediaReceived,
  }) {
    if (kIsWeb) return;

    if (Platform.isAndroid) {
      _initAppLinks(onUrlReceived);
      _initFileShareIntent(onMediaReceived);
    }
  }

  void dispose() {
    _intentStreamSubscription?.cancel();
    _linkSubscription?.cancel();
  }

  Future<void> focusWindow() async {
    if (kIsWeb ||
        (!Platform.isLinux && !Platform.isWindows && !Platform.isMacOS)) {
      return;
    }

    WindowService.instance.focusWindow();
  }

  void _initFileShareIntent(
    Function(List<SharedMediaFile> media) onMediaReceived,
  ) {
    try {
      FileShareIntent.instance.getInitialMedia().then((value) {
        if (value.isNotEmpty) {
          onMediaReceived(value);
        }
        FileShareIntent.instance.reset();
      });

      _intentStreamSubscription = FileShareIntent.instance
          .getMediaStream()
          .listen(
            onMediaReceived,
            onError: (err) => log('Intent error: $err', level: LogLevel.error),
          );
    } catch (e) {
      log('Failed to init FileShareIntent: $e', level: LogLevel.error);
    }
  }

  void _initAppLinks(Function(String url) onUrlReceived) {
    final appLinks = AppLinks();
    _linkSubscription = appLinks.uriLinkStream.listen((uri) {
      onUrlReceived(uri.toString());
    });
  }

  static bool get isDesktop =>
      !kIsWeb &&
      (defaultTargetPlatform == TargetPlatform.windows ||
          defaultTargetPlatform == TargetPlatform.linux ||
          defaultTargetPlatform == TargetPlatform.macOS);
  static bool get isMobile =>
      !kIsWeb &&
      (defaultTargetPlatform == TargetPlatform.android ||
          defaultTargetPlatform == TargetPlatform.iOS);
  static bool get isLinux =>
      !kIsWeb && defaultTargetPlatform == TargetPlatform.linux;
  static bool get isWindows =>
      !kIsWeb && defaultTargetPlatform == TargetPlatform.windows;
  static bool get isMacOS =>
      !kIsWeb && defaultTargetPlatform == TargetPlatform.macOS;
  static bool get isAndroid =>
      !kIsWeb && defaultTargetPlatform == TargetPlatform.android;
  static bool get isIOS =>
      !kIsWeb && defaultTargetPlatform == TargetPlatform.iOS;

  bool get isRemote {
    if (kIsWeb) return true;
    final host = SettingsManager.serverHost.value;
    String hostname = host;
    if (host.contains('://')) {
      try {
        hostname = Uri.parse(host).host;
      } catch (_) {}
    }
    return hostname != '127.0.0.1' && hostname != 'localhost';
  }
}
