// End-to-end WebAssembly runtime and headless Chrome verification for GPUI.Calx's compiled `gpx_web.wasm`.
import assert from "node:assert/strict";
import fs from "node:fs";
import http from "node:http";
import path from "node:path";
import { execFile } from "node:child_process";
import { promisify } from "node:util";
const execFileAsync = promisify(execFile);

const root = path.resolve(path.dirname(new URL(import.meta.url).pathname), "..");
const webDir = path.join(root, "artifacts", "web");
const wasmPath = path.join(webDir, "gpx_web.wasm");
assert(fs.existsSync(wasmPath), `Missing ${wasmPath}; run packages/gpx_platform_web/build_wasm.sh first.`);

// 1. Direct V8 WebAssembly instantiation + interactive pointer/keyboard/AX/cursor/pixel test
const wasmBytes = fs.readFileSync(wasmPath);
const { instance } = await WebAssembly.instantiate(wasmBytes, {});
const ex = instance.exports;
const td = new TextDecoder();
const te = new TextEncoder();
const heapU8 = () => new Uint8Array(ex.memory.buffer);
const readStr = (ptr, len) => td.decode(heapU8().subarray(ptr >>> 0, (ptr >>> 0) + (len >>> 0)));

const h = ex.gpx_calx_web_start();
assert(h !== 0, "gpx_calx_web_start returned null handle");
assert.equal(ex.gpx_calx_web_resize(h, 320, 200, 1, 1), 1);
assert.equal(ex.gpx_calx_web_fb_width(h), 320);
assert.equal(ex.gpx_calx_web_fb_height(h), 200);

const aria0 = readStr(ex.gpx_calx_web_aria_json_ptr(h), ex.gpx_calx_web_aria_json_len(h));
assert(aria0.includes('"role":"button"') && aria0.includes("✓ Web Clicks: 0"), `unexpected initial ARIA: ${aria0}`);

// Verify non-empty painted accent button pixels inside WASM linear memory
const fbPtr = ex.gpx_calx_web_fb_ptr(h) >>> 0;
const off = (20 * 320 + 40) * 4;
const r = heapU8()[fbPtr + off];
const g = heapU8()[fbPtr + off + 1];
const b = heapU8()[fbPtr + off + 2];
const a = heapU8()[fbPtr + off + 3];
assert(a === 255 && (r + g + b) > 100, `expected painted button pixel, got rgba(${r},${g},${b},${a})`);

// Hover over button -> dirty-only redraw returns 1 and cursor becomes PointingHand (2)
assert.equal(ex.gpx_calx_web_pointer(h, 3, 40, 20, 0, 0, 0, 0), 1);
assert.equal(ex.gpx_calx_web_cursor(h), 2, "expected PointingHand (2) cursor on button hover");

// Click button via pointer down + up
ex.gpx_calx_web_pointer(h, 1, 40, 20, 0, 1, 0, 1);
assert.equal(ex.gpx_calx_web_pointer(h, 2, 40, 20, 0, 0, 0, 1), 1);

// Send ArrowUp keystroke via scratch allocator
const kbytes = te.encode("ArrowUp");
const kptr = ex.gpx_calx_web_alloc(h, kbytes.length);
heapU8().set(kbytes, kptr >>> 0);
assert.equal(ex.gpx_calx_web_key(h, kptr, kbytes.length, 0, 1, 0), 1);

// Trigger AX press by integer node index
const axNodes = JSON.parse(readStr(ex.gpx_calx_web_aria_json_ptr(h), ex.gpx_calx_web_aria_json_len(h)));
const btnNode = axNodes.find((n) => n.role === "button");
assert(btnNode, "button ARIA node missing");
assert.equal(ex.gpx_calx_web_ax_action(h, btnNode.index, 0), 1);

const aria1 = readStr(ex.gpx_calx_web_aria_json_ptr(h), ex.gpx_calx_web_aria_json_len(h));
assert(aria1.includes("✓ Web Clicks: 3"), `expected 3 clicks in ARIA after click+key+ax, got: ${aria1}`);
ex.gpx_calx_web_destroy(h);
console.log("ok    v8_wasm32_lifecycle_pixels_cursor_and_aria");

// 2. Real headless Google Chrome browser test against browser.js + gpx_web.wasm + live DOM/Canvas
const chromePath = "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome";
if (fs.existsSync(chromePath)) {
  const mime = {
    ".html": "text/html; charset=utf-8",
    ".js": "text/javascript; charset=utf-8",
    ".wasm": "application/wasm",
    ".txt": "text/plain; charset=utf-8",
  };
  const server = http.createServer((req, res) => {
    const clean = (req.url || "/").split("?")[0];
    const file = path.join(webDir, clean === "/" ? "index.html" : clean);
    if (!fs.existsSync(file)) {
      res.writeHead(404);
      res.end("not found");
      return;
    }
    res.writeHead(200, { "Content-Type": mime[path.extname(file)] || "application/octet-stream" });
    fs.createReadStream(file).pipe(res);
  });
  await new Promise((resolve) => server.listen(0, "127.0.0.1", resolve));
  const { port } = server.address();
  try {
    const { stdout: dom } = await execFileAsync(
      chromePath,
      [
        "--headless=new",
        "--disable-gpu",
        "--no-sandbox",
        "--virtual-time-budget=3000",
        "--dump-dom",
        `http://127.0.0.1:${port}/index.html?renderer=software&autotest=1`,
      ],
      { encoding: "utf8", timeout: 15000 }
    );
    const m = dom.match(/<pre id="gpx-test-status">([\s\S]*?)<\/pre>/);
    assert(m, "missing #gpx-test-status in Chrome DOM output");
    const parsed = JSON.parse(m[1]);
    assert.equal(parsed.ok, true);
    assert.equal(parsed.cursor, "pointer");
    assert.equal(parsed.ariaLabel, "✓ Web Clicks: 2");
    assert.equal(parsed.canvasWidth, 320);
    assert.equal(parsed.canvasHeight, 200);
    assert(parsed.pixel[3] === 255 && (parsed.pixel[0] + parsed.pixel[1] + parsed.pixel[2]) > 100);
    console.log("ok    headless_chrome_browser_js_wasm_canvas_and_aria_dom");
  } finally {
    server.close();
  }
}
