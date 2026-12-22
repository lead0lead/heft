# heft

heft shows what takes up space on your disks, as a map. It runs on Linux
and macOS.

![heft showing a home folder: Pictures, Videos, Downloads and the rest as cells around Home in the middle, colored by kind of file, with the panel on the right listing what Home holds](screenshot.png)

Most disk usage tools show one folder at a time, or a sunburst where
anything three levels down turns into slivers. heft draws the whole
folder tree in the hyperbolic plane instead: the folder you're looking
at sits large in the middle, and everything around it, its parents and
siblings included, stays on the map, getting smaller toward the rim.
Moving around is like moving around a map: drag it, throw it, click a
folder to glide there.

Each cell's angle is its share of the space, and its color is the kind
of file that fills it: video, images, audio, documents, archives, apps,
caches, trash or other. Folders take the color of what they mostly hold.

heft for Mac is an app of its own around the same map, and
[has a page of its own](macos.md). The other pages are about heft on
Linux:

- [Install](install.md) heft.
- [Getting around](getting-around.md): moving, gestures and keys.
- [Disks and paths](disks.md): other disks, and typing a path.
- [Making room](making-room.md): opening, moving to the trash, rescans.
- [Themes](themes.md): colors, fonts and base16 schemes.
- [Saved scans](saved-scans.md): scanning one machine, looking on another.
