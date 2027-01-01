# ui-workspace

Desktop tools for i3: a bottom dock, a tray for Claude, Codex, and Grok sessions, and a status bar that replaces `i3status`.

The programs are `i3-dock`, `ai-tray-agents`, and `i3-status-aibar`. They share session, schedule, tray, and translation crates in this repository.

## Programs

`i3-dock` is an auto-hiding overlay at the bottom of the screen. Move the pointer to the bottom edge to slide the bar up. The dock centers a compact bar that grows with the number of open programs. The bar and hover lists use a light glass style with a translucent fill, a bright rim, and a blur of the desktop behind the glass. Settings and the Agents window use a dark glass style. The bar groups open windows by program and shows Claude, Codex, and Grok icons, plus a Settings button. Hover a program icon to slide that program's window list up above the icon. Hover an agent icon to slide that agent's conversation list up above the icon. Click a program icon to focus its current window, or click a window in the list to focus that window. Click an agent icon to open the Agents window filtered to that provider. Click a conversation to open that same Agents window. Settings can change a conversation click so it raises the physical OpenIdea window of that conversation's project. The conversation inside OpenIdea stays as it is. The setting is stored in `~/.config/i3-dock/settings.json`.

`ai-tray-agents` puts an icon in the i3bar tray and opens the Agents window. The window lists conversations, usage limits, and scheduled jobs. From there you can schedule a prompt for a time or for the next limit refresh, and schedule sleep after the selected conversations finish. `ai-tray-agents --show` opens the window at startup.

`i3-status-aibar` prints the status line for i3bar. The left side shows Claude, Codex, and Grok limit usage and the number of active sessions, for example `Claude 5h(30%), 1w(10%)`. Percentages are green below 70%, orange from 70%, and red from 90%. The rest of the line follows the usual `i3status` modules: IPv6, wireless, ethernet, battery, disk, load, memory, and time. Under i3bar the program speaks the i3bar JSON protocol. In a terminal, `--once` prints one plain line.

## Requirements

- i3 on X11
- A compositor that supports transparent windows, such as picom, for the dock overlay. Background blur of the dock needs picom with blur enabled for class `i3-dock`. The dock sets `_GTK_FRAME_EXTENTS`, and the sample picom rules turn blur off for that property, so the dock rule has to come later.
- Rust and Cargo
- GNU Gettext (`msgfmt`)
- X11 development libraries used by the graphical programs
- `claude`, `codex`, and `grok` on `PATH`, or in `~/.local/bin`, `~/.grok/bin`, or `~/.cargo/bin`, when you want session and limit data

## Build and install

```sh
make
make install
```

`make install` writes binaries to `~/.local/bin`, translations to `~/.local/share/locale`, and the default status script to `~/.local/share/i3-status-aibar/status.rhai`. Set `PREFIX` to install somewhere else. `PREFIX=/usr` is the package layout.

```sh
make PROFILE=debug
make uninstall
```

## i3 setup

Point the bar at the status program and start the dock and tray with the session:

```
bar {
    status_command ~/.local/bin/i3-status-aibar
}

exec --no-startup-id ~/.local/bin/i3-dock
exec --no-startup-id ~/.local/bin/ai-tray-agents
```

Reload i3 after changing `status_command`. If the status process is still the previous binary, stop it and reload again so i3bar starts the new one.

## Status bar script

The default renderer is built into `i3-status-aibar`. Copy `crates/status/default.rhai` to `~/.config/i3-status-aibar/status.rhai` to change the line. The file is reloaded when it changes. `--script PATH` selects another script.

`render(ctx)` returns the blocks of the status line. A block can set `text` or `full_text`, plus optional `color`, `name`, and `markup`. `template(text, map)` fills `{key}` placeholders.

## Translations

The graphical programs use GNU Gettext. English, Polish, and German catalogs are in `po/`. The text domain is `ui-workspace`. The status bar keeps the English `i3status` phrases so the default line stays the same as the usual bar.

## Documentation

- `CHANGELOG.md` records user-facing changes.
- `decisions.md` records the lasting design choices.
- `docs/gtk-styles.md` compares GTK themes with the dark glass look.

## License

MIT. See `LICENSE`.
