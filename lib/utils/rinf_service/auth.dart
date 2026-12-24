import 'package:nadekodon/src/bindings/bindings.dart';

import 'signal_helper.dart';

mixin AuthRinfApi {
  Future<({bool success, String userId, String username})> loginSignal({
    required String iuser,
    required String ipass,
    required String ruser,
    required String rpass,
  }) async {
    final id = newSignalId();
    final signal = await awaitRustPush<LoginResult>(
      LoginResult.rustSignalStream,
      matches: (m) => m.id == id,
      send: () => Login(
        id: id,
        iuser: iuser,
        ipass: ipass,
        ruser: ruser,
        rpass: rpass,
      ).sendSignalToRust(),
    );
    if (signal == null) {
      return (success: false, userId: '', username: '');
    }
    return (
      success: signal.success,
      userId: signal.userId,
      username: signal.username,
    );
  }

  Future<
    ({
      bool success,
      bool unauthorized,
      String accessToken,
      String csrfToken,
      int expiresIn,
      String refreshToken,
      int refreshExpiresIn,
      String username,
      String label,
      String apiKey,
      String? error,
    })
  >
  signInStoredAccountSignal({
    required String host,
    required int port,
    required String username,
  }) async {
    final id = newSignalId();
    final signal = await awaitRustPush<SignInStoredAccountResult>(
      SignInStoredAccountResult.rustSignalStream,
      matches: (m) => m.id == id,
      send: () => SignInStoredAccount(
        id: id,
        host: host,
        port: port,
        username: username,
      ).sendSignalToRust(),
    );
    if (signal == null) {
      return (
        success: false,
        unauthorized: false,
        accessToken: '',
        csrfToken: '',
        expiresIn: 0,
        refreshToken: '',
        refreshExpiresIn: 0,
        username: username,
        label: '',
        apiKey: '',
        error: 'hub did not respond',
      );
    }
    return (
      success: signal.success,
      unauthorized: signal.unauthorized,
      accessToken: signal.accessToken,
      csrfToken: signal.csrfToken,
      expiresIn: signal.expiresIn.toInt(),
      refreshToken: signal.refreshToken,
      refreshExpiresIn: signal.refreshExpiresIn.toInt(),
      username: signal.username,
      label: signal.label,
      apiKey: signal.apiKey,
      error: signal.error,
    );
  }

  Future<({bool success, String? error})> testLoginSignal({
    required String host,
    required int port,
    required String username,
    required String password,
    required String apiKey,
  }) async {
    final id = newSignalId();
    final signal = await awaitRustPush<TestLoginResponse>(
      TestLoginResponse.rustSignalStream,
      matches: (m) => m.id == id,
      send: () => TestLoginRequest(
        id: id,
        host: host,
        port: port,
        username: username,
        password: password,
        apiKey: apiKey,
      ).sendSignalToRust(),
    );
    if (signal == null) {
      return (success: false, error: 'hub did not respond');
    }
    return (success: signal.success, error: signal.error);
  }

  Future<({bool success, String apiKey, String? error})> addAccountSignal({
    required String host,
    required int port,
    required String username,
    required String password,
    required String apiKey,
    required String label,
  }) async {
    final id = newSignalId();
    final signal = await awaitRustPush<AddAccountResponse>(
      AddAccountResponse.rustSignalStream,
      matches: (m) => m.id == id,
      send: () => AddAccountRequest(
        id: id,
        host: host,
        port: port,
        username: username,
        password: password,
        apiKey: apiKey,
        label: label,
      ).sendSignalToRust(),
    );
    if (signal == null) {
      return (success: false, apiKey: '', error: 'hub did not respond');
    }
    return (
      success: signal.success,
      apiKey: signal.apiKey,
      error: signal.error,
    );
  }

  Future<({bool success, String? error})> removeAccountSignal({
    required String host,
    required int port,
    required String username,
  }) async {
    final id = newSignalId();
    final signal = await awaitRustPush<RemoveAccountResponse>(
      RemoveAccountResponse.rustSignalStream,
      matches: (m) => m.id == id,
      send: () => RemoveAccountRequest(
        id: id,
        host: host,
        port: port,
        username: username,
      ).sendSignalToRust(),
    );
    if (signal == null) {
      return (success: false, error: 'hub did not respond');
    }
    return (success: signal.success, error: signal.error);
  }

  Future<({bool success, String? error})> updateCredentialsSignal({
    required String currentPassword,
    String? newUsername,
    String? newPassword,
    int? serverPort,
  }) async {
    final id = newSignalId();
    final signal = await awaitRustPush<UpdateCredentialsResponse>(
      UpdateCredentialsResponse.rustSignalStream,
      matches: (m) => m.id == id,
      send: () => UpdateCredentialsRequest(
        id: id,
        currentPassword: currentPassword,
        newUsername: newUsername,
        newPassword: newPassword,
        serverPort: serverPort,
      ).sendSignalToRust(),
    );
    if (signal == null) {
      return (success: false, error: 'hub did not respond');
    }
    return (success: signal.success, error: signal.error);
  }

  Future<({bool success, String? error})> regenerateApiKeySignal() async {
    final id = newSignalId();
    final signal = await awaitRustPush<RegenerateApiKeyResponse>(
      RegenerateApiKeyResponse.rustSignalStream,
      matches: (m) => m.id == id,
      send: () => RegenerateApiKeyRequest(id: id).sendSignalToRust(),
    );
    if (signal == null) {
      return (success: false, error: 'hub did not respond');
    }
    return (success: signal.success, error: signal.error);
  }

  Future<({bool success, String apiKey, String? error})>
  getApiKeySignal() async {
    final id = newSignalId();
    final signal = await awaitRustPush<GetApiKeyResponse>(
      GetApiKeyResponse.rustSignalStream,
      matches: (m) => m.id == id,
      send: () => GetApiKeyRequest(id: id).sendSignalToRust(),
    );
    if (signal == null) {
      return (success: false, apiKey: '', error: 'hub did not respond');
    }
    return (
      success: signal.success,
      apiKey: signal.apiKey,
      error: signal.error,
    );
  }

  Future<({bool success, String? error})> updateAccountApiKeySignal({
    required String host,
    required int port,
    required String username,
    required String apiKey,
  }) async {
    final id = newSignalId();
    final signal = await awaitRustPush<UpdateAccountApiKeyResponse>(
      UpdateAccountApiKeyResponse.rustSignalStream,
      matches: (m) => m.id == id,
      send: () => UpdateAccountApiKeyRequest(
        id: id,
        host: host,
        port: port,
        username: username,
        apiKey: apiKey,
      ).sendSignalToRust(),
    );
    if (signal == null) {
      return (success: false, error: 'hub did not respond');
    }
    return (success: signal.success, error: signal.error);
  }
}
