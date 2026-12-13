<div align="center">
  <a href="https://github.com/izaz4141/nadekodon-rs">
    <img src="assets/icons/nadeko-don-1024.png" alt="Nadeko~don Logo" width="150">
  </a>
  <h3>Nadeko~don</h3>
  <p>A modern, cross-platform Download Manager</p>
  <p>
    <a href="https://github.com/izaz4141/nadekodon-rs/releases"><img src="https://img.shields.io/github/v/release/izaz4141/nadekodon-rs?style=for-the-badge&labelColor=101418&color=9ccbfb" alt="GitHub release"></a>
    <a href="https://github.com/izaz4141/nadekodon-rs/blob/main/LICENSE.md"><img src="https://img.shields.io/github/license/izaz4141/nadekodon-rs?style=for-the-badge&labelColor=101418&color=b9c8da" alt="GitHub License"></a>
    <a href="https://github.com/izaz4141/nadekodon-rs/actions/workflows/build.yml"><img src="https://img.shields.io/github/actions/workflow/status/izaz4141/nadekodon-rs/build.yml?branch=main&style=for-the-badge&labelColor=101418&label=BUILD" alt="Build Status"></a>
  </p>
  
  <p>
    <a href="#features">Features</a> •
    <a href="#screenshots">Screenshots</a> •
    <a href="#roadmap">Roadmap</a> •
    <a href="#installation">Installation</a> •
    <a href="#contributing">Contributing</a> •
    <a href="#license">License</a>
  </p>

</div>

<p>
Nadeko~don is a open-source download manager designed for efficiency and a seamless user experience across multiple operating systems. By leveraging a Rust backend for heavy lifting and a Flutter frontend for a rich, responsive UI, it offers a powerful and reliable tool for managing all your downloads.
</p>

## Features

- **High Performance**: The core logic is written in Rust, utilizing async operations to handle multiple downloads concurrently with minimal resource consumption.
- **Cross-Platform**: A single codebase supports Linux, Windows, and Android, providing a consistent experience everywhere.
- **Browser Integration**: A companion browser extension, [**NadeCon**](https://github.com/izaz4141/NadeCon), captures download links directly from your browser. This is facilitated by a local server that runs alongside the application.
- **Multiple Protocol Support**: Support for HTTP/HTTPS with resume capability, BitTorrent, and Magnet links—all handled natively in one unified interface.
- **YT-DLP Support**: Download videos and audio from 1000+ websites by pasting a URL. Uses your system's `yt-dlp` installation. **Note**: This feature is not available on Android.
- **System Tray Operation**: The application can be minimized to the system tray, allowing it to run in the background without cluttering your desktop.
- **Modern UI**: A clean and intuitive user interface built with Flutter, following Material Design 3 principles.
- **Speed Scheduling**: Configure bandwidth limits for different times of day.
- **SQLite Persistence**: Download history and state stored locally.
- **REST API**: Browser extension support + qBittorrent WebUI API for Sonarr/Radarr integration.

## Screenshots

<details close>
  <summary>Desktop</summary>
  <img src="assets/preview/desktop-downloads.jpg" alt="Nadeko~don" width="1200">  
</details>

<details close>
  <summary>Mobile</summary>
  <img src="assets/preview/mobile-downloads.jpg" alt="Nadeko~don" width="200">  
  <img src="assets/preview/mobile-settings.jpg" alt="Nadeko~don" width="200">  
  <img src="assets/preview/mobile-system.jpg" alt="Nadeko~don" width="200">  
</details>

## Roadmap

Here are some of the features and improvements planned for future releases:

- [ ] Proxy support
- [ ] Open the app from link
- [x] Docker support
- [x] Remote session/app control
- [x] Variable/scheduled download bandwidth

## Installation

There are two ways to install Nadeko~don: by downloading a pre-built version from the releases page, or by compiling it from source.

### From Releases

You can download the latest pre-built binaries for your operating system from the [**Releases**](https://github.com/izaz4141/nadekodon-rs/releases) page.
- **Windows**: Download and extract the `.zip` archive.
- **Linux**: Download the `.AppImage` file and make it executable.
- **Android**: Download and install the `.apk` file.

### From Source

If you prefer to compile the application yourself, follow these steps. Prerequisites: Flutter 3.38.5 (FVM-managed), Rust toolchain, and FVM. For more details, see the [DEVELOPMENT](DEVELOPMENT.md) file.

1.  **Clone the repository:**
    ```sh
    git clone https://github.com/izaz4141/nadekodon-rs.git
    cd nadekodon-rs
    ```

2.  **Install Flutter and generate bindings:**
    ```sh
    fvm install
    cargo install rinf_cli
    rinf gen
    ```

3.  **Build for your platform:**
    ```sh
    # Linux (x64)
    fvm flutter build linux --release --target-platform linux-x64

    # Windows
    fvm flutter build windows --release

    # Android (ARM64)
    fvm flutter build apk --release --target-platform android-arm64
    ```

#### Docker

Use the docker-compose.yml and run the docker container:
```sh
curl -o docker-compose.yml https://raw.githubusercontent.com/izaz4141/nadekodon-rs/refs/heads/main/docker-compose.yml
docker compose up -d
```

##### Environment Variables

| Variable | Default | Description |
| --- | --- | --- |
| `TZ` | `UTC` | Container timezone. See the [list of tz database time zones](https://en.wikipedia.org/wiki/List_of_tz_database_time_zones). |
| `NADEKO_HOME` | `/home/nadeko` | Base data folder for downloads and config. |
| `NADEKO_SERVER_HOST` | `127.0.0.1` | Address the API server binds to. |
| `NADEKO_SERVER_PORT` | `8080` | Internal API server port (inside the container). |
| `NADEKO_SERVER_API_KEY` | – | API authentication key (required). **Change in production.** |
| `NADEKO_SERVER_MASTER_KEY` | – | 64-character hex-encoded master key (required). Generate with `openssl rand -hex 32`. **Change in production.** |
| `NADEKO_USERNAME` | `admin` | Web UI login username. **Change in production.** |
| `NADEKO_PASSWORD` | `admin` | Web UI login password. **Change in production.** |
| `NADEKO_LOG_LEVEL` | `warn` | Minimum log level to output. One of `debug`, `info`, `warn`, or `error`. Logs below this level are suppressed. |
| `NADEKO_TRUSTED_PROXY` | loopback only | Comma-separated proxy IPs/CIDRs whose forwarding headers are trusted for rate limiting. |
| `NADEKO_FORWARDED_HEADER` | `auto` | Forwarding header(s) to inspect, `|`-separated (`x-forwarded-for`, `x-real-ip`, `forwarded`). |
| `NADEKO_OTEL_*` | – | Mirrors `OTEL_*` (for example `NADEKO_OTEL_EXPORTER_OTLP_ENDPOINT`); set `NADEKO_OTEL_SDK_DISABLED=true` to disable telemetry. |

The server reads and writes `<NADEKO_HOME>/config/config.toml`. Existing `config.json` files under `<NADEKO_HOME>` are imported once and kept as `config.json.bak`. In the desktop app the master key lives in `<NADEKO_HOME>/config/master.key`; the standalone server takes it from `NADEKO_SERVER_MASTER_KEY`.

## Notes

- **Default Credentials**: The default username and password is `admin`.

## License

This project is licensed under the AGPL-3.0 License. See the [**LICENSE**](LICENSE.md) file for details.
