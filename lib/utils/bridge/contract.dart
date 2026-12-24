import 'dart:typed_data';

import 'package:tuple/tuple.dart';

import 'package:nadekodon/utils/rinf_service/rinf_service.dart';
import 'package:nadekodon/utils/system_service.dart';

abstract class ApiServiceContract {
  Future<void> init();
  void dispose();
  String get baseUrl;

  Stream<AddDownloadRequest> get addDownloadRequests;
  Stream<DownloadList> get downloadListStream;

  Future<void> initNativeRuntime();
  void shutdownNative();
  Stream<({String level, String message})> get rustLogMessages;

  Future<bool> login({required String username, required String password});
  Future<bool> testLogin({
    required String host,
    required int port,
    required String username,
    required String password,
    required String apiKey,
  });
  Future<String?> getApiKey();
  Future<bool> regenerateApiKey();
  Future<bool> changeCredentials({
    required String currentPassword,
    String? newUsername,
    String? newPassword,
    int? serverPort,
  });
  Future<bool> verifyPassword(String password);

  Future<String?> getServerVersion();
  Future<Map<String, dynamic>?> getSettings();
  Future<bool> saveSettings(Map<String, dynamic> settings);
  Future<bool> restartServer();

  Future<DownloadList?> getDownloadList({
    String? id,
    int offsetIndex,
    int before,
    int after,
    List<String> statuses,
    int? tag,
    String? searchQuery,
    int? sortBy,
    bool? ascending,
    List<String> categories,
    String? revision,
  });
  Stream<DownloadList> streamDownloadList({
    String? id,
    int offsetIndex,
    int before,
    int after,
    List<String> statuses,
    int? tag,
    String? searchQuery,
    int? sortBy,
    bool? ascending,
    List<String> categories,
    Duration interval,
    String? revision,
  });
  Future<DownloadDetails?> getDownloadDetails(String id);
  String getDownloadUrl(String id);
  Future<List<String>?> addDownload({
    String? url,
    required String dest,
    bool isYtdl,
    YtdlFormat? videoFormat,
    YtdlFormat? audioFormat,
    String? cookie,
    String? userAgent,
    String? referer,
    String? category,
    List<Tuple2<String, String>>? headers,
  });
  Future<bool> pauseDownload(String id);
  Future<bool> resumeDownload(String id);
  Future<bool> updateUrl(String id, String newUrl);
  Future<bool> cancelDownload(String id);
  Future<bool> deleteDownload(String id, bool deleteFile);
  Future<List<CategoryDisplay>?> getCategories({String? id});
  Future<bool> updateCategories(List<CategoryDisplay> categories);

  Future<UrlQueryOutput?> queryUrl({
    String? id,
    required String url,
    String? cookie,
    String? userAgent,
    String? referer,
    List<Tuple2<String, String>>? headers,
  });
  Future<YtdlQueryOutput?> queryYtdl({String? id, required String url});
  Future<Uint8List?> fetchImage(String externalUrl);

  Future<String?> getCurrentVersion(String app);
  Future<VersionInfo?> getLatestVersion(
    String owner,
    String repo, {
    bool nightly,
    bool atomic,
  });
  Future<String?> compareVersions(List<String> versions);
}
