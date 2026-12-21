import 'package:nadekodon/utils/api_service/auth.dart';
import 'package:nadekodon/utils/api_service/download.dart';
import 'package:nadekodon/utils/api_service/http_client.dart';
import 'package:nadekodon/utils/api_service/system.dart';
import 'package:nadekodon/utils/api_service/utils.dart';
import 'package:nadekodon/utils/api_service/version.dart';
import 'package:nadekodon/utils/bridge/contract.dart';
import 'package:nadekodon/utils/rinf_service/rinf_service.dart';

export 'http_client.dart' show HttpTransport;

class HttpApiService
    with
        AuthHttpApi,
        DownloadHttpApi,
        SystemHttpApi,
        UtilsHttpApi,
        VersionHttpApi
    implements ApiServiceContract {
  @override
  Future<void> init() async {
    await HttpTransport.init();
  }

  @override
  void dispose() => HttpTransport.dispose();

  @override
  String get baseUrl => HttpTransport.baseUrl;

  @override
  Stream<AddDownloadRequest> get addDownloadRequests => const Stream.empty();

  @override
  Stream<DownloadList> get downloadListStream => const Stream.empty();

  @override
  Future<void> initNativeRuntime() async {}

  @override
  void shutdownNative() {}

  @override
  Stream<({String level, String message})> get rustLogMessages =>
      const Stream.empty();
}
