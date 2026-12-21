# Saved scans

`heft-scan` scans a folder without a window and writes what it found as
JSON. That's handy for a server, or any machine without a desktop:

```sh
heft-scan -o scan.json /srv
```

Copy `scan.json` to a machine with heft and open it there:

```sh
heft scan.json
```

heft shows the scan as it was saved, with the disks of the machine it
came from in the disk picker. Those disks weren't scanned with it, so
they can't be opened, and rescans are off: everything else works,
including the panel and the hover details.

By default `heft-scan` stays on the filesystem it starts on, as heft
does; `--cross-mounts` also scans folders on other filesystems.
