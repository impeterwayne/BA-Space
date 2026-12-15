# BA Space

> AI-augmented Business Analyst workspace bridging requirements, live application screens, Figma specifications, and AI agent harnesses.

![BA Space Workspace](docs/images/screenshot.png)

---

## Key Features

### 1. Live Device Inspection & UI Capture
- **Real-Time Mirroring (`scrcpy-cli`)**: Launch low-latency Android device screen mirroring with a single click.
- **Black-box UI Capture**: Capture both high-resolution screenshots and XML UI hierarchy dumps (`uiautomator dump`) directly from connected devices for rapid UX documentation and agent visual context.

### 2. BAKit — Antigravity BA Toolkit
- **BA Agent Roster**: `ba-lead`, `competitor-analyst`, `ba-researcher`, `ba-brainstormer`, `ba-spec-writer`.
- **Template Catalog**: FSD, use case, user stories, feature brief, test cases, readiness review, competitor analysis and gap analysis — deliverables in Vietnamese.
- **Competitor App Analysis**: drives a competitor Android app through the `mobilerun` MCP server (registered in Antigravity's global MCP config) and writes evidence-backed BA documents.
- **Batch Toolkit Deployment**: One-click "Apply all" to provision project workspaces with BAKit harnesses.

### 3. BA Quick Launchers & External Integrations
- **Antigravity IDE & Agent Manager**: Jump straight into Antigravity with your current project context.
- **VS Code & Obsidian**: One-click launcher for Visual Studio Code, plus seamless Obsidian vault integration opening the workspace's `docs/` folder directly under the workspace name with pre-seeded BA plugins and settings.
- **Figma Integration**: Launch Figma desktop app or navigate to custom project design URLs.

---

## Getting Started

### Install or Update BA Space

Download the [latest release](https://github.com/impeterwayne/BA-Space/releases/latest) and choose the file for your system under **Assets**.

| System | File |
| --- | --- |
| Windows x64 | `*-win-x64-setup.exe` |
| macOS on Apple Silicon | `*-mac-arm64.dmg` |
| macOS on Intel | `*-mac-x64.dmg` |
| Linux x64 | `.AppImage`, `.deb`, or `.rpm` |

> **Upgrading from v2.1.0 or earlier?** The repository moved to `impeterwayne/BA-Space`. Older builds may show a new version but fail to download it. Install [v2.1.1](https://github.com/impeterwayne/BA-Space/releases/tag/v2.1.1) or a later version manually from GitHub to restore in-app downloads.

BA Space checks for updates on startup by default. To check manually, open **Settings → App Updates** and select **Check for Updates**. If an update is available, choose **View Update**, review the selected package, then select **Download Update**.

### Prerequisites
- **Supported Operating Systems**:
  - **Windows**: Windows 10 / 11 (x64)
  - **macOS**: macOS 12 Monterey or later (Apple Silicon `arm64` & Intel `x64`)
  - **Linux**: Ubuntu 20.04+, Debian 11+, Fedora, or equivalent modern distribution (x64)
- **Bundled runtimes**: installers ship Python 3.12, a Java 21 JRE and Node.js 26 LTS (with npm/npx), so the harness scripts, ReaKit/jadx and the npx-launched MCP servers (mobilerun, Figma) need nothing installed.
- **Node.js & Rust** (development only): Node.js v20+ (v22 recommended) and Rust stable toolchain (`rustup` / `cargo`), to build and run the Tauri desktop app from source
- **ADB & Scrcpy**: Required for device mirroring and UI capture features (`scrcpy` and `adb` available on system PATH or standard SDK / Homebrew install paths)
- **Optional Tools**: Android Studio, Antigravity CLI / IDE, VS Code, Figma Desktop, Obsidian, Claude Desktop (all detected automatically across Windows, macOS, and Linux)

### Run from Source

```bash
# Clone the repository
git clone https://github.com/impeterwayne/BA-Space.git
cd BA-Space

# Install dependencies
npm install

# Run unit tests (domain JS + Rust)
npm test

# Start development application (Tauri)
npm start
```

### Build & Package for Production

BA Space uses **Tauri v2 + Rust** (`src-tauri/`). All Tauri build commands automatically bundle the frontend (`npm run build:web`) before compiling and packaging the native app.

#### 1. Build Frontend Bundle Only
```bash
npm run build
```

#### 2. Build Native Release (Host OS, Without Bundled Runtimes)
```bash
npm run tauri:build
```

#### 3. Build Release With Bundled Runtimes (Python, Java, Node.js)
```bash
npm run tauri:build:bundled
```
Downloads pinned runtimes for the host platform into `runtimes/` and builds native installers into `src-tauri/target/release/bundle/`.

#### 4. Platform-Specific Notes

##### Windows (x64)
```bash
node scripts/fetch-runtimes.mjs win-x64
npx tauri build --bundles nsis -c src-tauri/tauri.runtimes.conf.json
```
Outputs NSIS installer (`*-setup.exe`) in `src-tauri/target/release/bundle/nsis/`.

##### macOS (Apple Silicon arm64 & Intel x64)
```bash
# Apple Silicon
node scripts/fetch-runtimes.mjs mac-arm64
npx tauri build --target aarch64-apple-darwin --bundles dmg -c src-tauri/tauri.runtimes.conf.json

# Intel (x64)
node scripts/fetch-runtimes.mjs mac-x64
npx tauri build --target x86_64-apple-darwin --bundles dmg -c src-tauri/tauri.runtimes.conf.json
```
Outputs `.dmg` installers in `src-tauri/target/<target>/release/bundle/dmg/`.

> **macOS Note**: Release builds are unsigned/ad-hoc signed. On first launch, right-click the application in Finder and select **Open**, or run:
> ```bash
> xattr -cr "/Applications/BA Space.app"
> ```

##### Linux (x64)
```bash
node scripts/fetch-runtimes.mjs linux-x64
LD_LIBRARY_PATH="$PWD/runtimes/linux-x64/java/lib/server:$PWD/runtimes/linux-x64/java/lib" NO_STRIP=true npx tauri build --bundles appimage,deb,rpm -c src-tauri/tauri.runtimes.conf.json
```
Outputs `.AppImage`, `.deb`, and `.rpm` packages in `src-tauri/target/release/bundle/`.

> **Linux Note**: Grant executable permissions to the AppImage before launching:
> ```bash
> chmod +x BA-Space-*-linux-x86_64.AppImage
> ```

Pushing a `v*` tag runs the [release workflow](.github/workflows/release.yml). It builds the installers and uploads them to a draft GitHub release. Verify the assets and publish the draft so the updater can find the release.

