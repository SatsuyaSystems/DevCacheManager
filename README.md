<p align="center">
  <img src="assets/devcache-manager.svg" alt="DevCache Manager logo" width="116">
</p>

<h1 align="center">DevCache Manager</h1>

Find out which development projects take up the most space on your Linux machine. DevCache Manager shows the size of each cache or build folder, when its project last changed, and how much space you could reclaim.

[Download the latest release](https://github.com/SatsuyaSystems/DevCacheManager/releases/latest) · [Build from source](#build-from-source) · [Report an issue](https://github.com/SatsuyaSystems/DevCacheManager/issues)

![DevCache Manager showing sample projects sorted by size](assets/preview.png)

## Install on Linux

Download one of the **x86-64** builds from [Releases](https://github.com/SatsuyaSystems/DevCacheManager/releases/latest). The app runs on Wayland or X11 with OpenGL.

**Ubuntu and Debian** — Download the `.deb` file and run the following command from your download directory, replacing `VERSION` with the downloaded version. The package adds a desktop menu entry.

```sh
sudo apt install ./devcache-manager_VERSION_amd64.deb
```

**Standalone executable** — Download `devcache-manager` and run it as your regular user.

```sh
chmod +x devcache-manager
./devcache-manager
```

The folder chooser uses the desktop portal. The app uses `git` to check repositories, `xdg-open` to open folders and `gio` to move them to the trash. Ubuntu provides these commands in `git`, `xdg-utils` and `libglib2.0-bin`. If your distribution has an older glibc than the release requires, [build locally](#build-from-source).

## Scan your projects

1. Choose one or more project folders with **Change…** and **Add folder**. Turn off **Include global package caches** to scan only those folders.
2. Click **Start scan**. You can cancel at any time. Changing the folder list stops the current scan and waits for you to start the next one.
3. Use the search, category, age and risk filters to narrow down results. Switch between **List** and **Map** to compare folders. The overview keeps the totals for the full scan.
4. Click **…** in the list or a tile on the map for the full path, Git status and risk explanation. Choose **Protect this project** to exclude it now and on future scans.
5. Select folders using their checkboxes. Click **Move to trash** to review paths and risk levels before confirming.

![Start screen with two project folders and global cache option](assets/start.png)

## Explore disk usage

Larger tiles represent more disk space. Colors match the categories in the chart. The map follows your filters. Use **Small items** to inspect folders that are too small for a label.

![Interactive storage map with one Git-locked build folder](assets/map.png)

## How cleanup protection works

- **Protected folders** are excluded from both scanning and cleanup. You can add or remove them in **Settings → Protected folders**. A folder containing a protected path cannot be moved as a whole. Scan again after removing protection.
- **Git protection** checks the index of each enclosing repository, including linked worktrees. Folders with tracked files and folders whose Git check failed stay visible with a lock. They count toward disk usage in the chart and map, and are excluded from **Reclaimable space**. Install Git if repository checks fail because it is missing.
- **Risk** estimates how difficult a folder might be to recreate. Low covers regenerable caches. Medium covers dependencies or outputs that require installation or rebuilding. High covers virtual environments, ambiguous build folders and Git locks. A high rating alone still allows manual selection.

**Review folders before cleanup.** Even ignored or untracked folders can contain personal files. The app rechecks the protection list, folder metadata and Git status before sending a selection to the desktop trash. It reports errors and never empties the trash. Space is reclaimed when you empty it.

## What the scanner finds

| Category | Examples |
| --- | --- |
| Node.js dependencies | `node_modules` |
| Rust build outputs | Cargo `target` directories |
| Python environments | Virtual environments containing `pyvenv.cfg` |
| Build and tool caches | `dist`, `build`, `.next`, `__pycache__`, `.pytest_cache`, `.ruff_cache` |
| Global package caches | npm, Yarn, pnpm, pip, uv, Poetry, Go, Composer, Cargo and Gradle |

Overlapping scan folders and global caches are counted once. The scanner skips unrelated hidden directories, directory symlinks and other devices encountered during traversal. You can explicitly select a hidden folder or another drive as a scan root. Unreadable candidates and folders containing a Git repository are skipped with a notice.

- **Activity** uses the most recent modification found in a project or its artifacts. Reading files alone does not count. Projects are marked inactive after 90 days without changes.
- **Reclaimable space** uses allocated blocks and decimal units. A hard-linked file counts once if all its links are inside one result. Snapshots and shared blocks can reduce the actual savings.
- **Temporary files** under `/tmp` get a reboot notice when stored on [tmpfs](https://man7.org/linux/man-pages/man5/tmpfs.5.html). Other filesystems may retain them.

## Preferences

The interface starts in English. Choose **Settings → Language → Deutsch** to switch to German. Preferences are stored in `$XDG_CONFIG_HOME/devcache-manager/settings.json`, usually under `~/.config`.

On first launch the app suggests the first existing folder among `~/dev`, `~/Projects`, `~/Projekte`, `~/Code` and `~/src`, falling back to your home directory. Existing settings from version 0.1 keep their project folder. You can also pass several folders on the command line. This starts with global caches disabled and keeps your protection list. The scan always waits for **Start scan**.

```sh
./devcache-manager ~/work ~/projects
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
