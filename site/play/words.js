export const plural = (n, word) => `${n} ${word}${n === 1 ? "" : "s"}`;
export const withoutAgentSays = (line) => line.replace(/^agent says\b:?\s*/i, "");
export const lookWords = { reading: "Reading", editing: "Editing", "needs-you": "Needs you", finished: "Finished" };
