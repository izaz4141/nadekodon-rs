import 'package:nadeko_ui/nadeko_ui.dart' show LogLevel, isUrl, log;

export 'package:nadeko_ui/nadeko_ui.dart' show formatBytes, isUrl;

import 'dart:io';

import 'package:flutter/foundation.dart';

import 'package:open_filex/open_filex.dart';
import 'package:url_launcher/url_launcher.dart';
import 'package:permission_handler/permission_handler.dart';

import 'package:nadekodon/utils/platform_service.dart';
import 'package:nadekodon/utils/settings.dart';
import 'package:nadekodon/utils/io_service.dart';
import 'package:nadekodon/utils/bridge_service.dart';

enum DownloadStatus {
  queued,
  running,
  seeding,
  stalledDL,
  stalledUP,
  paused,
  completed,
  cancelled,
  failed,
}

DownloadStatus parseDownloadStatus(String state) {
  final s = state.toLowerCase();
  if (s.contains('error')) return DownloadStatus.failed;
  switch (s) {
    case 'queued':
      return DownloadStatus.queued;
    case 'running':
      return DownloadStatus.running;
    case 'seeding':
      return DownloadStatus.seeding;
    case 'stalleddl':
      return DownloadStatus.stalledDL;
    case 'stalledup':
      return DownloadStatus.stalledUP;
    case 'paused':
      return DownloadStatus.paused;
    case 'completed':
      return DownloadStatus.completed;
    case 'cancelled':
      return DownloadStatus.cancelled;
    case 'error':
      return DownloadStatus.failed;
    default:
      return DownloadStatus.failed;
  }
}

class DownloadItem {
  final String id;
  final String downloadType;
  final String name;
  final String dest;
  final int downloaded;
  final int? total;
  final DownloadStatus status;
  final double dspeed;
  final double? uspeed;
  final String? referer;

  const DownloadItem({
    required this.id,
    required this.downloadType,
    required this.name,
    required this.dest,
    required this.downloaded,
    required this.total,
    required this.status,
    required this.dspeed,
    this.uspeed,
    this.referer,
  });

  double get progress =>
      (total != null && total! > 0) ? downloaded / total! : 0.0;
}

/// A path on this machine pointing at a `.torrent` file.
bool isLocalTorrentPath(String input) {
  if (kIsWeb || input.isEmpty) return false;
  if (isUrl(input)) return false;
  return input.toLowerCase().endsWith('.torrent');
}

/// Anything the add-download dialog accepts as its source.
bool isValidDownloadInput(String input) {
  return isUrl(input) || isLocalTorrentPath(input);
}

Future<bool> fileExist(String path) async {
  if (kIsWeb) return false;
  final type = await FileSystemEntity.type(path);
  return type != FileSystemEntityType.notFound;
}

Future<ResultType> openFile(String filePath) async {
  if (kIsWeb) return ResultType.error;
  final file = File(filePath);

  if (!await file.exists()) {
    return ResultType.fileNotFound;
  }

  try {
    if (PlatformService.isAndroid && filePath.toLowerCase().endsWith('.apk')) {
      if (!await Permission.requestInstallPackages.isGranted) {
        final status = await Permission.requestInstallPackages.request();
        if (!status.isGranted) {
          return ResultType.permissionDenied;
        }
      }
    }
    final result = await OpenFilex.open(filePath);
    if (result.type != ResultType.done) {
      log('Error opening file: ${result.message}', level: LogLevel.error);
    }
    return result.type;
  } catch (e) {
    log('Error opening file: $e', level: LogLevel.error);
    return ResultType.error;
  }
}

bool isValidHash(String input) {
  // Mirrors security::is_valid_hash: a stored password is a valid PHC (Argon2)
  // hash only if it starts with the "$argon2" prefix.
  final trimmed = input.trim();
  return trimmed.length >= 8 &&
      trimmed.startsWith('\$argon2') &&
      trimmed.contains('\$');
}

bool isValidMasterKey(String key) {
  if (key.length != 64) return false;
  for (int i = 0; i < 64; i += 2) {
    final byteStr = key.substring(i, i + 2);
    if (int.tryParse(byteStr, radix: 16) == null) {
      return false;
    }
  }
  return true;
}

Future<bool> showInFolder(String filePath) async {
  if (kIsWeb) return false;
  final file = File(filePath);

  if (!await file.exists()) {
    return false;
  }

  try {
    if (PlatformService.isWindows) {
      await Process.run('explorer', ['/select,', filePath]);
      return true;
    } else if (PlatformService.isMacOS) {
      await Process.run('open', ['-R', filePath]);
      return true;
    } else if (PlatformService.isAndroid) {
      // On Android, try multiple methods to open the directory
      final directory = file.parent.path;

      // Method 1: Try OpenFilex first
      final result = await OpenFilex.open(directory);
      if (result.type == ResultType.done) {
        return true;
      }

      // Method 2: Fallback to url_launcher with file:// URI
      try {
        final uri = Uri.file(directory);
        final launched = await launchUrl(
          uri,
          mode: LaunchMode.externalApplication,
        );
        if (launched) {
          return true;
        }
      } catch (e) {
        log(
          'Error launching directory with url_launcher: $e',
          level: LogLevel.error,
        );
      }

      // If both methods fail, return false
      return false;
    } else if (PlatformService.isLinux) {
      // On Linux, try to open with the default file manager
      final directory = file.parent.path;
      try {
        await Process.run('xdg-open', [directory]);
        return true;
      } catch (e) {
        // Fallback to OpenFilex
        final result = await OpenFilex.open(directory);
        return result.type == ResultType.done;
      }
    } else {
      // Fallback for other platforms
      final directory = file.parent.path;
      final result = await OpenFilex.open(directory);
      return result.type == ResultType.done;
    }
  } catch (e) {
    log('Error opening folder: $e', level: LogLevel.error);
    return false;
  }
}

Future<String?> getMasterKey() async {
  if (kIsWeb) return null;
  final ioService = IOServiceFactory.create();
  final configDir = await ioService.getConfigDir();
  final masterKeyPath = '$configDir/${SettingsManager.masterKeyFile}';
  if (await ioService.fileExists(masterKeyPath)) {
    final encoded = await ioService.readFile(masterKeyPath);
    return await BridgeService.d0(encoded);
  }
  return null;
}
