import fs from "node:fs";

// Extend the pinned protocol package at bundle time so discovery, the ATK
// client's collection check, and matrix reads all see the same product.
export const mad60Product = {
  name: "mad60-product",
  setup(build) {
    build.onLoad({ filter: /keyboard-protocol[\\/]dist[\\/]atk[\\/]products\.js$/ }, ({ path }) => {
      const source = fs.readFileSync(path, "utf8");
      if (/productId:\s*0x105d\b/i.test(source)) return;
      const marker = "export const ATK_KEYBOARDS = [";
      if (!source.includes(marker)) throw new Error("Review the MAD60 product registration for this protocol version.");
      const product = '{ productId: 0x105d, name: "MADLIONS MAD60 HE", rows: 5, cols: 14, group: null },';
      return { contents: source.replace(marker, marker + "\n    " + product), loader: "js" };
    });
  },
};
