import 'package:rinf/rinf.dart';

import 'package:nadekodon/src/bindings/bindings.dart';
import 'package:nadekodon/utils/bridge/contract.dart';

mixin NativeRinfApi implements ApiServiceContract {
  @override
  Future<void> initNativeRuntime() async => initializeRust(assignRustSignal);

  @override
  void shutdownNative() => finalizeRust();

  @override
  Stream<({String level, String message})> get rustLogMessages =>
      LogSignal.rustSignalStream.map(
        (pack) => (level: pack.message.level, message: pack.message.message),
      );
}
