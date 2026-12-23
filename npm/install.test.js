"use strict";
// node --test npm/install.test.js — the npm postinstall: what it accepts as a
// binary, which proxy it uses, when it retries, the manifest signature, and a
// whole install against a local release server (Linux: it packs /bin/true as
// the binary, and needs a POSIX `tar` and `gzip`).
const test = require("node:test");
const assert = require("node:assert");
const crypto = require("node:crypto");
const fs = require("node:fs");
const http = require("node:http");
const os = require("node:os");
const path = require("node:path");
const { spawn, spawnSync } = require("node:child_process");
const {
	looksLikeExecutable,
	proxyFor,
	redact,
	isRetryable,
	withRetry,
	verifyManifest,
} = require("./install.js");
const { rustTarget, platformPackageName, PACKAGE_BY_TARGET } = require("./platform.js");

const head = (...bytes) => Buffer.from([...bytes, 0, 0, 0, 0, 0, 0, 0, 0].slice(0, 8));

test("only a native executable of the platform passes", () => {
	assert.ok(looksLikeExecutable(head(0x7f, 0x45, 0x4c, 0x46), "linux"));
	assert.ok(looksLikeExecutable(head(0x4d, 0x5a), "win32"));
	assert.ok(looksLikeExecutable(head(0xcf, 0xfa, 0xed, 0xfe), "darwin"));
	// What a broken download really is: a script, an HTML error page, a
	// still-compressed archive, or another platform's binary.
	assert.ok(!looksLikeExecutable(head(0x23, 0x21), "linux"));
	assert.ok(!looksLikeExecutable(Buffer.from("<html>ab"), "linux"));
	assert.ok(!looksLikeExecutable(head(0x1f, 0x8b), "linux"));
	assert.ok(!looksLikeExecutable(head(0x4d, 0x5a), "linux"));
	assert.ok(!looksLikeExecutable(head(0x7f, 0x45, 0x4c, 0x46), "win32"));
});

function withEnv(vars, fn) {
	const saved = {};
	for (const k of Object.keys(vars)) {
		saved[k] = process.env[k];
		if (vars[k] === undefined) delete process.env[k];
		else process.env[k] = vars[k];
	}
	try {
		return fn();
	} finally {
		for (const k of Object.keys(saved)) {
			if (saved[k] === undefined) delete process.env[k];
			else process.env[k] = saved[k];
		}
	}
}

const NO_PROXY_ENV = {
	HTTPS_PROXY: undefined, https_proxy: undefined, HTTP_PROXY: undefined,
	http_proxy: undefined, ALL_PROXY: undefined, all_proxy: undefined,
	NO_PROXY: undefined, no_proxy: undefined,
};

test("the proxy follows the scheme, and NO_PROXY wins by domain suffix", () => {
	withEnv({ ...NO_PROXY_ENV, HTTPS_PROXY: "http://p:3128", HTTP_PROXY: "http://q:3128" }, () => {
		assert.strictEqual(proxyFor("https://github.com/x"), "http://p:3128");
		assert.strictEqual(proxyFor("http://github.com/x"), "http://q:3128");
	});
	withEnv({ ...NO_PROXY_ENV, ALL_PROXY: "http://all:1", NO_PROXY: "example.org, .github.com" }, () => {
		assert.strictEqual(proxyFor("https://objects.github.com/a"), null);
		assert.strictEqual(proxyFor("https://github.com/a"), null);
		assert.strictEqual(proxyFor("https://notgithub.com/a"), "http://all:1");
	});
	withEnv({ ...NO_PROXY_ENV, HTTPS_PROXY: "http://p:1", NO_PROXY: "*" }, () => {
		assert.strictEqual(proxyFor("https://github.com/a"), null);
	});
	withEnv(NO_PROXY_ENV, () => assert.strictEqual(proxyFor("https://github.com/a"), null));
});

test("a proxy's credentials never reach an error message", () => {
	assert.strictEqual(redact("http://user:secret@proxy:3128"), "http://***@proxy:3128/");
	assert.strictEqual(redact("http://proxy:3128"), "http://proxy:3128/");
	assert.strictEqual(redact("not a url"), "not a url");
});

test("a network error or a 5xx/429 is retried, a 4xx is not", async () => {
	const status = (n) => Object.assign(new Error(`HTTP ${n}`), { httpStatus: n });
	assert.ok(isRetryable(new Error("ECONNRESET")));
	assert.ok(isRetryable(status(503)) && isRetryable(status(429)));
	assert.ok(!isRetryable(status(404)) && !isRetryable(status(403)));

	let calls = 0;
	await assert.rejects(
		withRetry("t", async () => {
			calls++;
			throw status(404);
		}),
		/HTTP 404/,
	);
	assert.strictEqual(calls, 1, "a 404 is not asked twice");

	calls = 0;
	const v = await withRetry("t", async () => {
		calls++;
		if (calls === 1) throw new Error("ECONNRESET");
		return "ok";
	});
	assert.deepStrictEqual([v, calls], ["ok", 2]);
});

function keyPair() {
	const { publicKey, privateKey } = crypto.generateKeyPairSync("ed25519");
	const raw = publicKey.export({ format: "der", type: "spki" }).subarray(-32);
	return { hex: raw.toString("hex"), privateKey };
}
const sign = (bytes, privateKey) =>
	crypto.sign(null, bytes, privateKey).toString("base64url");

test("the manifest is parsed only under a valid signature of its exact bytes", () => {
	const { hex, privateKey } = keyPair();
	const bytes = Buffer.from(JSON.stringify({ version: "9.9.9", targets: {} }));
	withEnv({ TOKENADE_UPDATE_PUBKEY_HEX: hex }, () => {
		assert.strictEqual(verifyManifest(bytes, sign(bytes, privateKey)).version, "9.9.9");
		const tampered = Buffer.from(bytes.toString().replace("9.9.9", "6.6.6"));
		assert.throws(() => verifyManifest(tampered, sign(bytes, privateKey)), /does not verify/);
		assert.throws(() => verifyManifest(bytes, "AAAA"), /does not verify/);
	});
	// The real release key refuses a manifest signed by anyone else.
	withEnv({ TOKENADE_UPDATE_PUBKEY_HEX: undefined }, () => {
		assert.throws(() => verifyManifest(bytes, sign(bytes, privateKey)), /does not verify/);
	});
});

test("every published target maps to its platform package, and this machine has one", () => {
	for (const [target, pkg] of Object.entries(PACKAGE_BY_TARGET)) {
		assert.strictEqual(platformPackageName(target), pkg);
	}
	assert.throws(() => platformPackageName("riscv64-unknown-linux-gnu"), /no npm package/);
	assert.ok(PACKAGE_BY_TARGET[rustTarget()]);
});

// ── A whole install, against a release served from 127.0.0.1 ──────────────

const linuxOnly = { skip: process.platform !== "linux" && "packs /bin/true as the binary" };

function release(dir, { corruptSha = false, badSig = false } = {}) {
	const src = path.join(dir, "src");
	fs.mkdirSync(src);
	fs.copyFileSync("/bin/true", path.join(src, "tokenade"));
	const tar = path.join(dir, "tokenade.tar");
	for (const [cmd, args] of [
		["tar", ["--format=ustar", "-cf", tar, "-C", src, "tokenade"]],
		["gzip", ["-n", "-f", tar]],
	]) {
		const r = spawnSync(cmd, args, { encoding: "utf8" });
		assert.strictEqual(r.status, 0, r.stderr);
	}
	const archive = fs.readFileSync(`${tar}.gz`);
	const sha = crypto.createHash("sha256").update(archive).digest("hex");
	const { hex, privateKey } = keyPair();
	const manifest = Buffer.from(
		JSON.stringify({
			version: "9.9.9",
			targets: {
				[rustTarget()]: {
					// The cache-buster query the real manifest carries.
					url: "https://example.invalid/tokenade.tar.gz?b=1",
					sha256: corruptSha ? "0".repeat(64) : sha,
				},
			},
		}),
	);
	const files = {
		"/manifest.json": manifest,
		"/manifest.json.sig": Buffer.from(badSig ? sign(Buffer.from("other"), privateKey) : sign(manifest, privateKey)),
		"/tokenade.tar.gz": archive,
	};
	return { files, hex };
}

async function install({ corruptSha, badSig } = {}) {
	const dir = fs.mkdtempSync(path.join(os.tmpdir(), "tokenade-npm-install-"));
	// install.js writes ./vendor beside itself: run a copy of the package.
	const pkg = path.join(dir, "pkg");
	fs.mkdirSync(pkg);
	for (const f of ["install.js", "platform.js", "untar.js", "package.json"]) {
		fs.copyFileSync(path.join(__dirname, f), path.join(pkg, f));
	}
	const { files, hex } = release(dir, { corruptSha, badSig });
	const server = http.createServer((req, res) => {
		const body = files[req.url];
		res.writeHead(body ? 200 : 404);
		res.end(body || "");
	});
	await new Promise((r) => server.listen(0, "127.0.0.1", r));
	const base = `http://127.0.0.1:${server.address().port}`;
	try {
		const child = spawn(process.execPath, [path.join(pkg, "install.js")], {
			env: {
				...process.env,
				...Object.fromEntries(Object.keys(NO_PROXY_ENV).map((k) => [k, ""])),
				TOKENADE_DOWNLOADS_BASE: base,
				TOKENADE_UPDATE_PUBKEY_HEX: hex,
			},
		});
		let out = "";
		child.stdout.on("data", (d) => (out += d));
		child.stderr.on("data", (d) => (out += d));
		const code = await new Promise((r) => child.on("close", r));
		return { code, out, vendor: path.join(pkg, "vendor", "tokenade") };
	} finally {
		server.close();
	}
}

test("a signed release with a matching checksum installs a runnable binary", linuxOnly, async () => {
	const r = await install();
	assert.strictEqual(r.code, 0, r.out);
	assert.match(r.out, /tokenade 9\.9\.9 installed/);
	assert.ok(fs.statSync(r.vendor).mode & 0o111, "the binary is executable");
});

test("a checksum that does not match installs nothing", linuxOnly, async () => {
	const r = await install({ corruptSha: true });
	assert.strictEqual(r.code, 1, r.out);
	assert.match(r.out, /checksum mismatch/);
	assert.ok(!fs.existsSync(r.vendor));
});

test("a manifest whose signature does not verify installs nothing", linuxOnly, async () => {
	const r = await install({ badSig: true });
	assert.strictEqual(r.code, 1, r.out);
	assert.match(r.out, /signature does not verify/);
	assert.ok(!fs.existsSync(r.vendor));
});

// qcheck-test: family=functional covers=install/no_gatekeeper_bypass
// The installer uses the released binary as is. Stripping quarantine or
// ad-hoc re-signing a download is the Gatekeeper bypass macOS malware uses;
// antivirus engines flag an installer that does it, so it must not come back.
test("the installer never re-signs the binary or edits its extended attributes", () => {
	const src = fs.readFileSync(path.join(__dirname, "install.js"), "utf8")
		.split("\n")
		.filter((l) => !l.trim().startsWith("//"))
		.join("\n");
	for (const tool of ["xattr", "codesign", "com.apple.quarantine"])
		assert.ok(!src.includes(tool), `install.js runs ${tool}`);
});
