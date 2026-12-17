"use strict";
// node --test npm/untar.test.js — needs a POSIX `tar` and `gzip` to build the archives.
const test = require("node:test");
const assert = require("node:assert");
const fs = require("node:fs");
const os = require("node:os");
const path = require("node:path");
const { spawnSync } = require("node:child_process");
const { extractBinary } = require("./untar.js");

function run(cmd, args, cwd) {
	const r = spawnSync(cmd, args, { cwd, encoding: "utf8" });
	assert.strictEqual(r.status, 0, `${cmd} ${args.join(" ")}: ${r.stderr}`);
}

// Pack `entries` of `src` the way scripts/ci/release.mjs does (ustar, gzip).
function pack(src, entries, out) {
	run("tar", ["--format=ustar", "-cf", `${out}.tar`, "-C", src, ...entries]);
	run("gzip", ["-n", "-f", `${out}.tar`]);
	return `${out}.tar.gz`;
}

function scratch() {
	return fs.mkdtempSync(path.join(os.tmpdir(), "tokenade-untar-"));
}

test("the release archive's single binary comes out whole and executable", () => {
	const dir = scratch();
	const src = path.join(dir, "src");
	fs.mkdirSync(src);
	const body = Buffer.alloc(70_000, 7); // spans several 512-byte blocks
	fs.writeFileSync(path.join(src, "tokenade"), body);
	const archive = pack(src, ["tokenade"], path.join(dir, "rel"));
	const dest = path.join(dir, "vendor");
	fs.mkdirSync(dest);
	const out = extractBinary(archive, dest);
	assert.strictEqual(out, path.join(dest, "tokenade"));
	assert.ok(fs.readFileSync(out).equals(body));
	if (process.platform !== "win32") assert.ok(fs.statSync(out).mode & 0o100);
});

test("links, paths and other names in the archive are never written", () => {
	const dir = scratch();
	const src = path.join(dir, "src");
	fs.mkdirSync(path.join(src, "sub"), { recursive: true });
	fs.writeFileSync(path.join(src, "tokenade"), "bin");
	fs.writeFileSync(path.join(src, "sub", "tokenade"), "nested");
	fs.writeFileSync(path.join(src, "notes.txt"), "other");
	fs.symlinkSync("/etc/passwd", path.join(src, "link"));
	const archive = pack(src, ["link", "notes.txt", "sub", "tokenade"], path.join(dir, "hostile"));
	const dest = path.join(dir, "vendor");
	fs.mkdirSync(dest);
	extractBinary(archive, dest);
	assert.deepStrictEqual(fs.readdirSync(dest), ["tokenade"]);
	assert.strictEqual(fs.readFileSync(path.join(dest, "tokenade"), "utf8"), "bin");
});

test("an archive without the binary is refused", () => {
	const dir = scratch();
	const src = path.join(dir, "src");
	fs.mkdirSync(src);
	fs.writeFileSync(path.join(src, "README"), "no binary");
	const archive = pack(src, ["README"], path.join(dir, "empty"));
	const dest = path.join(dir, "vendor");
	fs.mkdirSync(dest);
	assert.throws(() => extractBinary(archive, dest), /no tokenade binary/);
	assert.deepStrictEqual(fs.readdirSync(dest), []);
});

test("a truncated archive is refused", () => {
	const dir = scratch();
	const src = path.join(dir, "src");
	fs.mkdirSync(src);
	fs.writeFileSync(path.join(src, "tokenade"), Buffer.alloc(4096, 1));
	const archive = pack(src, ["tokenade"], path.join(dir, "cut"));
	const zlib = require("node:zlib");
	const tar = zlib.gunzipSync(fs.readFileSync(archive));
	fs.writeFileSync(archive, zlib.gzipSync(tar.subarray(0, 512 + 1000)));
	assert.throws(() => extractBinary(archive, path.join(dir)), /truncated/);
});
