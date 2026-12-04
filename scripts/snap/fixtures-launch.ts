// The launch's Timeline GIF (`npm run snap:launch`, #982): Timeline mode (spec #1085) walking #1019's session in frame mode. The panel
// opens on the session, ▶ enters at the first unseen turn, → walks its two steps and on to the next turn, whose failed edit marks Core ✗,
// and Esc gives the map back. The checks are `panelTimelineKeys`'s; this fixture only keeps the frames.

import type { Fixture } from "./base.ts";
import { panelSession, panelTimeline } from "./fixtures-panel.ts";

const launchTimeline = (): Fixture =>
  panelTimeline(panelSession({ seen: 3, seen_at_selection: 3 }), `
      for (let i = 0; i < 20 && !steps().length; i++) await wait(50);
      if (bannerWhere() !== "Turn 4 of 9") return log("snap:fail ▶ entered at " + bannerWhere());
      await __snapFrame(3000);
      const go = async (k, want, hold) => {
        await key(k);
        await wait(300);
        if (bannerWhere() !== want) return log("snap:fail " + k + " goes to " + bannerWhere() + ", not " + want);
        await __snapFrame(hold);
      };
      await go("ArrowRight", "Turn 4 of 9 · step 1 of 2", 2000);
      await go("ArrowRight", "Turn 4 of 9 · step 2 of 2", 2000);
      await go("ArrowRight", "Turn 5 of 9", 2500);
      if (marks() !== "core✗") log("snap:fail turn 5's marks: " + marks());
      await __snapKey("Escape");
      await wait(400);
      if (document.getElementById("map-timeline")?.checkVisibility()) log("snap:fail Esc left the strip up");
      await __snapFrame(2000);`, {
    motion: "reduce", budget: 40000, realKeys: true,
  }, `
      const still = document.createElement("style");
      still.textContent = "*, *::before, *::after { transition: none !important; animation: none !important; }";
      document.head.append(still);
      await __snapFrame(2500);`);

export const launchFixtures = { launchTimeline };
