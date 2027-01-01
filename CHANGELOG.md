# Changelog

All notable changes to this project are documented in this file.

## [Unreleased]

### Added

- `i3-status-aibar`, an i3bar status command that replaces the current `i3status` line and adds Claude, Codex, and Grok limits on the left: usage and the number of active agents. Under i3bar it speaks the JSON protocol and uses the same good/bad colors as `i3status`. Agent blocks use `Claude 5h(30%), 1w(10%)`, with each percentage green below 70%, orange from 70%, and red from 90%.
- Crate `status` with system collectors, agent context, and a Rhai renderer. The default script is `crates/status/default.rhai`. A user copy at `~/.config/i3-status-aibar/status.rhai` overrides it and is reloaded when the file changes.
- Rhai helper `template(text, map)` for `{key}` placeholders in status scripts.
- `i3-status-aibar --once` and `--script PATH`.
- Agent CLIs `claude`, `codex`, and `grok` are resolved from `PATH` and then from `~/.local/bin`, `~/.grok/bin`, and `~/.cargo/bin`, so the i3 bar can read Grok limits even when i3 starts with a short `PATH`.
- Makefile targets `build-i3-status-aibar` and `install-i3-status-aibar`. Install puts the binary in `~/.local/bin` by default and the default script in `share/i3-status-aibar/status.rhai`.
- Earlier in the same unreleased tree: `i3-dock` and `ai-tray-agents`, shared crates `agents`, `schedule`, `tray`, and `i18n`.
- GNU Gettext catalogs for English, Polish, and German, domain `ui-workspace`.
- Makefile build and install targets. Default install prefix is `~/.local`.
- GitHub Actions CI, Arch package build, release workflow, `PKGBUILD`, and AUR publish over SSH.
- Agents window: scalable session table, last-activity column, minimum size, Schedule prompt dialog, and sleep-after-finish with cancel.
- The dock slides up when the pointer reaches the bottom edge. Hovering Claude, Codex, or Grok slides that agent's conversation list up above the icon.
- `README.md` describes the three programs, the build, and the i3 setup.
- The dock groups open windows by program. Hovering a program icon slides that program's window list up above the icon, in the same way as the agent conversation lists.
- The dock has a Settings window. One option makes a conversation click raise the physical OpenIdea window of that conversation's project. The option is off until it is turned on, and it is stored in `~/.config/i3-dock/settings.json`.
- `docs/gtk-styles.md` compares GTK themes with a dark Finder glass look. MacTahoe dark with the blur variant is the closest maintained match, then WhiteSur dark with the glassy Files sidebar.

### Changed

- The dock centers its icons in a compact bar and gives the focused app a visible marker. Hover lists fit long labels to the available space and draw only the visible rows.
- The dock reuses its X11 shape while the layout is steady and refreshes its OpenIdea index when opening a conversation in OpenIdea.
- Dock icons for Claude, Codex, and Grok use the current product marks on a transparent background. Claude is the clay spark, Grok is the white logomark, and Codex is the white OpenAI blossom so the mark stays visible on the dark dock.
- Agent blocks on `i3-status-aibar` no longer append the limit reset time.
- Agents panel hides the inline schedule form behind **Schedule prompt**.
- Local picom fading was turned off in `~/.config/picom.conf` so workspace switches stay opaque.
- The dock bar, the hover lists, the Settings window, and the Agents window use a dark glass style: a translucent near-black fill, a thin light rim, and a soft shadow drawn by the program. Hovered rows are a slightly lighter translucent rounded rectangle.
- The dock bar and the hover lists use a light glass style: a translucent white fill, a bright rim, large rounded corners, and a soft shadow. Codex and Grok marks are drawn dark so they stay visible on the light bar. Settings and the Agents window stay dark glass.
- The dock bar and the hover lists blur the desktop behind the glass. The overlay keeps a bounding shape around the visible glass, so the empty band above the bar stays sharp.

### Fixed

- The `ai-tray-agents` tray icon re-docks after i3bar restarts, so i3 no longer tiles the orphaned 24×24 icon as an empty window.
- Dock overlay no longer asks the compositor for a drop shadow.
- Agents window keeps a minimum size of 640×440.
- Grok usage period `weekly` is shown as the `week` limit window.
- Hovering a dock agent icon no longer resizes the dock window, so the bar and the desktop around it stay still while the conversation list slides up.
