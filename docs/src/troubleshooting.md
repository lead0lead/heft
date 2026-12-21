# Troubleshooting

**The window stays empty, or heft stops right away.** heft draws the map
on the GPU with compute shaders. It needs Vulkan, or OpenGL with compute
shaders; very old GPUs and some virtual machines have neither. Run
`heft` from a terminal to see the error.

**Everything is very slow.** heft may be drawing on the CPU (llvmpipe),
which happens in virtual machines and remote sessions. It works, but
moving around isn't smooth.

**"Open with" does nothing.** It uses the XDG desktop portal's app
chooser. Check that `xdg-desktop-portal` and a backend for your desktop
are installed.

**heft won't move something to the trash.** heft only uses the trash
inside your home folder and mounted drives, never for a whole drive, and
not for system folders. The message at the bottom says why.

**Some folders show "Some contents couldn't be read".** heft couldn't
open them, usually for lack of permission, so their sizes are lower than
they really are.

**A folder from another drive shows as an empty gray cell.** heft stays
on the filesystem of the place it scans, like `du -x`. Open the other
drive from the disk picker to see what's on it.
