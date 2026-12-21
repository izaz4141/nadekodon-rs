class Account {
  final String host;
  final int port;
  final String username;
  final String label;

  Account({
    required this.host,
    required this.port,
    required this.username,
    String? label,
  }) : label = (label == null || label.isEmpty) ? host : label;

  factory Account.fromJson(Map<String, dynamic> json) {
    final host = json['host'] as String? ?? '127.0.0.1';
    final label = json['label'] as String?;
    return Account(
      host: host,
      port: (json['port'] as num?)?.toInt() ?? 8080,
      username: json['username'] as String? ?? 'admin',
      label: (label == null || label.isEmpty) ? host : label,
    );
  }

  Map<String, dynamic> toJson() => {
    'host': host,
    'port': port,
    'username': username,
    'label': label,
  };

  bool matches({
    required String host,
    required int port,
    required String username,
  }) => this.host == host && this.port == port && this.username == username;

  @override
  bool operator ==(Object other) =>
      other is Account &&
      other.host == host &&
      other.port == port &&
      other.username == username;

  @override
  int get hashCode => Object.hash(host, port, username);
}
