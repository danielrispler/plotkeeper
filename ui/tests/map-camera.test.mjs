import assert from "node:assert/strict";
import { test } from "node:test";
import { cameraRig, panTo, zoomAt } from "../../dist/map-camera.js";
import { mapState } from "../../scripts/snap/fixtures-shared.ts";
import { openPage } from "./address-page.mjs";

const start = { x: 100, y: 75, scale: 1.2 };
const fit = { x: 210, y: 120, scale: 0.8 };

test("Fit stays fitted until a pan or zoom claims the camera", () => {
  for (const moved of [panTo(fit, { x: 0, y: 0 }, { x: 8, y: 12 }), zoomAt(fit, 1.2, 5, 9)]) {
    const rig = cameraRig({ ...start, mode: "following" });
    rig.move(fit, "fitted");
    assert.equal(rig.user().mode, "fitted");
    rig.move(moved);
    assert.equal(rig.user().mode, "yours");
  }
});

test("only a window resize refits or keeps the centre, head growth keeps every plate still", () => {
  const before = { x: 20, y: 80, w: 800, h: 600, windowWidth: 1024, windowHeight: 768 };
  const tallerHead = { ...before, y: 120, h: 560 };
  const larger = { ...tallerHead, w: 1000, h: 660, windowWidth: 1224, windowHeight: 868 };
  for (const mode of /** @type {const} */ (["following", "fitted", "yours"])) {
    const rig = cameraRig({ ...start, mode });
    rig.resize(before, tallerHead, () => fit);
    assert.deepEqual(rig.user(), { ...start, mode, y: 35 }, mode + " after head growth");
    rig.resize(tallerHead, larger, () => fit);
    assert.deepEqual(rig.user(), mode === "yours" ? { x: 200, y: 85, scale: 1.2, mode } : { ...fit, mode }, mode + " after window resize");
  }
});

function dragCanvas(target) {
  target.setPointerCapture = () => {};
  target.closest = () => null;
  const pointer = { target, pointerId: 1, button: 0, isPrimary: true, clientX: 400, clientY: 300 };
  target.listeners.pointerdown(pointer);
  const end = { ...pointer, clientX: 394, clientY: 307 };
  target.listeners.pointermove(end);
  target.listeners.pointerup({ ...end, type: "pointerup" });
}

test("a part stays where it was left over ten returns with a late head line", async (t) => {
  const { map } = await openPage("");
  t.mock.timers.enable({ apis: ["setTimeout"] });
  const settle = () => new Promise(resolve => setImmediate(resolve));
  const state = mapState({ project: "/w/a" });
  let writes = 0;
  /** @type {any} */ (window).__TAURI__.core.invoke = (command, args) => {
    if (command === "map_save_view") {
      state.user.view = args.view;
      writes++;
    }
    return Promise.resolve(command === "map_state" ? structuredClone(state) : null);
  };

  // Give the stand-in canvas a measurable rectangle and deliver the late resize.
  let top, resize;
  Object.assign(globalThis, { innerWidth: 1024, innerHeight: 768, ResizeObserver: class {
    constructor(callback) { resize = callback; }
    observe(canvas) {
      Object.assign(canvas, { clientWidth: 800, getBoundingClientRect: () => ({ x: 0, y: top, top }) });
      Object.defineProperty(canvas, "clientHeight", { get: () => 740 - top });
    }
    disconnect() {}
  } });
  document.querySelectorAll = () => /** @type {any} */ ([]);
  for (const drag of [false, true]) {
    state.user.view = { ...start }; // A pre-mode saved view.
    writes = 0;
    let expected;
    for (let visit = 0; visit <= 10; visit++) {
      map.openMap(null);
      top = 80;
      map.openMap(state.project);
      await settle();
      const canvas = map.currentMap().slots.canvas;
      const plate = /** @type {HTMLElement} */ (canvas.querySelector('[data-id="core"]'));
      const screen = () => {
        const scale = Number(canvas.style["--cam-scale"]);
        return [parseFloat(plate.style.left) * scale + parseFloat(canvas.style["--cam-x"]),
          top + parseFloat(plate.style.top) * scale + parseFloat(canvas.style["--cam-y"])];
      };
      expected ??= screen();
      assert.deepEqual(screen(), expected, "on return " + visit);
      top += 51;
      resize();
      assert.deepEqual(screen(), expected, "after the late line " + visit);
      if (drag && visit < 10) {
        dragCanvas(canvas);
        expected = [expected[0] - 6, expected[1] + 7];
        assert.deepEqual(screen(), expected, "after drag " + visit);
      }
      t.mock.timers.tick(500);
      await settle();
    }
    assert.equal(writes, drag ? 10 : 0, "only gestures save a view");
  }
});
