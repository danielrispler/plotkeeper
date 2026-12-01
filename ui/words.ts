// Small wording rules the page shares: counts with their noun, and a reported line without the writer's "Agent says:".

// "1 file", "3 files".
export const plural = (n: number, word: string) => `${n} ${word}${n === 1 ? "" : "s"}`;

// A `reported` Body line without its leading "Agent says:", which each place that shows it words its own way.
export const withoutAgentSays = (line: string) => line.replace(/^agent says\b:?\s*/i, "");
