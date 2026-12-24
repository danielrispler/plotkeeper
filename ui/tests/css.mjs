// The page's style rules, its two stylesheets after the tokens (`index.html`) as one text, without their comments, which cite issues and selectors.
import fs from "node:fs";

// In the order the page links them.
const sheets = ["style.css", "map-crew.css"];
export const styles = () => sheets.map((name) => fs.readFileSync(new URL(`../${name}`, import.meta.url), "utf8")).join("\n").replace(/\/\*[\s\S]*?\*\//g, "");
