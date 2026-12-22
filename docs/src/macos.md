# heft for Mac

heft for Mac is an app of its own, with the same map. It needs macOS 14
or later and runs on Macs with Apple silicon and with Intel.

![heft for Mac showing a made-up home folder: the map on the left, and an inspector on the right with its size and the kinds of files in it](macos.png)

## Install

1. Download `heft-<version>-macos.dmg` from the
   [releases](https://github.com/lead0lead/heft/releases), open it, and
   drag heft to Applications.
2. Open heft. macOS says it can't check it for malware, because heft
   isn't registered with Apple, which costs a yearly fee. Click **Done**.
3. Open **System Settings > Privacy & Security**, scroll down to the
   message about heft, and click **Open Anyway**. The button is there for
   about an hour after you tried to open heft.
4. Confirm with your password or Touch ID.

That's only needed once. The `.sha256` file next to the download lets you
check that it arrived as it was published:

```sh
cd ~/Downloads && shasum -a 256 -c heft-*-macos.dmg.sha256
```

## Access to your files

macOS keeps apps out of parts of your disk, such as Mail, Messages and
backups, until you allow it. heft asks for Full Disk Access when it first
opens, so its numbers are complete. Without it heft still works, and
marks the folders it couldn't read. You can change this at any time in
**System Settings > Privacy & Security > Full Disk Access**.

heft sends nothing about your files anywhere. The only thing it goes
online for is checking for updates.

## Updates

heft looks for new versions by itself and offers to install them. To look
now, choose **heft > Check for Updates…**; to turn it off, use
**Settings**. Updates are signed, and heft only installs ones signed with
its own key.

## Getting around

| | |
|---|---|
| Drag, or scroll with two fingers | Move around the map |
| Click | Go to a folder or file |
| Pinch | Go in or out, as far as your fingers do |
| Double-tap with two fingers | Go in, or back out |
| <kbd>↑</kbd> <kbd>↓</kbd> | The folder around this one, the largest one inside |
| <kbd>←</kbd> <kbd>→</kbd> | The next folder around, or the next disk |
| <kbd>Space</kbd> | Quick Look |
| <kbd>Return</kbd> or <kbd>⌘O</kbd> | Open |
| <kbd>⌘[</kbd> <kbd>⌘]</kbd> | Back, forward |
| <kbd>⇧⌘C</kbd> | All disks |
| <kbd>⇧⌘G</kbd> | Go to a folder by its path |
| <kbd>⌘R</kbd> | Rescan |
| <kbd>⌘⌫</kbd> | Move to the Trash, after asking |
| <kbd>⌘Z</kbd> | Put it back |
| <kbd>⌥⌘I</kbd> | Show or hide the inspector |

The crosshair in the middle marks what the inspector and the menus are
about. Right-click any cell for the same commands on that one.

Apps, photo libraries and other packages are shown as one file, as in the
Finder. **Settings > Look inside apps and libraries** changes that.

## Colors

heft follows the system's light or dark appearance and accent color.
**Settings > Map colors** takes a [base16](https://github.com/tinted-theming/home)
scheme file for the map, and reloads it when it changes.

## Saved scans

**File > Save Scan As…** writes the scan as a file you can open on
another computer, on Linux too, and **File > Open Folder or Scan…** opens
one. The file has the names and sizes of everything in the scan, so think
about who you send it to.

## If something's off

- **There's no Open Anyway button.** Open heft once more, click Done, and
  look again: the button only shows for a while after macOS stopped it.
- **Some folders couldn't be read.** Give heft Full Disk Access, as
  above. If it's on already, turn it off and on again and reopen heft.
- **The total is less than what the Finder says is used.** Snapshots, the
  system's own data and other people's home folders count for the disk,
  but heft can't look into them.

Anything else: [open an issue](https://github.com/lead0lead/heft/issues).

## Remove heft

Drag heft from Applications to the Trash.
