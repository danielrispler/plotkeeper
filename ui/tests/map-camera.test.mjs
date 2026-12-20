import assert from "node:assert/strict";
import { test } from "node:test";
import { cameraRig, panTo, zoomAt } from "../../dist/map-camera.js";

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
