// GPUI.Calx browser host shim for Calx wasm32 targets.
// Bridges DOM Canvas2D / WebGPU, pointer/wheel/keyboard events, IME composition,
// clipboard, and ARIA accessibility tree mirroring to exported `gpx_calx_web_*` symbols.
import { createGpu } from "./webgpu.js";

const textDecoder = new TextDecoder();
const textEncoder = new TextEncoder();

export async function start(wasmUrl, canvas) {
    const ctx = canvas.getContext("2d");
    const glyphs = document.createElement("canvas").getContext("2d", { willReadFrequently: true });
    let exports = null;
    let memory = null;
    let handle = 0;
    const heapU8 = () => new Uint8Array(memory.buffer);
    const readStr = (ptr, len) => textDecoder.decode(heapU8().subarray(ptr >>> 0, (ptr >>> 0) + (len >>> 0)));
    const writeStr = (str) => {
        const bytes = textEncoder.encode(str ?? "");
        const ptr = exports.gpx_calx_web_alloc ? exports.gpx_calx_web_alloc(handle, bytes.length) : 0;
        if (ptr && bytes.length > 0) heapU8().set(bytes, ptr >>> 0);
        return [ptr, bytes.length];
    };
    const presentFrame = () => {
        if (!handle || !exports?.gpx_calx_web_fb_ptr) return;
        const w = exports.gpx_calx_web_fb_width(handle);
        const h = exports.gpx_calx_web_fb_height(handle);
        const addr = exports.gpx_calx_web_fb_ptr(handle);
        if (w > 0 && h > 0 && addr) {
            if (canvas.width !== w) canvas.width = w;
            if (canvas.height !== h) canvas.height = h;
            const rgba = new Uint8ClampedArray(memory.buffer, addr >>> 0, w * h * 4);
            ctx.putImageData(new ImageData(rgba, w, h), 0, 0);
            canvas.dataset.renderer = "software";
        }
        if (exports.gpx_calx_web_aria_json_ptr && exports.gpx_calx_web_aria_json_len) {
            const aptr = exports.gpx_calx_web_aria_json_ptr(handle);
            const alen = exports.gpx_calx_web_aria_json_len(handle);
            if (aptr && alen > 0) mirrorTree(readStr(aptr, alen));
        }
        if (exports.gpx_calx_web_ime_state && exports.gpx_calx_web_alloc) {
            const rectPtr = exports.gpx_calx_web_alloc(handle, 16);
            const imeState = exports.gpx_calx_web_ime_state(handle, rectPtr);
            if (imeState > 0 && rectPtr) {
                const dv = new DataView(memory.buffer);
                const base = rectPtr >>> 0;
                imports.gpx_web.sync_editor(1, dv.getFloat32(base, true), dv.getFloat32(base + 4, true), imeState === 2);
            } else {
                imports.gpx_web.sync_editor(0, 0, 0, false);
            }
        }
        if (exports.gpx_calx_web_cursor) {
            const c = exports.gpx_calx_web_cursor(handle);
            const cssCursors = [
                "default", "text", "pointer", "grabbing", "grab",
                "ew-resize", "ns-resize", "not-allowed", "crosshair",
                "w-resize", "e-resize", "n-resize", "s-resize",
                "nwse-resize", "nesw-resize", "col-resize", "row-resize",
                "vertical-text", "alias", "copy", "context-menu", "none",
            ];
            canvas.style.cursor = cssCursors[c] ?? "default";
        }
    };

    // Only initialize WebGPU when explicitly requested (?renderer=webgpu); default path uses Canvas2D framebuffer directly.
    const gpu = new URLSearchParams(location.search).get("renderer") === "webgpu"
        ? await createGpu(heapU8, ctx, () => { exports?.gpx_calx_web_device_lost?.(handle); presentFrame(); })
        : { available: () => false };

    const controller = new AbortController();
    const options = { signal: controller.signal };

    // Hidden textarea for IME composition and clipboard events
    const editor = document.createElement("textarea");
    editor.tabIndex = -1;
    editor.autocomplete = "off";
    editor.autocapitalize = "none";
    editor.spellcheck = false;
    editor.setAttribute("aria-label", "GPUI.Calx text input");
    editor.style.cssText = "position:fixed;opacity:0;pointer-events:none;width:1px;height:1px;font-size:16px;padding:0;border:0";
    canvas.after(editor);
    editor.hidden = true;

    // Mirrored ARIA accessibility tree
    const tree = document.createElement("div");
    tree.id = "gpx-tree";
    canvas.setAttribute("role", "application");
    canvas.setAttribute("aria-owns", tree.id);
    tree.style.cssText = "position:fixed;inset:0;pointer-events:none;opacity:0;overflow:hidden";
    canvas.after(tree);

    let elements = new Map();
    let nextNodeId = 0;
    let field = 0;
    let composing = 0;

    const ownsFocus = () => document.activeElement === canvas || document.activeElement === editor;
    const isActive = () => document.hasFocus() && ownsFocus();
    const focusHost = () => (field ? editor : canvas).focus({ preventScroll: true });

    function mirrorTree(json) {
        const nodes = JSON.parse(json);
        const next = new Map();
        const order = new Map();
        let focused;
        for (const node of nodes) {
            const el = elements.get(node.id) ?? document.createElement("div");
            if (!el.id) el.id = "gpx-node-" + ++nextNodeId;
            if (node.focused && node.role !== "textbox") focused = el.id;
            next.set(node.id, el);
            const parent = node.parent < 0 ? tree : next.get(nodes[node.parent].id);
            const after = order.get(parent);
            const before = after ? after.nextSibling : parent.firstChild;
            if (el !== before) parent.insertBefore(el, before);
            order.set(parent, el);
            el.style.cssText = `position:fixed;left:${node.x}px;top:${node.y}px;width:${node.w}px;height:${node.h}px`;
            for (const attr of el.getAttributeNames()) {
                if (attr.startsWith("aria-") || attr === "role") el.removeAttribute(attr);
            }
            if (node.role) {
                el.setAttribute("role", node.role);
                if (node.label) el.setAttribute("aria-label", node.label);
                for (const [k, v] of Object.entries(node.aria ?? {})) el.setAttribute("aria-" + k, v);
                if (node.role === "textbox" && node.focused) {
                    editor.setAttribute("aria-label", node.label || node.aria?.placeholder || "GPUI.Calx text input");
                    el.setAttribute("aria-hidden", "true");
                }
            } else if (el.textContent !== node.label) {
                el.textContent = node.label;
            }
            el.onclick = (e) => {
                e.stopPropagation();
                exports?.gpx_calx_web_ax_action?.(handle, node.index ?? 0, 0);
                presentFrame();
            };
            el.onfocus = () => {
                exports?.gpx_calx_web_ax_action?.(handle, node.index ?? 0, 1);
                presentFrame();
            };
        }
        for (const [id, el] of elements) if (!next.has(id)) el.remove();
        if (focused) canvas.setAttribute("aria-activedescendant", focused);
        else canvas.removeAttribute("aria-activedescendant");
        elements = next;
    }

    const imports = {
        gpx_web: {
            schedule_frame: () => requestAnimationFrame(() => { exports?.gpx_calx_web_frame?.(handle); presentFrame(); }),
            set_cursor: (ptr, len) => { canvas.style.cursor = readStr(ptr, len); },
            set_title: (ptr, len) => {
                const title = readStr(ptr, len);
                document.title = title;
                canvas.setAttribute("aria-label", title);
            },
            mirror_ax_tree: (ptr, len) => mirrorTree(readStr(ptr, len)),
            present_rgba: (address, width, height) => {
                if (canvas.width !== width) canvas.width = width;
                if (canvas.height !== height) canvas.height = height;
                const rgba = new Uint8ClampedArray(memory.buffer, address >>> 0, width * height * 4);
                ctx.putImageData(new ImageData(rgba, width, height), 0, 0);
                canvas.dataset.renderer = "software";
            },
            sync_editor: (id, x, y, secure) => {
                const rect = canvas.getBoundingClientRect();
                editor.style.left = rect.left + x + "px";
                editor.style.top = rect.top + y + "px";
                editor.style.webkitTextSecurity = secure ? "disc" : "none";
                if (field === id) return;
                const restoreFocus = ownsFocus();
                field = id;
                editor.hidden = !id;
                editor.value = "";
                if (restoreFocus) queueMicrotask(focusHost);
            },
            measure_text: (cssPtr, cssLen, txtPtr, txtLen, outMetricsPtr) => {
                glyphs.font = readStr(cssPtr, cssLen);
                const m = glyphs.measureText(readStr(txtPtr, txtLen));
                const f32 = new Float32Array(memory.buffer, outMetricsPtr >>> 0, 7);
                f32[0] = m.width;
                f32[1] = m.actualBoundingBoxLeft;
                f32[2] = m.actualBoundingBoxRight;
                f32[3] = m.actualBoundingBoxAscent;
                f32[4] = m.actualBoundingBoxDescent;
                f32[5] = m.fontBoundingBoxAscent;
                f32[6] = m.fontBoundingBoxDescent;
            },
            gpu_available: () => (gpu.available() ? 1 : 0),
            gpu_buffer: (binding, address, bytes) => gpu.buffer?.(binding, address, bytes),
            gpu_tile: (binding, page, size, x, y, w, h, address) => gpu.tile?.(binding, page, size, x, y, w, h, address),
            gpu_begin: (w, h, r, g, b, a) => gpu.begin?.(w, h, r, g, b, a),
            gpu_batch: (binding, start, count, page) => gpu.batch?.(binding, start, count, page),
            gpu_end: () => gpu.end?.(),
        },
    };

    const instantiated = await WebAssembly.instantiateStreaming(fetch(wasmUrl), imports);
    exports = instantiated.instance.exports;
    memory = exports.memory;

    const sendResize = () => {
        const rect = canvas.getBoundingClientRect();
        const w = Math.max(1, rect.width);
        const h = Math.max(1, rect.height);
        exports?.gpx_calx_web_resize?.(handle, w, h, devicePixelRatio, isActive() ? 1 : 0);
        presentFrame();
    };
    const resizeObserver = new ResizeObserver(sendResize);
    resizeObserver.observe(canvas);

    const modFlags = (e) => (+e.ctrlKey) | (+e.altKey << 1) | (+e.shiftKey << 2) | (+e.metaKey << 3);
    let clicks = 0;
    let lastDown = null;
    const pointerTypeId = { pointerdown: 1, pointerup: 2, pointermove: 3, pointerleave: 4, pointercancel: 5 };
    function onPointer(e) {
        if (!e.isPrimary) return;
        const rect = canvas.getBoundingClientRect();
        if (e.type === "pointerdown") {
            focusHost();
            try { canvas.setPointerCapture(e.pointerId); } catch {}
            clicks = lastDown && lastDown.button === e.button && e.timeStamp - lastDown.timeStamp < 500 &&
                Math.hypot(lastDown.clientX - e.clientX, lastDown.clientY - e.clientY) < 5 ? clicks + 1 : 1;
            lastDown = e;
        }
        const changed = exports?.gpx_calx_web_pointer?.(
            handle,
            pointerTypeId[e.type] ?? 0,
            e.clientX - rect.left,
            e.clientY - rect.top,
            e.button,
            e.buttons,
            modFlags(e),
            clicks,
        );
        // Avoid redundant putImageData + ARIA DOM diffing on idle pointermove events when WASM reports no dirty redraw.
        if (changed || e.type !== "pointermove") {
            presentFrame();
        }
    }
    for (const type of Object.keys(pointerTypeId)) canvas.addEventListener(type, onPointer, options);

    canvas.addEventListener("wheel", (e) => {
        if (e.ctrlKey) return;
        const rect = canvas.getBoundingClientRect();
        if (exports?.gpx_calx_web_wheel?.(handle, e.clientX - rect.left, e.clientY - rect.top, e.deltaX, e.deltaY, e.deltaMode, modFlags(e))) {
            e.preventDefault();
            presentFrame();
        }
    }, { ...options, passive: false });

    for (const target of [canvas, editor]) {
        for (const type of ["keydown", "keyup"]) {
            target.addEventListener(type, (e) => {
                if (e.isComposing || composing || e.key === "Process" || e.key === "Dead") return;
                const [kptr, klen] = writeStr(e.key);
                if (exports?.gpx_calx_web_key?.(handle, kptr, klen, modFlags(e), type === "keydown" ? 1 : 0, e.repeat ? 1 : 0)) {
                    e.preventDefault();
                    presentFrame();
                }
            }, options);
        }
    }

    editor.addEventListener("compositionstart", () => { composing = field; }, options);
    editor.addEventListener("compositionupdate", (e) => {
        if (!composing) return;
        const [ptr, len] = writeStr(e.data ?? "");
        exports?.gpx_calx_web_ime?.(handle, composing, 1, ptr, len);
        presentFrame();
    }, options);
    editor.addEventListener("compositionend", (e) => {
        if (composing) {
            const [ptr, len] = writeStr(e.data ?? "");
            exports?.gpx_calx_web_ime?.(handle, composing, 2, ptr, len);
            presentFrame();
        }
        composing = 0;
        editor.value = "";
    }, options);

    // Focus/blur active state sync and clipboard copy/cut/paste forwarding.
    const onFocusSync = () => {
        const rect = canvas.getBoundingClientRect();
        exports?.gpx_calx_web_resize?.(handle, Math.max(1, rect.width), Math.max(1, rect.height), devicePixelRatio, isActive() ? 1 : 0);
        presentFrame();
    };
    for (const target of [canvas, editor]) {
        target.addEventListener("focus", onFocusSync, options);
        target.addEventListener("blur", onFocusSync, options);
        target.addEventListener("paste", (e) => {
            const text = e.clipboardData?.getData("text/plain") ?? "";
            if (text.length > 0) {
                e.preventDefault();
                const [ptr, len] = writeStr(text);
                if (exports?.gpx_calx_web_ime?.(handle, field || 1, 2, ptr, len)) presentFrame();
            }
        }, options);
        target.addEventListener("copy", () => {
            const [kptr, klen] = writeStr("c");
            if (exports?.gpx_calx_web_key?.(handle, kptr, klen, 1, 1, 0)) {
                presentFrame();
            }
        }, options);
        target.addEventListener("cut", () => {
            const [kptr, klen] = writeStr("x");
            if (exports?.gpx_calx_web_key?.(handle, kptr, klen, 1, 1, 0)) {
                presentFrame();
            }
        }, options);
    }

    handle = exports?.gpx_calx_web_start?.() ?? 0;
    sendResize();

    return {
        dispose() {
            controller.abort();
            resizeObserver.disconnect();
            editor.remove();
            tree.remove();
            if (handle) {
                exports?.gpx_calx_web_destroy?.(handle);
                handle = 0;
            }
            gpu.disable?.("disposed");
        },
    };
}
