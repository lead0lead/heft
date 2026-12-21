# Themes

Out of the box heft follows your desktop: light or dark, and its accent
color. For your own colors, write `~/.config/heft/theme.toml`. heft
reloads it as soon as it changes, so you can edit it with heft open.

```toml
dark = true
background = "#1e1e2e"
disk = "#181825"
accent = "#f5c2e7"
font = "Inter"

[categories]
video = "#f38ba8"
images = "#f9e2af"
```

Everything you leave out keeps heft's own value for light or dark. If
something in the file is wrong, heft says what at the bottom of the
window and keeps the last theme that worked.

## Starting from a base16 scheme

```toml
base16 = "~/.config/heft/catppuccin-mocha.yaml"
accent = "#cba6f7"
```

`base16` points to a [base16](https://github.com/tinted-theming/home)
scheme (YAML or JSON; base24 works too), and the other lines override it.
heft also watches the scheme file, so a tool that switches schemes by
rewriting it switches heft too. A relative path is taken from the folder
`theme.toml` is in.

## Everything you can set

| Key | What it colors |
|---|---|
| `dark` | `true` or `false`: whether this is a dark theme |
| `background` | The window around the disk |
| `disk` | The disk itself |
| `rim` | The disk's edge, lines and outlines |
| `gap` | The thin gaps between cells |
| `root` | The disc in the middle, and the disk picker's discs |
| `text` | Text |
| `text_muted` | Quieter text |
| `text_on_dark`, `text_on_light` | Labels on dark and light cells |
| `accent` | The crosshair, keyboard focus and selection |
| `used`, `free` | The rings in the disk picker |
| `folder_tint` | 0 to 1: how far folders fade toward the disk color |
| `font` | A font family, as fontconfig knows it |

Under `[categories]`: `video`, `images`, `audio`, `documents`,
`archives`, `apps`, `cache`, `trash` and `other`.

Colors are written `"#rrggbb"`. heft's own file-type colors were chosen
so that every pair stays apart for color-blind readers too; a theme of
your own may not, so check it if that matters to you.

While a `theme.toml` exists, heft uses it in place of following the
desktop's light or dark setting.
