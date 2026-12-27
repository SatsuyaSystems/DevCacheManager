<p align="center">
  <img src="assets/devcache-manager.svg" alt="DevCache Manager logo" width="116">
</p>

<h1 align="center">DevCache Manager</h1>

Find out which development projects take up the most space on your Linux machine. DevCache Manager shows the size of each cache or build folder, when its project last changed, and how much space you could reclaim.

[Download the latest release](https://github.com/SatsuyaSystems/DevCacheManager/releases/latest) · [Build from source](#build-from-source) · [Report an issue](https://github.com/SatsuyaSystems/DevCacheManager/issues)

![DevCache Manager showing sample projects sorted by size](assets/preview.png)

## Install on Linux

Download one of the **x86-64** builds from [Releases](https://github.com/SatsuyaSystems/DevCacheManager/releases/latest). The app runs on Wayland or X11 with OpenGL.

**Ubuntu and Debian** — Download the `.deb` file and run the following command from your download directory. The package adds a desktop menu entry.

```sh
sudo apt install ./devcache-manager_0.1.2_amd64.deb
```

**Standalone executable** — Download `devcache-manager` and run it as your regular user.

```sh
chmod +x devcache-manager
./devcache-manager
```

The folder chooser uses the desktop portal. Opening a folder requires `xdg-open`, and moving it to the trash requires `gio`. On Ubuntu these tools are available in `xdg-utils` and `libglib2.0-bin`. If your distribution has an older glibc than the release requires, [build locally](#build-from-source).

## Scan your projects

1. Choose a project folder. Turn off **Include global package caches** to limit the scan to that folder.
2. Click **Start scan**. You can cancel at any time or use **Change…** to switch folders. The new scan waits for you to start it.
3. Sort by size or last activity. Click a category in the chart or use the search and age filters. The overview keeps the totals for the full scan.
4. Open the **…** menu to inspect a folder. Select the items you want to remove, click **Move to trash**, and review the full paths before confirming.

![Start screen with project folder selection and global cache option](assets/start.png)

**Review folders before cleanup.** Build outputs and virtual environments can contain files you want to keep. The app checks each selected folder again and sends it to the desktop trash. If that fails, it reports the error. Space is reclaimed when you empty the trash.

## What the scanner finds

| Category | Examples |
| --- | --- |
| Node.js dependencies | `node_modules` |
| Rust build outputs | Cargo `target` directories |
| Python environments | Virtual environments containing `pyvenv.cfg` |
| Build and tool caches | `dist`, `build`, `.next`, `__pycache__`, `.pytest_cache`, `.ruff_cache` |
| Global package caches | npm, Yarn, pnpm, pip, uv, Poetry, Go, Composer, Cargo and Gradle |

The scanner measures each matching folder once. It skips unrelated hidden directories, directory symlinks and other devices. Unreadable candidates and folders containing a Git repository are skipped with a notice.

- **Activity** uses the most recent modification found in a project or its artifacts. Reading files alone does not count. Projects are marked inactive after 90 days without changes.
- **Reclaimable space** uses allocated blocks and decimal units. A hard-linked file counts once if all its links are inside one result. Snapshots and shared blocks can reduce the actual savings.
- **Temporary files** under `/tmp` get a reboot notice when stored on [tmpfs](https://man7.org/linux/man-pages/man5/tmpfs.5.html). Other filesystems may retain them.

## Preferences

The interface starts in English. Choose **Settings → Language → Deutsch** to switch to German. Preferences are stored in `$XDG_CONFIG_HOME/devcache-manager/settings.json`, usually under `~/.config`.

On first launch the app suggests the first existing folder among `~/dev`, `~/Projects`, `~/Projekte`, `~/Code` and `~/src`, falling back to your home directory. You can also pass a folder on the command line. This starts with global caches disabled.

```sh
./devcache-manager ~/work
```

## Build from source

Use stable Rust, Cargo and a C linker on Linux.

```sh
git clone https://github.com/SatsuyaSystems/DevCacheManager.git
cd DevCacheManager
cargo build --release --locked
./target/release/devcache-manager
```

Run the checks locally with Rustfmt and Clippy installed.

```sh
cargo fmt --check
cargo test --release --locked
cargo clippy --release --locked --all-targets -- -D warnings
```

To build the Debian package, install `dpkg` and `binutils`, then run `packaging/build-deb.sh`. The [Linux build workflow](.github/workflows/linux.yml) also generates SHA-256 checksums for both downloads.

## App icon

The desktop launcher and README use [the SVG logo](assets/devcache-manager.svg). The app embeds the [PNG export](assets/devcache-manager.png) in its title bar and window icon. To regenerate it after changing the SVG, run the following command with librsvg installed.

```sh
rsvg-convert -w 256 -h 256 assets/devcache-manager.svg -o assets/devcache-manager.png
```

## Credits

Built with [eframe and egui](https://github.com/emilk/egui). The interface uses [Inter](assets/Inter-LICENSE.md) and [Phosphor icons](assets/Phosphor-LICENSE.txt).
