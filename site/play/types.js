export const blockedWaits = (status) => ["blocked", "blocked_again"].includes(status);
export const riskLevels = { none: "None", low: "Low", medium: "Medium", high: "High", very_high: "Very high", not_sure: "Not sure" };
export const askKind = (tool) => tool === "AskUserQuestion" ? "question" : tool === "ExitPlanMode" ? "plan" : "permission";
export const stateLabels = {
    needs_you: "Needs you",
    running: "Running",
    your_turn: "Your turn",
    idle: "Idle",
    ended: "Ended",
};
