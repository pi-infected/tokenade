"use strict";
// node dashboard_harness.js <dashboard.html> [lang]
//
// Runs the dashboard's own script, as `tokenade dashboard --html` wrote it,
// against a minimal DOM, then drives it the way a reader does — every range,
// every granularity, every tab — and prints what it rendered as JSON. Any
// exception the page would have thrown in a browser exits non-zero with its
// stack. Driven by the `e2e_dashboard_page_renders_every_view` test, which
// builds the page from a seeded ledger with the real binary.
const fs = require("node:fs");
const vm = require("node:vm");

const [file, lang = "en"] = process.argv.slice(2);
const html = fs.readFileSync(file, "utf8");
const payload = html.match(/<script id="data" type="application\/json">([\s\S]*?)<\/script>/)[1];
const scripts = [...html.matchAll(/<script>([\s\S]*?)<\/script>/g)].map((m) => m[1]);
if (scripts.length !== 1) throw new Error(`expected one inline script, found ${scripts.length}`);

// ── a DOM just wide enough for this page ───────────────────────────────────
function element(id) {
	const listeners = {};
	const classes = new Set();
	const el = {
		id,
		innerHTML: "",
		textContent: "",
		title: "",
		value: "",
		hidden: false,
		style: {},
		dataset: {},
		children: [],
		scrollTop: 0,
		scrollHeight: 0,
		clientHeight: 400,
		clientWidth: 900,
		offsetWidth: 900,
		classList: {
			add: (c) => classes.add(c),
			remove: (c) => classes.delete(c),
			contains: (c) => classes.has(c),
			toggle: (c, on) => {
				const want = on === undefined ? !classes.has(c) : on;
				if (want) classes.add(c);
				else classes.delete(c);
				return want;
			},
		},
		addEventListener: (ev, fn) => (listeners[ev] = listeners[ev] || []).push(fn),
		fire: (ev, arg = {}) => (listeners[ev] || []).forEach((fn) => fn({ target: el, preventDefault() {}, ...arg })),
		setAttribute: (k, v) => (el[k] = v),
		getAttribute: (k) => el[k],
		appendChild: (c) => el.children.push(c),
		insertBefore: (c) => el.children.push(c),
		removeChild: () => {},
		remove: () => {},
		insertAdjacentHTML: (_, s) => (el.innerHTML += s),
		// `lazyTable` writes its rows into the `<tbody>` it just created: the
		// rows land before that tbody's end in the host's markup.
		querySelector: (sel) =>
			sel === "tbody" && el.innerHTML.includes("</tbody>")
				? {
						insertAdjacentHTML: (_, rows) => {
							el.innerHTML = el.innerHTML.replace("</tbody>", `${rows}</tbody>`);
						},
					}
				: null,
		querySelectorAll: () => [],
		closest: () => null,
		getBoundingClientRect: () => ({ left: 0, top: 0, width: 900, height: 300, right: 900, bottom: 300 }),
		select: () => {},
		click: () => el.fire("click"),
		focus: () => {},
	};
	let parent;
	Object.defineProperty(el, "parentElement", { get: () => (parent = parent || element(`${id}^`)) });
	return el;
}
const byId = new Map();
const $ = (id) => {
	if (!byId.has(id)) byId.set(id, element(id));
	return byId.get(id);
};
$("data").textContent = payload;
const button = (attr, v) => Object.assign(element(`${attr}-${v}`), { dataset: { [attr]: v } });
const ranges = ["7", "30", "90", "0"].map((r) => button("r", r));
const grans = ["day", "week", "month"].map((g) => button("g", g));
const storage = new Map();
const windowListeners = {};
const document = {
	getElementById: $,
	querySelector: () => null,
	querySelectorAll: (sel) => (sel === "#range button" ? ranges : sel === "#gran button" ? grans : []),
	createElement: (tag) => element(`<${tag}>`),
	body: element("body"),
	documentElement: Object.assign(element("html"), { lang: "" }),
	execCommand: () => true,
};
const context = {
	document,
	navigator: { language: lang },
	localStorage: { getItem: (k) => storage.get(k) ?? null, setItem: (k, v) => storage.set(k, String(v)) },
	matchMedia: () => ({ matches: false, addEventListener() {} }),
	addEventListener: (ev, fn) => (windowListeners[ev] = fn),
	requestAnimationFrame: (fn) => fn(),
	setTimeout: (fn) => fn(),
	clearTimeout: () => {},
	IntersectionObserver: class { observe() {} disconnect() {} },
	URL: { createObjectURL: () => "blob:x", revokeObjectURL() {} },
	Blob: class {},
	console,
	Math, JSON, Date, Intl, Number, String, Object, Array, Map, Set, Promise,
};
context.window = context;
context.globalThis = context;

// The page keeps its state in top-level `let`s, which a vm context does not
// expose. An epilogue in the SAME script reads them, and drives the views
// exactly as the page's own click handlers do.
const epilogue = `
globalThis.__dash = {
  state: () => ({ gran, rangeDays, tab, W }),
  setTab: (id) => { tab = id; renderTabs(); renderTabBody(); },
  fmt, bucketKey, bucketLabel, shortProject,
};`;
vm.runInNewContext(scripts[0] + epilogue, context, { filename: "dashboard.js" });

const dash = context.__dash;
const snap = () => ({
	hero: $("hero-value").textContent || $("hero-value").innerHTML,
	heroLabel: $("hero-label").textContent || $("hero-label").innerHTML,
	kpis: $("kpis").innerHTML,
	chart: $("chart").innerHTML,
	windowline: $("windowline").innerHTML || $("windowline").textContent,
	tabs: $("tabs").innerHTML,
	tabtable: $("tabtable").innerHTML,
});
const out = { initial: snap(), ranges: {}, grans: {}, tabs: {} };
for (const b of ranges) {
	b.fire("click");
	out.ranges[b.dataset.r] = snap();
}
ranges[1].fire("click");
for (const b of grans) {
	b.fire("click");
	out.grans[b.dataset.g] = { chart: $("chart").innerHTML, state: dash.state().gran };
}
grans[0].fire("click");
for (const id of ["ops", "layers", "agents", "projects", "models", "bypass"]) {
	dash.setTab(id);
	out.tabs[id] = $("tabtable").innerHTML;
}
windowListeners.resize && windowListeners.resize();
out.heat = $("heat").innerHTML;
out.foot = $("foot-index").innerHTML || $("foot-index").textContent;
out.fmt = [0, 999, 12345, 1234567, 9876543210].map(dash.fmt);
out.shortProject = dash.shortProject(JSON.parse(payload).home + "/proj0");
out.weekKey = dash.bucketKey("2026-12-16", "week");
out.monthKey = dash.bucketKey("2026-12-16", "month");
out.monthLabel = dash.bucketLabel(out.monthKey, "month");
process.stdout.write(JSON.stringify(out));
