# Decisions

## Workspace

The repository is one Cargo workspace. Each program is a binary crate. Shared behavior lives in library crates so the dock, the tray, and the status bar do not copy session, limit, or translation code.

| Crate | Role |
| --- | --- |
| `agents` | Read Claude, Codex, and Grok sessions and limit windows; deliver prompts |
| `glass` | Shared dark glass colors, window fill, and soft shadow for the graphical programs |
| `schedule` | Persist and run delayed prompts and sleep-after-finish |
| `tray` | Agent panel, XEmbed tray icon, scheduler runtime |
| `i18n` | GNU Gettext lookup for the graphical programs |
| `status` | System collectors, agent status context, Rhai rendering |
| `dock` | Binary `i3-dock` |
| `ai-tray-agents` | Binary `ai-tray-agents` |
| `i3-status-aibar` | Binary `i3-status-aibar` |

Program names are `i3-dock`, `ai-tray-agents`, and `i3-status-aibar`.

## Graphical programs

`i3-dock` is an auto-hiding bottom overlay for i3 windows. It also shows Claude, Codex, and Grok icons and reuses the tray runtime from crate `tray`. Those icons are transparent PNGs in `crates/dock/assets`, rasterized from the official marks: the Claude spark, the OpenAI blossom, and the Grok logomark. Codex and Grok marks are white in the asset files. The light dock tints those two marks dark so they stay visible on the bar.

The dock window keeps a fixed size and position, tall enough for the bar and the tallest conversation or window list. The bar slides up inside that window over about 220 ms when the pointer reaches the bottom edge, and slides back after the pointer leaves. Open windows are grouped by `WM_CLASS`, then by instance, then by title. Each program has one icon. A group with more than one window shows the count on the icon. Hovering a program icon slides that program's window list up above the icon. Hovering an agent icon slides a conversation list up above that icon. Both lists use the same panel: a rounded body, a header, and a caret pointing at the icon. The conversation list shows the newest conversations first. The window list shows each window title and workspace, and marks the focused window. A list stays open while the pointer is on the icon or the list. A click on a program icon focuses the focused window in that group, or the first window. A click on a window in the list focuses that window. A click on an agent icon opens the Agents window filtered to that provider. A click on a conversation opens that Agents window too, unless Settings turns on OpenIdea focus. Then the dock looks up the conversation in OpenIdea task files, matching `sessionId` and reading only the file prefix before `entries`, and focuses the physical OpenIdea window whose project is that task's `projectRoot`. Window titles follow the project folder name, and `window-groups.json` says which projects share a window. If that window is already open, i3 focuses it. If it is not open, the dock asks the running OpenIdea to open the project path, which raises the operating-system window. The click does not select the conversation inside OpenIdea. A conversation with no OpenIdea task still opens the Agents window. The Settings button sits at the right end of the bar. The setting lives in `~/.config/i3-dock/settings.json` and starts off. The X11 input shape covers the bar and the open list, so the transparent area beside the list still passes clicks through. The window itself does not move or resize while the list opens, which keeps the desktop around the bar still.

`ai-tray-agents` is the standalone tray entry and Agents window. The XEmbed icon stays unmapped until the tray embeds it, uses override-redirect so i3 does not tile it, and docks again when i3bar recreates the tray. The panel is a compact table. Prompt scheduling and sleep-after-finish open from buttons, not from a permanent form under the list.

Both graphical programs use eframe/egui with the glow backend on X11. User-visible strings go through GNU Gettext. Default languages are English, Polish, and German.

The dock bar and the hover lists use the light glass style in crate `glass`: a translucent white fill, a bright rim, large rounded corners, and a soft shadow drawn by the program. Labels on those surfaces are dark. Settings and the Agents window keep the dark glass style: a translucent near-black fill with a thin light rim. The dock overlay keeps the compositor shadow off. The overlay window stays a fixed size. Picom blurs the whole window rectangle, including transparent pixels, so the dock sets an XShape bounding region that follows the rounded bar and the open list. A picom rule after the `_GTK_FRAME_EXTENTS` rule enables background blur for class `i3-dock`. The empty band above the bar stays sharp. Settings and the Agents window fill their client area with dark translucent glass.

## Install and packaging

`make install` writes to `~/.local` unless `PREFIX` is set. Package builds pass `PREFIX=/usr` and `DESTDIR`.

CI builds and tests the workspace with `--locked`. The Arch package is built from `PKGBUILD`. AUR updates go over SSH. There is no AUR HTTP API key upload. The PKGBUILD URL stays a placeholder until a real GitHub repository exists.

## Status bar

The current i3 bar runs `status_command` under i3bar. `i3status` auto-detects the i3bar JSON protocol there and colors blocks with `#00FF00`, `#FFFF00`, and `#FF0000`. `i3-status-aibar` does the same when stdout is not a terminal. A terminal `--once` run still prints one plain line.

The default line keeps the current modules and order:

`ipv6`, `wireless _first_`, `ethernet _first_`, `battery all`, `disk /` available space, 1-minute load, memory used, memory available, local time.

Memory used follows the i3status 2.15 classical method: `MemTotal - MemFree - Buffers - Cached`. Memory available is `MemAvailable`. Sizes use IEC GiB with one decimal, matching the live i3status output.

Agent blocks come first. Claude and Codex show the 5-hour and week windows. Grok shows the week window. The default text is `Claude 5h(30%), 1w(10%)`, then the count of Running or Waiting sessions. Reset times stay available to scripts as `window.reset` and are left out of the default line. Each percentage is green below 70%, orange from 70%, and red from 90%. Those colors use Pango markup so the rest of the block stays the bar's normal text color.

Agent data is loaded in crate `agents`. Limit and session reads, including `grok usage --json`, run in a background thread every 30 seconds so the 5-second bar tick stays cheap. The first bar line can appear before that snapshot arrives.

i3 starts `status_command` with a short `PATH` that often omits `~/.local/bin`. Crate `agents` therefore resolves `claude`, `codex`, and `grok` from `PATH` and then from `~/.local/bin`, `~/.grok/bin`, and `~/.cargo/bin`.

## Rhai customization

Rendering and templating are a Rhai script, not a second config language. `render(ctx)` returns a string, a block map, or an array of those. A block map can set `text` or `full_text`, plus optional `color`, `name`, and `markup`. Plain output joins block texts with ` | ` and strips Pango tags.

`ctx` exposes `agents`, `ipv6`, `wireless`, `ethernet`, `battery`, `disk`, `load`, `memory`, `memory_used`, `memory_available`, `time`, `ipv6_ok`, `wireless_ok`, `ethernet_ok`, `load_value`, and `memory_available_gib`. Each agent has `name`, `active`, `detail`, and `windows` with `name`, `used`, `used_text`, and `reset`.

The default script colors IPv6, wireless, and ethernet green or red, colors load red above 5, and colors memory yellow below 1 GiB available, matching `/etc/i3status.conf` and i3status defaults. Agent percentages use green, orange, and red as described above.

`template(text, map)` replaces `{key}` placeholders.

The binary uses the built-in default script unless `--script PATH` is given or `~/.config/i3-status-aibar/status.rhai` exists. The installed example is `share/i3-status-aibar/status.rhai`. The status bar keeps the English i3status phrases (`no IPv6`, `W: down`, `No battery`) so the default line stays the same as the current bar. Gettext stays with the graphical programs.

## Documentation

User-facing project history goes in `CHANGELOG.md`. Lasting design choices go in this file. `README.md` is the short guide for building, installing, and starting the programs. `docs/gtk-styles.md` records GTK themes that come closest to the dark glass look. These files are updated with the code, including earlier work that landed before they existed.
