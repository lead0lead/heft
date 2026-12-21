import { spawn } from "node:child_process";
import { homedir } from "node:os";
import { isAbsolute, resolve } from "node:path";
import { defineConfig, type Plugin } from "vite";

const repo = resolve(__dirname, "..");

/**
 * GET /api/scan?path=/some/dir runs heft-scan on it and streams the JSON
 * back, so the prototype can open disks the way the app will. `path=~` is
 * the home folder. Development only: the dev server listens on localhost.
 */
function scanApi(): Plugin {
  return {
    name: "heft-scan-api",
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
    },
  };
}

export default defineConfig({ plugins: [scanApi()] });
