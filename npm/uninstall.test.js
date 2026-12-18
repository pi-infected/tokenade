"use strict";
// node --test npm/uninstall.test.js — npm's preuninstall: it asks the vendored
// binary to remove what it wired into the agents, and never fails the removal.
const test = require("node:test");
const assert = require("node:assert");
const fs = require("node:fs");
const os = require("node:os");
const path = require("node:path");
const { spawnSync } = require("node:child_process");

const posixOnly = { skip: process.platform === "win32" && "the fake binary is a shell script" };

function pkgCopy() {
	const dir = fs.mkdtempSync(path.join(os.tmpdir(), "tokenade-npm-uninstall-"));
	fs.copyFileSync(path.join(__dirname, "uninstall.js"), path.join(dir, "uninstall.js"));
	return dir;
}

const run = (dir) =>
	spawnSync(process.execPath, [path.join(dir, "uninstall.js")], { encoding: "utf8" });

test("the vendored binary is asked to uninstall itself, headless", posixOnly, () => {
	const dir = pkgCopy();
	const calls = path.join(dir, "calls");
	fs.mkdirSync(path.join(dir, "vendor"));
	const bin = path.join(dir, "vendor", "tokenade");
	fs.writeFileSync(bin, `#!/bin/sh\necho "$@" >> '${calls}'\n`, { mode: 0o755 });
	const r = run(dir);
	assert.strictEqual(r.status, 0, r.stderr);
	assert.strictEqual(fs.readFileSync(calls, "utf8"), "uninstall --headless\n");
});

test("no binary, or one that fails, still lets npm remove the package", posixOnly, () => {
	const none = pkgCopy();
	assert.strictEqual(run(none).status, 0);

	const broken = pkgCopy();
	fs.mkdirSync(path.join(broken, "vendor"));
	fs.writeFileSync(path.join(broken, "vendor", "tokenade"), "#!/bin/sh\nexit 7\n", { mode: 0o755 });
	assert.strictEqual(run(broken).status, 0);
});
