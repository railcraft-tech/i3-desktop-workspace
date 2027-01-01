# GTK styles close to dark Finder glass

This note compares GTK themes with the dark Finder look used as the reference for the dock: a near-black translucent panel, the wallpaper still visible through it, a thin light rim, large rounded corners, muted gray secondary labels, white primary text, and a selected row drawn as a slightly lighter translucent rounded rectangle.

The machine this was checked on runs i3 on X11, picom 13, GTK 3.24, GTK 4.24, and libadwaita 1.10. The current GTK theme is `Sweet-Dark`. Installed themes are Adwaita, Adwaita-dark, and Sweet-Dark. None of the themes below is installed. Sweet-Dark is a dark Material theme. It does not draw Finder glass.

A GTK theme can tint windows and round controls. The frosted look in the reference also needs the compositor to blur what sits behind a translucent window. On GNOME that job is usually done by the Blur my Shell extension. This session is i3, so the matching compositor path is picom background blur. Blur my Shell does not apply here.

libadwaita applications ignore the GTK 3 theme name. A theme reaches Files, Settings, and other libadwaita apps only when its installer writes or links files into `~/.config/gtk-4.0`. That link pins one theme for those apps.

## Closest matches

| Rank | Theme | Why it is close | What still differs |
| --- | --- | --- | --- |
| 1 | MacTahoe, dark, blur variant | Current macOS window language: dark translucent surfaces, large corners, sidebar and content split like recent Finder. The `-b` blur variant is the most transparent of the maintained macOS themes. | Built for GNOME and Blur my Shell. Popup menus in the blur variant become nearly clear, because that extension does not blur menus. |
| 2 | WhiteSur, dark, normal opacity, Nautilus `glassy` | The established macOS Big Sur theme. `-o normal` keeps translucent surfaces, `--darker` deepens the dark variant, and `-N glassy` makes the Files sidebar the closest public match to a Finder sidebar. | Big Sur shapes, not the newer Tahoe glass. The glassy sidebar is a Nautilus style, not a fully transparent window. |
| 3 | WhiteSur-Glassy, tinted | Window surfaces use one dark tint, `rgba(28, 28, 30, 0.75)`, and keep text and controls opaque. That tint is the same idea as the reference panel. | A small repository created in October 2026, with no stars and no releases at the time of this note. It expects GNOME and Blur my Shell. Treat it as an experiment, not as the theme to rely on. |
| 4 | Orchis dark with the `macos` tweak | Dark GTK theme with optional transparency, rounded corners, and macOS traffic-light buttons. Available from the Arch `extra` repository as `orchis-theme`. | Material Design first. The macOS tweak changes the window buttons. It does not turn Orchis into Finder glass. |

MacTahoe is the closest maintained theme to the reference screenshot. WhiteSur dark with the glassy Files sidebar is the safer second choice, because it has been maintained for years and its translucent dark sidebar is well known. WhiteSur-Glassy matches the tint most literally, and it is the least established of the four.

## Install notes

These commands are for trying a theme. They were not run on this machine, and the current `Sweet-Dark` setting was left unchanged.

MacTahoe dark with the blur variant, from source:

```sh
git clone https://github.com/vinceliuice/MacTahoe-gtk-theme.git --depth=1
cd MacTahoe-gtk-theme
./install.sh -c dark -b -l
```

`-c dark` selects the dark variant. `-b` selects the more transparent blur variant. `-l` links the theme into `~/.config/gtk-4.0` for libadwaita. On GNOME the blur variant also wants Blur my Shell. On this i3 session, picom blur is the compositor piece, and the blur variant can still make menus too transparent.

The Arch package is `mactahoe-gtk-theme` in the AUR. The packaged theme may not expose every installer flag. The source install above is the one that selects the blur variant.

WhiteSur dark, translucent, glassy Files sidebar:

```sh
git clone https://github.com/vinceliuice/WhiteSur-gtk-theme.git --depth=1
cd WhiteSur-gtk-theme
./install.sh -c dark -o normal -N glassy --darker -l
```

`-o normal` keeps the translucent variant rather than the solid one. `--darker` selects the deeper dark colors. `-N glassy` selects the translucent Files sidebar. The AUR packages are `whitesur-gtk-theme` and the newer `whitesur-gtk-theme-git`. The stable AUR package has lagged upstream.

WhiteSur-Glassy tinted:

```sh
git clone https://github.com/0xM4lik/WhiteSur-Glassy.git
cd WhiteSur-Glassy
./install.sh --theme --tinted
```

The tinted variant paints the root surface with `rgba(28, 28, 30, 0.75)` and leaves inner views transparent so the tint is not stacked. The project documents this together with Blur my Shell. Without a compositor blur, the same CSS is a dark transparent wash.

Orchis dark with macOS buttons, from the Arch repository:

```sh
sudo pacman -S orchis-theme
```

The upstream installer form of the same idea is `./install.sh -c dark --tweaks macos -l`. Orchis is the easiest of these themes to install on this machine, and it is the furthest from the Finder glass reference.

After a theme is installed, GTK 3 reads `gtk-theme-name` from `~/.config/gtk-3.0/settings.ini` or from `gsettings`. This machine currently sets `gtk-theme-name=Sweet-Dark` in that file, written by lxqt-config-appearance.

## What to expect on i3

- A translucent GTK theme without picom blur shows the sharp wallpaper and the windows behind it. The reference screenshot shows those shapes softened.
- picom on this machine blurs the background of `i3-dock`. Other windows stay unblurred. The sample rules turn blur off for windows that set `_GTK_FRAME_EXTENTS`, and the dock sets that property, so the dock rule comes after those rules.
- i3 draws its own window borders. Traffic-light buttons from a GTK theme appear in client-side decorations, and many X11 apps keep the i3 title bar.
- libadwaita, Flatpak, and Snap apps need their own theme install or override. A theme that looks right in a GTK 3 dialog can stay Adwaita in Files.

## Sources

- MacTahoe: https://github.com/vinceliuice/MacTahoe-gtk-theme
- WhiteSur: https://github.com/vinceliuice/WhiteSur-gtk-theme
- WhiteSur-Glassy: https://github.com/0xM4lik/WhiteSur-Glassy
- Orchis: https://github.com/vinceliuice/Orchis-theme
- Arch packages checked: `orchis-theme` in `extra`, `mactahoe-gtk-theme`, `whitesur-gtk-theme`, `whitesur-gtk-theme-git`
