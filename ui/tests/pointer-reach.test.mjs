// The pointer reaches every control (#220), so its hover, a disabled one's reason among them, can show. Every
// CSS rule that turns pointer events off is listed here with why it hides no hover; a new one fails until it is.
// Each snap page checks the controls themselves (scripts/snap/hover.mjs). Run: `npm test`.
import { test } from "node:test";
import assert from "node:assert/strict";
import { styles } from "./css.mjs";

const reasons = {
  ".map-links": "the Map view's lines run under the plates and are no control; a plate takes its own pointer and a link's mark turns pointer events back on, for its hint (#588)",
  ".hint-anchor": "the invisible box an SVG mark's hint anchors to holds no control and takes no pointer, so the mark under it does",
  ".layout-selection-ring": "the outline marks a selected layout item and lets its plate and controls receive input",
  ".map-selection-box": "the box shows the area of a Shift-drag while the canvas captures the pointer",
  ".map-introduction": "the one-time line floats over the map's top left, holds no control and lets the pointer reach the plates under it (#1685)",
  ".map-light": "the PR brief's light runs over the links and is no control; the plates under it take the pointer",
  ".map-side": "the side area's empty space over the map lets the pointer reach the map; its sheet, drawer and not placed line turn pointer events back on",
  ".plate-fog": "the mist behind a plate holds no control, and the plate over it takes the pointer",
  ".btn.plate-resize": "the resize control's box covers its plate for the focus ring alone; the band along its border turns pointer events back on, with the control's hint (#1505)",
  ".plate-edge::after": "a corner's resize mark reaches further into the plate than the band it belongs to, and the plate under it takes the pointer (#1505)",
  ".plate-chips": "the agents' layer lies over the whole plate and lets the pointer reach it; its avatars and count turn pointer events back on",
  ".btn.avatar::before": "the halo round an avatar shows only as its agent changes a file, holds no control and lets the pointer reach the plate beside it",
  ".btn.avatar.travels": "the empty seat an agent is on its way to is not seen yet and lets the pointer reach the plate; it is found again when it arrives",
  ".crew-tag": "a found agent's name and state over its avatar, which holds no control and lets the pointer reach what it covers",
  ".plate.commit-bracket::after": "a past commit’s brackets decorate the plate edge; the plate takes the pointer",
  ".plate.foot-firm::after": "a footprint's corner brackets lie around the plate's edge and hold no control; the plate and its agents take the pointer",
  ".plate.foot-faint::after": "a footprint's corner brackets lie around the plate's edge and hold no control; the plate and its agents take the pointer",
  ':where(.map-world:not([data-zoom-band^="overview"])) .plate.week-bracket::after': "weekly corner brackets are decorative and let the plate and its agents take the pointer",
  ".tl-play": "Timeline mode's playhead lies over the strip's lanes and holds no control; the turns under it take the pointer",
  ".toasts": "the stack's empty space lets clicks through to the terminal; each toast turns pointer events back on",
};

test("every CSS rule that turns pointer events off is listed with why it hides no hover", () => {
  const css = styles();
  const off = [...css.matchAll(/([^{}]+)\{([^}]*)\}/g)]
    .filter(([, , body]) => /pointer-events:\s*none/.test(body))
    .flatMap(([, selector]) => selector.split(",").map((s) => s.trim().replace(/\s+/g, " ")));
  assert.deepEqual(off.filter((selector) => !(selector in reasons)), []);
});
