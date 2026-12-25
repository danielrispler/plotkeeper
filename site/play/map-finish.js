import { availability, failure, invoke, isUnavailable, messageOf, patch, pressable, text } from "./dom.js";
const gits = new Map();
const commits = new Map();
export function askGit(project, redraw) {
    invoke("map_git", { project }).then((git) => {
        if (JSON.stringify(gits.get(project)) === JSON.stringify(git))
            return;
        gits.set(project, git);
        redraw();
    }, failure("map_git"));
}
export function checkoutWords(state, excludeFailed = false) {
    const git = gits.get(state.project);
    if (excludeFailed && !git?.in_head)
        return ["Map is not kept out of Git", "system-map.json was saved, but plotkeeper could not tell Git to ignore it."];
    if (state.personal)
        return ["Kept on this machine", "system-map.json is in your checkout and out of Git's view. Track with Git in the map's menu to commit it."];
    if (!git?.in_head)
        return ["Map not committed yet", "This map is the system-map.json in your checkout; it is in no commit yet"];
    if (git.changed)
        return ["Map has uncommitted changes", "The system-map.json in your checkout differs from the one in your last commit"];
    const on = git.branch ?? "a detached HEAD";
    if (git.pushed)
        return [`Map committed on ${on}`, `The map's commit is pushed to ${on}'s upstream; it reaches the default branch once that branch merges`];
    return [`Map committed on ${on}, not pushed yet`, "The map is in a local commit; it reaches the default branch once you push it and it merges"];
}
export function drawCommit(box, state, redraw) {
    const project = state?.status === "loaded" && state.from === "checkout" && !state.personal ? state.project : null;
    const git = project === null ? undefined : gits.get(project);
    const press = project === null ? undefined : commits.get(project);
    const key = project !== null && git && (git.changed || git.in_head) ? JSON.stringify([project, git, press ?? null]) : "";
    if (box.dataset.key === key)
        return;
    box.dataset.key = key;
    box.hidden = !key;
    if (project === null || !git || !key)
        return box.replaceChildren();
    if (box.dataset.project !== project)
        box.replaceChildren();
    box.dataset.project = project;
    const leftOut = git.left_out.map((why, i) => {
        const note = text("p", why, "map-scan-sub map-commit-note");
        note.dataset.key = `commit left out ${i}`;
        return note;
    });
    if (!git.changed)
        return patch(box, [text("span", git.pushed ? "Open a PR to bring it to the default branch" : "Push it, or open a PR, to share it", "map-commit-line"), ...leftOut]);
    const words = press?.busy ? "Committing…" : git.in_head ? "Commit map changes" : "Commit map";
    const button = text("button", words, "btn small primary");
    button.type = "button";
    button.dataset.key = `commit ${project}`;
    pressable(button, null, () => {
        if (isUnavailable(button) || commits.get(project)?.busy)
            return;
        commits.set(project, { busy: true, note: null });
        redraw();
        invoke("map_git_commit", { project })
            .then((after) => {
            gits.set(project, after);
            commits.delete(project);
        }, (why) => {
            failure("map_git_commit")(why);
            commits.set(project, { busy: false, note: messageOf(why) });
        })
            .then(redraw);
    });
    const on = git.branch ? `on ${git.branch}` : "on this detached HEAD";
    availability(button, `Commit system-map.json and the setup files plotkeeper wrote ${on}, with your git identity. Nothing is pushed, and your other changes stay as they are.`, press?.busy ? "The commit is on its way" : null);
    const shown = [button, ...leftOut];
    if (press?.note) {
        const note = text("p", `That did not go through: ${press.note}`, "map-scan-why map-commit-note");
        note.dataset.key = "commit note";
        note.setAttribute("role", "status");
        shown.push(note);
    }
    patch(box, shown);
}
