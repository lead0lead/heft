// What kind of data takes up the space. Files are sorted into a few
// categories by extension (or by living inside a cache or the trash), and
// every folder knows how much of each it holds, which colors it and feeds
// the breakdown bar.

import type { TreeNode } from "./layout";

export const CATEGORIES = [
  { id: "video", label: "Video", color: "#c4553b" },
  { id: "images", label: "Images", color: "#d49a2a" },
  { id: "audio", label: "Audio", color: "#8a5fb0" },
  { id: "documents", label: "Documents", color: "#3f7fbf" },
  { id: "archives", label: "Archives & disk images", color: "#2f978a" },
  { id: "apps", label: "Apps, games & code", color: "#6b8f3a" },
  { id: "cache", label: "Caches", color: "#8f7b6a" },
  { id: "trash", label: "Trash", color: "#5d5d66" },
  { id: "other", label: "Other", color: "#a8a196" },
] as const;

export type Category = (typeof CATEGORIES)[number]["id"];
export type Breakdown = Record<Category, number>;

const EXTENSIONS: Record<string, Category> = {};
const add = (cat: Category, exts: string) => {
  for (const e of exts.split(" ")) EXTENSIONS[e] = cat;
};
add("video", "mp4 mkv mov avi webm m4v wmv flv mpg mpeg");
add("images", "jpg jpeg png gif webp heic heif avif raw cr2 cr3 nef arw dng tif tiff bmp svg psd xcf kra");
add("audio", "mp3 flac wav ogg oga opus m4a aac wma aiff");
add("documents", "pdf doc docx odt rtf txt md xls xlsx ods csv ppt pptx odp epub tex ipynb parquet");
add("archives", "zip tar gz tgz xz zst bz2 7z rar iso img dmg vdi vmdk qcow2 vhd vhdx deb rpm appimage");
add("apps", "pak so dll exe bin jar class o a wasm js mjs ts tsx css py pyc rs go c h cpp ctex foz godot map json");

const CACHE_DIRS = new Set([".cache", "cache", "cache2", "Cache", "caches", "shadercache", "thumbnails"]);

function categoryOfFile(name: string): Category {
  const dot = name.lastIndexOf(".");
  if (dot <= 0) return "other";
  return EXTENSIONS[name.slice(dot + 1).toLowerCase()] ?? "other";
}

const empty = (): Breakdown => ({
  video: 0,
  images: 0,
  audio: 0,
  documents: 0,
  archives: 0,
  apps: 0,
  cache: 0,
  trash: 0,
  other: 0,
});

const memo = new WeakMap<TreeNode, Breakdown>();

type Context = "cache" | "trash" | undefined;

function contextOf(node: TreeNode): Context {
  for (let n: TreeNode | undefined = node; n; n = n.parent) {
    if (n.k === "d" && n.n === "Trash") return "trash";
    if (n.k === "d" && CACHE_DIRS.has(n.n)) return "cache";
  }
  return undefined;
}

/** Bytes on disk per category, for any node. */
export function breakdown(node: TreeNode): Breakdown {
  return compute(node, contextOf(node));
}

function compute(node: TreeNode, context: Context): Breakdown {
  const cached = memo.get(node);
  if (cached) return cached;
  const result = empty();
  const children = node.k === "g" ? node.members : node.c;
  if (children && children.length) {
    for (const child of children) {
      let ctx = context;
      if (!ctx && child.k === "d") {
        if (child.n === "Trash") ctx = "trash";
        else if (CACHE_DIRS.has(child.n)) ctx = "cache";
      }
      const b = compute(child, ctx);
      for (const c of CATEGORIES) result[c.id] += b[c.id];
    }
  } else if (node.k !== "d") {
    result[context ?? categoryOfFile(node.n)] += node.s;
  }
  memo.set(node, result);
  return result;
}

export function dominant(node: TreeNode): { category: Category; share: number } {
  const b = breakdown(node);
  let best: Category = "other";
  let total = 0;
  for (const c of CATEGORIES) {
    total += b[c.id];
    if (b[c.id] > b[best]) best = c.id;
  }
  return { category: best, share: total > 0 ? b[best] / total : 0 };
}

export const colorOf = (category: Category): string => CATEGORIES.find((c) => c.id === category)!.color;
