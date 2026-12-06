# GitKraked

An open-source, cross-platform desktop Git client with a visual commit graph, for Windows,
macOS and Linux. Built clean-room from public Git behaviour; it contains no code from any
other Git client.

Status: v1 feature-complete, early. See [bugs.md](bugs.md) for known problems and
[tech-registry.md](tech-registry.md) for the technology, design decisions and change log.

## What it does

**Repositories**

- Open a repository folder, create a new empty one, or clone one by URL with a progress bar
  and Cancel.
- Repositories owned by another user (common for WSL folders) can be trusted with one click.
- Worktrees: create one for an existing or new branch, open it, remove it, prune missing ones.

**History**

- The full history as a commit graph, smooth even with 100,000+ commits. Tags are included.
- Uncommitted changes are the first row of the graph (`// WIP`); click it to stage and commit.
- Filter commits by message, author or commit id.
- Resize the Graph, Author, When and Commit columns by dragging their edges (double-click
  the Graph edge to fit the lanes again). The side panels resize the same way.
- Hover a time in the When column to see the exact date and time.
- **Branch tree** view: branches nested under the branch each was started from, with how far
  ahead and behind its parent each one is.

**Changes**

- Commit details and diffs, inline or side by side.
- Stage and unstage whole files, whole folders (tree view) or single hunks.
- Changed files as a flat list or a folder tree.
- Commit and amend.

**Branches**

- Create, check out, rename, delete; check out remote branches as tracking branches.
- Checkouts, merges and other Git operations show a loader and block clicks until the window
  has caught up, so nothing stale can be clicked.
- Merge, with per-file "ours / theirs" conflict resolution, or a three-way conflict editor:
  click a conflicted file to see each conflict's two sides and their common ancestor, then
  take a side, both, or single lines, or type the result.
- Cherry-pick a single commit (right-click it in the graph) or pick several from another
  branch's commits, with a filter.
- The badge at the top right shows the current branch and the branch it came from, e.g.
  `feature | from main ↑4 ↓2`: 4 commits of its own, 2 new ones on main it doesn't have yet.

**Tags**

- The left panel lists tags, newest first, with a filter. Double-click one
  to check it out (you're then not on a branch; Git calls this a detached HEAD), or right-click
  it to create a branch there.
- **New** in the Tags section tags the current commit; right-click any commit in the graph and
  choose **Create a tag here…** to tag that one. Add a message to make an annotated tag (what
  release tools expect), and tick **Push it to origin** to share it straight away.
- Right-click a tag to push it to a remote or delete it, here only or here and on the remote.
  **Push all** pushes every tag the remote doesn't have yet. A remote that already has a
  different tag with the same name is left alone and the app says so.

**Remotes and stashes**

- Fetch, pull (merge or rebase) and push, using your own `git` and its credentials.
- A rebase that hits conflicts pauses: resolve the files, then continue, skip that commit or
  abort to put everything back.
- **Pull from** brings any other branch into the current one; it suggests the parent branch.
- Stash (untracked files included), pop, apply and delete stashes.

## Several repositories

Every repository you open gets a tab under the toolbar; click a tab to switch to it. Open more
with the folder button, the + next to the tabs, the toolbar's + (create or clone) or by opening a
worktree. Close a tab with its ×, or middle-click it; the folder itself isn't touched. The tabs,
and which one was open, are remembered, so the app reopens where you left off. Tabs for two
repositories with the same folder name also show the parent folder, e.g. `api · work`.

## Errors and confirmations

When something fails, or before anything that can't easily be undone (deleting a branch or
stash, removing a worktree, aborting a merge, merging, cherry-picking), a pop-up explains it
and offers the buttons for what to do next. Enter picks the highlighted button; Escape or ×
cancels. Error pop-ups have **Copy details** for pasting the message somewhere. Successes still
show as a short message at the bottom that fades away.

## Remote, sign-in, and your name and email

Three common set-up gaps get a pop-up with the fix instead of a dead end. Once fixed, the
operation you were doing runs again by itself.

- **No remote yet** (a repository you just created): Fetch, Pull and Push offer **Add a
  remote…**. Paste the URL from GitHub (HTTPS or SSH) and keep the name `origin`. You can also
  add one any time with **Add** on the Remotes header. Pull in a new, empty repository then
  checks out the remote's branch of the same name.
- **Not signed in to the remote:** Fetch, Pull and Push use your own `git`, so whatever sign-in
  Git already has (Git Credential Manager, the macOS keychain, SSH keys) just works. If Git
  can't sign in, the pop-up offers **Open terminal** (in the repository) where you run
  `git fetch` once so Git can ask for your sign-in and remember it, then **Try again**.
- **Git doesn't know your name and email:** committing, merging or stashing offers **Set name
  and email…**, for all your repositories (`git config --global`) or this repository only
  (`git config`, e.g. a work email). Under the Commit button, "As …" shows who you commit as;
  **Change** edits it.

## Toolbar

Every toolbar button is an icon; hover one (or tab to it) for a tooltip saying what it does.
From the left:

| Icon                    | What it does                                                                                                           |
| ----------------------- | ---------------------------------------------------------------------------------------------------------------------- |
| Folder                  | Open a repository folder.                                                                                              |
| +                       | Create a new empty repository, or clone one.                                                                           |
| Circular arrow          | Refresh history, branches and changes.                                                                                 |
| Cloud                   | Fetch from all remotes.                                                                                                |
| Arrow down              | Pull. The small arrow next to it chooses merge or rebase, and pulls from another branch (the parent is offered first). |
| Arrow up                | Push.                                                                                                                  |
| Box with arrow in / out | Stash your changes / pop the latest stash.                                                                             |
| Cherries                | Cherry-pick commits from another branch.                                                                               |

On the right: the repository name, the current branch with its parent, the light/dark toggle and the theme menu.

## How to merge by dragging

In the left panel, drag any branch (local or remote) onto the **current branch**, the one in
blue. While you drag, the current branch gets a dashed outline that says "drop here to merge";
drop it there and confirm. You can also right-click a branch and choose **Merge into …**.

## Left panel layout

- **Local**: your branches. ⧉ marks a branch checked out in another worktree.
- **Remotes**: one collapsible list per remote (origin, upstream, …).
- **Tags**: double-click to check out; New to create; right-click to push or delete.
- **Stashes**: shared by every worktree of the repository, which is why they aren't listed
  under a worktree.
- **Worktrees**: every working folder of this repository; the open one is in blue.

Local, Remotes and Tags each have a filter box: type any part of a name (several words all
have to match); Escape clears it. The current branch always stays in the Local list.

Every section collapses by clicking its header, and the app remembers which ones you closed.

## Themes

At the right end of the toolbar:

- **The toggle** picks the mode: a monitor for **System** (the default), a sun for **Light**,
  a moon for **Dark**. System switches between your light and dark theme by itself when the
  OS switches, for example at sunset and sunrise.
- **The palette** chooses which theme each mode uses:
  - Light uses **Light**, **Lavender** (a very light purple, VS Code inspired) or
    **Solarized Light**.
  - Dark uses **Dark**, **Solarized Dark**, **Nord** or **Dracula**.

For example, Lavender for Light and Nord for Dark with the toggle on System gives Lavender by
day and Nord by night. All choices are remembered.

## Build from source

You need, on every platform:

- **Rust 1.88 or newer** (the code uses Rust 2024), installed with [rustup](https://rustup.rs/). Tested with 1.99.1.
- **Node.js 20 or newer** with npm. Tested with 22.15.1.
- **Git** on your PATH. Fetch, pull, push, clone, cherry-pick and worktrees run your own `git`,
  so they use the credentials and SSH keys it already has.
- Tauri's system libraries for your OS, listed below (from
  <https://tauri.app/start/prerequisites/>).

libgit2 is compiled from source as part of the build, so it doesn't need installing. The first
build compiles libgit2 and Tauri and takes a few minutes; later builds are quick.

### Windows 10 and 11

1. Install the **Microsoft C++ Build Tools** from <https://visualstudio.microsoft.com/visual-cpp-build-tools/>
   and tick **Desktop development with C++**.
2. WebView2 is already part of Windows 10 (1803+) and 11. On older systems install the
   Evergreen runtime from <https://developer.microsoft.com/microsoft-edge/webview2/>.
3. Install Rust with `rustup-init.exe` from <https://rustup.rs/> (choose the default
   `x86_64-pc-windows-msvc` toolchain), Node.js from <https://nodejs.org/> and Git from
   <https://git-scm.com/download/win>.
4. In PowerShell, from the project folder:

   ```powershell
   npm.cmd install
   npm.cmd run tauri dev      # run it
   npm.cmd run tauri build    # build installers
   ```

   (`npm.cmd` avoids PowerShell's script policy blocking `npm`; in Command Prompt plain `npm`
   works.) Installers: `target\release\bundle\msi\*.msi` and `target\release\bundle\nsis\*-setup.exe`.

### macOS (11 Big Sur or newer)

1. Install the Xcode Command Line Tools: `xcode-select --install`.
2. Install Rust: `curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh`.
3. Install Node.js (e.g. `brew install node`, or from <https://nodejs.org/>). Git comes with
   the Command Line Tools.
4. From the project folder:

   ```sh
   npm install
   npm run tauri dev      # run it
   npm run tauri build    # build the app and a disk image
   ```

   Output: `target/release/bundle/macos/GitKraked.app` and `target/release/bundle/dmg/*.dmg`.
   To build for both Apple silicon and Intel: `rustup target add x86_64-apple-darwin
aarch64-apple-darwin`, then `npm run tauri build -- --target universal-apple-darwin`.
   The build isn't signed, so the first launch needs right-click → Open.

### Linux

1. Install the system libraries:

   ```sh
   # Debian / Ubuntu (22.04+)
   sudo apt update
   sudo apt install libwebkit2gtk-4.1-dev build-essential curl wget file libxdo-dev \
     libssl-dev libayatana-appindicator3-dev librsvg2-dev git

   # Fedora
   sudo dnf install webkit2gtk4.1-devel openssl-devel curl wget file libappindicator-gtk3-devel \
     librsvg2-devel libxdo-devel git
   sudo dnf group install "c-development"

   # Arch
   sudo pacman -S --needed webkit2gtk-4.1 base-devel curl wget file openssl appmenu-gtk-module \
     libappindicator-gtk3 librsvg xdotool git
   ```

2. Install Rust: `curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh`, and
   Node.js 20+ (from your distribution, <https://nodejs.org/> or `nvm`).
3. From the project folder:

   ```sh
   npm install
   npm run tauri dev      # run it
   npm run tauri build    # build packages
   ```

   Output: `.deb`, `.rpm` and `.AppImage` under `target/release/bundle/`. To build only one
   kind, e.g. `npm run tauri build -- --bundles deb`.

### Test it

```sh
cargo test --workspace   # Git logic (Rust)
npm test                 # UI helpers
cargo clippy --workspace --all-targets   # lints
```

Every push to `master` and every pull request runs the same lints, tests and a build on
Windows, macOS and Linux (`.github/workflows/ci.yml`).

## Releases

Installers are built by GitHub Actions (`.github/workflows/release.yml`) and attached to a
GitHub release:

- Windows: `.msi` and NSIS `-setup.exe`.
- macOS: a universal `.dmg` (Apple silicon and Intel).
- Linux, built on Ubuntu 22.04: `.deb`, `.rpm` and `.AppImage`.

Releases are automatic. Every push to `master` runs the release workflow, and when the tests
and all three builds pass it publishes a new release and creates its tag. GitHub writes the
release notes: the pull requests merged since the previous release ("What's Changed") and any
new contributors.

The version number is worked out from the commit messages since the last `v*` tag
([conventional commits](https://www.conventionalcommits.org/)), so there's nothing to bump by
hand:

| Commits since the last release include               | Next version                       |
| ---------------------------------------------------- | ---------------------------------- |
| `type!:` (for example `feat!:`) or `BREAKING CHANGE` | major (minor while the major is 0) |
| `feat:` or `feat(scope):`                            | minor                              |
| anything else                                        | patch                              |

A merged pull request counts by its title, so start PR titles with `feat:` for a new feature and
`fix:` (or anything else) for a patch. The version is stamped into `tauri.conf.json`,
`package.json` and `Cargo.toml` for the build only and isn't committed back; the tags are the
source of truth, and the files keep the version of the first release. Each run's summary shows
the last release, the next version and why. You can also run the **Release** workflow by hand
from the Actions tab; it releases if there are commits since the last tag.

The workflow first runs the tests and the UI build, then builds all three platforms into a draft
release, and publishes it only when all three succeed and every installer listed above is on the
draft. Each build also keeps its installers as artifacts of the workflow run (Actions tab), so
they can be downloaded even when the release isn't published. If one fails, the draft stays
unpublished and no tag is created; running the workflow again reuses the draft.

The macOS app is signed ad hoc (`signingIdentity` `-`), not with an Apple Developer ID, and
isn't notarized, so Gatekeeper blocks it on the first launch. Open it once, then go to
**System Settings › Privacy & Security** and click **Open Anyway** (on macOS 15 and later the
old right-click › Open no longer works), or run
`xattr -dr com.apple.quarantine /Applications/GitKraked.app`. Windows installers aren't signed
either, so SmartScreen may ask you to confirm (**More info › Run anyway**). While the app is
unsigned, each release's notes start with these steps.

### Signing the macOS app

The release workflow signs and notarizes the macOS build as soon as these repository secrets
exist (Settings › Secrets and variables › Actions); nothing else needs to change. This needs a
paid Apple Developer account.

- To sign: `APPLE_CERTIFICATE` (your Developer ID Application certificate exported from Keychain
  Access as a `.p12`, then `base64 -i cert.p12 | pbcopy`), `APPLE_CERTIFICATE_PASSWORD` (the
  `.p12` password) and `APPLE_SIGNING_IDENTITY` (for example
  `Developer ID Application: Your Name (TEAMID)`, from `security find-identity -v -p codesigning`).
- To notarize, as well, either an App Store Connect API key: `APPLE_API_ISSUER`, `APPLE_API_KEY`
  (the key ID) and `APPLE_API_KEY_P8` (the contents of the downloaded `.p8` file); or an Apple ID:
  `APPLE_ID`, `APPLE_PASSWORD` (an app-specific password) and `APPLE_TEAM_ID`.

With only the signing secrets the app is signed but not notarized, and macOS still warns. The
run's summary shows a warning saying which part is missing. Windows signing isn't set up yet;
see the comment in `release.yml`.

## Layout

| Path                     | What it is                                                                                           |
| ------------------------ | ---------------------------------------------------------------------------------------------------- |
| `crates/gitkraked-core/` | All Git logic, in Rust, using `git2` (libgit2) and the `git` command. No UI code, fully unit-tested. |
| `src-tauri/`             | The Tauri desktop shell. Exposes core functions to the UI as commands.                               |
| `src/`                   | The React + TypeScript interface. Calls commands through `src/api.ts`.                               |

## Next plan

Planned in this order; open to change. Known problems are in [bugs.md](bugs.md).

1. **Try it for real on Windows**, then macOS and Linux, and fix what turns up.
2. **Tags in full:** create (lightweight or annotated), delete, push.
3. **Commits made with `git`**, so hooks and commit signing (GPG/SSH) work, matching what the
   `git` command does.
4. **Interactive rebase** (reorder, squash, reword, drop).
5. **File history and blame**, and search inside diffs.
6. **Undo** for the last operation (checkout, merge, commit, branch delete) using Git's reflog.
7. **Keyboard shortcuts** and a command palette.
8. **A recent-repositories list** on the start screen, and tabs that keep their scroll
   position and selection when you switch back.
9. **Installers and updates:** signed installers for each OS and automatic updates.
10. **v2:** full WSL support (run Git inside WSL), submodules, Git LFS, hosting integrations
    (pull requests, issues).

## License

Dual-licensed under either of [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), at your option.
