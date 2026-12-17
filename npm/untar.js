"use strict";
// Extract the ONE binary of a Tokenade release archive: `tokenade` or
// `tokenade.exe`, packed by scripts/ci/release.mjs as a ustar `.tar.gz`
// holding that single file. Nothing else is ever written — no directory, no
// link, no other name — so no archive can place a file outside `destDir`.
// Replaces the `tar` package, whose extraction rules (links, paths) are the
// part that kept drawing advisories and that this archive never needs.

const fs = require("node:fs");
const path = require("node:path");
const zlib = require("node:zlib");

const BINARIES = new Set(["tokenade", "tokenade.exe"]);
const BLOCK = 512;

// A NUL-terminated header field.
function field(header, start, len) {
	const nul = header.indexOf(0, start);
	const end = nul === -1 || nul > start + len ? start + len : nul;
	return header.toString("utf8", start, end);
}

function extractBinary(archivePath, destDir) {
	const tar = zlib.gunzipSync(fs.readFileSync(archivePath));
	let off = 0;
	let written = null;
	while (off + BLOCK <= tar.length) {
		const header = tar.subarray(off, off + BLOCK);
		if (header.every((b) => b === 0)) break; // end-of-archive marker
		const name = field(header, 0, 100).replace(/^\.\//, "");
		const prefix = field(header, 345, 155);
		const size = Number.parseInt(field(header, 124, 12).trim() || "0", 8);
		// '0' and NUL both mean "regular file"; every other type is skipped.
		const regular = header[156] === 0x30 || header[156] === 0;
		if (!Number.isSafeInteger(size) || size < 0) throw new Error("corrupt archive header");
		const start = off + BLOCK;
		if (start + size > tar.length) throw new Error("truncated archive");
		if (regular && prefix === "" && BINARIES.has(name)) {
			if (written) throw new Error("the archive holds the binary twice");
			written = path.join(destDir, name);
			fs.writeFileSync(written, tar.subarray(start, start + size), { mode: 0o755 });
		}
		off = start + Math.ceil(size / BLOCK) * BLOCK;
	}
	if (!written) throw new Error("the archive holds no tokenade binary");
	return written;
}

module.exports = { extractBinary };
