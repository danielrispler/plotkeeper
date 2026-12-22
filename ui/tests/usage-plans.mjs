// The usage line beside a run button for each plan (#1272): the figure the server sends, the line, and what its hover says, null for none.
const measured = "2026-12-01";
export const usagePlans = [
  { plan: "a subscription", figure: { text: "about 1–3% of the 5-hour window", measured }, line: "Uses your Claude subscription",
    hover: "about 1–3% of the 5-hour window. API price of the run, turned into your plan's share by a factor measured on 2026-12-01; Anthropic does not publish plan sizes." },
  { plan: "an API key", figure: { text: "$0.32–$0.39", measured: null, api: true }, line: "about $0.32–$0.39", hover: "The run's API price, as the claude CLI recorded it." },
  { plan: "an unknown plan", figure: { text: "$0.32–$0.39 API price", measured: null, api: false }, line: "Uses your Claude Code login", hover: null },
];
