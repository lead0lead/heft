import { execFile, spawn } from "node:child_process";
import { createHash } from "node:crypto";
import { createReadStream, existsSync, openSync, statSync } from "node:fs";
import { homedir } from "node:os";
import { dirname, isAbsolute, resolve, sep } from "node:path";
import { promisify } from "node:util";
import { defineConfig, type Plugin } from "vite";

const repo = resolve(__dirname, "..");
const run = promisify(execFile);

/**
 * Development-only endpoints, so the prototype can do what the app will:
 *
 * GET  /api/scan?path=/some/dir  runs heft-scan and streams the JSON (`~` is home).
 * POST /api/act {action, path}   open, open-with, show, terminal, trash, restore.
 * GET  /api/thumb?path=/a/file   a preview: the desktop's cached thumbnail,
 *                                or for a plain image the image itself.
 *
 * The dev server listens on localhost only. Trash is limited to places a
 * person's own files live, and never their roots.
 */
function devApi(): Plugin {
  return {
    name: "heft-dev-api",
    configureServer(server) {
      server.middlewares.use("/api/scan", (req, res) => {
        const url = new URL(req.url ?? "", "http://localhost");
        let path = url.searchParams.get("path") ?? "";
        if (path === "~") path = homedir();
        if (!isAbsolute(path)) {
          res.statusCode = 400;
          res.end("path must be absolute");
          return;
        }
        const child = spawn("cargo", ["run", "-q", "--release", "-p", "heft-scan", "--", path], {
          cwd: repo,
          stdio: ["ignore", "pipe", "pipe"],
        });
        let errors = "";
        child.stderr.on("data", (d) => (errors += d));
        res.setHeader("Content-Type", "application/json");
        child.stdout.pipe(res);
        child.on("close", (code) => {
          if (code !== 0 && !res.headersSent) {
            res.statusCode = 500;
            res.end(errors);
          }
        });
        req.on("close", () => child.kill());
      });

      server.middlewares.use("/api/thumb", (req, res) => {
        const path = new URL(req.url ?? "", "http://localhost").searchParams.get("path") ?? "";
        const file = isAbsolute(path) ? previewFor(path) : undefined;
        if (!file) {
          res.statusCode = 404;
          res.end();
          return;
        }
        res.setHeader("Content-Type", file.type);
        res.setHeader("Cache-Control", "max-age=300");
        createReadStream(file.path).pipe(res);
      });

      server.middlewares.use("/api/act", (req, res) => {
        let body = "";
        req.on("data", (d) => (body += d));
        req.on("end", async () => {
          res.setHeader("Content-Type", "application/json");
          try {
            const { action, path } = JSON.parse(body) as { action: string; path: string };
            const valid = action === "restore" ? path.startsWith("trash:///") : isAbsolute(path);
            if (typeof path !== "string" || !valid) throw new Error("not a path heft can act on");
            const result = await act(action, path);
            res.end(JSON.stringify({ ok: true, ...result }));
          } catch (e) {
            res.statusCode = 400;
            res.end(JSON.stringify({ ok: false, error: (e as Error).message }));
          }
        });
      });
    },
  };
}

const uri = (path: string) => "file://" + path.split("/").map(encodeURIComponent).join("/");

/** Starts a desktop program and lets it run on its own. */
function launch(command: string, args: string[], cwd?: string) {
  spawn(command, args, { cwd, detached: true, stdio: "ignore" }).unref();
}

async function exists(command: string): Promise<boolean> {
  try {
    await run("sh", ["-c", `command -v "$0"`, command]);
    return true;
  } catch {
    return false;
  }
}

async function act(action: string, path: string): Promise<Record<string, unknown>> {
  switch (action) {
    case "open":
      launch("xdg-open", [path]);
      return {};

    case "open-with": {
      // The desktop portal's own "Open with" chooser. It takes the file as
      // a descriptor, which busctl passes on as fd 3.
      const fd = openSync(path, "r");
      const child = spawn(
        "busctl",
        ["--user", "call", "org.freedesktop.portal.Desktop", "/org/freedesktop/portal/desktop",
          "org.freedesktop.portal.OpenURI", "OpenFile", "sha{sv}", "", "3", "1", "ask", "b", "true"],
        { stdio: ["ignore", "ignore", "pipe", fd] },
      );
      let errors = "";
      child.stderr.on("data", (d) => (errors += d));
      const code: number = await new Promise((done) => child.on("close", done));
      if (code !== 0) throw new Error(errors.trim() || "the portal refused");
      return {};
    }

    case "show":
      // Opens the containing folder with the item selected, where the file
      // manager supports it; otherwise just the containing folder.
      try {
        await run("dbus-send", ["--session", "--type=method_call", "--dest=org.freedesktop.FileManager1",
          "/org/freedesktop/FileManager1", "org.freedesktop.FileManager1.ShowItems",
          `array:string:${uri(path)}`, "string:"]);
      } catch {
        launch("xdg-open", [dirname(path)]);
      }
      return {};

    case "terminal": {
      const dir = statSync(path).isDirectory() ? path : dirname(path);
      const candidates = [process.env.TERMINAL, "xdg-terminal-exec", "cosmic-term", "gnome-terminal", "kgx",
        "konsole", "xfce4-terminal", "alacritty", "kitty", "foot", "wezterm", "xterm"].filter(Boolean) as string[];
      for (const t of candidates) {
        if (await exists(t)) {
          launch(t, [], dir);
          return { terminal: t };
        }
      }
      throw new Error("no terminal found; set $TERMINAL");
    }

    case "trash": {
      refuseUnsafe(path);
      const before = new Set(await trashedFrom(path));
      await run("gio", ["trash", path]).catch((e) => {
        throw new Error(String(e.stderr || e.message).replace(/^gio: /, "").trim());
      });
      const after = await trashedFrom(path);
      return { trashed: after.find((u) => !before.has(u)) };
    }

    case "restore": {
      // Here `path` is the trash:/// entry that "trash" returned.
      await run("gio", ["trash", "--restore", path]).catch((e) => {
        throw new Error(String(e.stderr || e.message).replace(/^gio: /, "").trim());
      });
      return {};
    }
  }
  throw new Error(`unknown action ${action}`);
}

/**
 * The freedesktop thumbnail cache names a thumbnail after the MD5 of the
 * file's URI, escaped as GLib escapes it, in a folder per size. File
 * managers fill it as you browse, so most photos and PDFs already have one.
 */
function cachedThumbnail(path: string): string | undefined {
  const escaped = Array.from(new TextEncoder().encode(path))
    .map((b) => {
      const c = String.fromCharCode(b);
      return /[A-Za-z0-9\-_.!~*'()/:@&=+$,]/.test(c) ? c : `%${b.toString(16).toUpperCase().padStart(2, "0")}`;
    })
    .join("");
  const name = createHash("md5").update(`file://${escaped}`).digest("hex") + ".png";
  const dir = resolve(process.env.XDG_CACHE_HOME ?? resolve(homedir(), ".cache"), "thumbnails");
  for (const size of ["xx-large", "x-large", "large", "normal"]) {
    const candidate = resolve(dir, size, name);
    if (existsSync(candidate)) return candidate;
  }
  return undefined;
}

const IMAGE_TYPES: Record<string, string> = {
  jpg: "image/jpeg",
  jpeg: "image/jpeg",
  png: "image/png",
  webp: "image/webp",
  gif: "image/gif",
  avif: "image/avif",
  svg: "image/svg+xml",
};

function previewFor(path: string): { path: string; type: string } | undefined {
  const cached = cachedThumbnail(path);
  if (cached) return { path: cached, type: "image/png" };
  // A plain image the browser can show itself, if it's not huge.
  const type = IMAGE_TYPES[path.split(".").pop()?.toLowerCase() ?? ""];
  try {
    if (type && statSync(path).size < 25_000_000) return { path, type };
  } catch {
    // Gone or unreadable: no preview.
  }
  return undefined;
}

/** trash:// entries whose original location is `path`. */
async function trashedFrom(path: string): Promise<string[]> {
  const { stdout } = await run("gio", ["trash", "--list"]);
  return stdout
    .split("\n")
    .map((line) => line.split("\t"))
    .filter(([, orig]) => orig === path)
    .map(([entry]) => entry!);
}

/** The prototype only ever trashes inside the places people keep their own files. */
function refuseUnsafe(path: string) {
  const home = homedir();
  const roots = [home, "/mnt", "/media", "/run/media"];
  const inside = roots.some((r) => path.startsWith(r + sep));
  if (!inside) throw new Error("the prototype only moves things inside your home folder or a mounted drive");
  if (roots.includes(path) || path === `/run/media/${process.env.USER}`) throw new Error("that's a whole place, not an item");
}

export default defineConfig({ plugins: [devApi()] });
