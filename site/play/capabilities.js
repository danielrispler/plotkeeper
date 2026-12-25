export const reports = (session, what) => session.capabilities[what];
export const agentNames = { claude: "Claude", agy: "agy", codex: "Codex", qwen: "Qwen Code", cursor: "Cursor", copilot: "Copilot", opencode: "OpenCode", cline: "Cline" };
function shortModel(model) {
    const parts = model.replace(/\[.*\]$/, "").split("-");
    if (parts[0] === "claude") {
        const rest = parts.slice(1).filter((p) => !/^\d{8}$/.test(p));
        const family = rest.find((p) => !/^\d+$/.test(p));
        const version = rest.filter((p) => /^\d+$/.test(p)).join(".");
        return [family && family.charAt(0).toUpperCase() + family.slice(1), version].filter(Boolean).join(" ");
    }
    const name = parts.filter((p) => !/^\d+(\.\d+)*$/.test(p) && p !== "gemini").join(" ");
    return name ? name.charAt(0).toUpperCase() + name.slice(1) : model;
}
export function modelLine(session) {
    const { agent } = session.capabilities;
    const model = reports(session, "transcript_model") ? session.transcript.model : session.model;
    return agent && model ? `${agentNames[agent] ?? agent} · ${shortModel(model)}` : "";
}
