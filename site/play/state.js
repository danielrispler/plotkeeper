import { initial } from "./settings.js";
export const studio = {
    listed: [],
    projects: [],
    selection: null,
    pending: null,
    missed: false,
    cards: { brief: null, goal: null, answers: [], open: [], design: [], decisions: [], risk_notes: [], decision_notes: [] },
    focus: false,
    files: initial,
    texts: { settings: null, keymap: null },
    plan: null,
    planPreview: null,
};
export const setListed = (sessions) => {
    studio.listed = sessions;
};
export const setProjects = (projects) => {
    studio.projects = projects;
};
export const setSelection = (selection) => {
    studio.selection = selection;
};
export const setPending = (pending) => {
    studio.pending = pending;
};
export const setMissed = (missed) => {
    studio.missed = missed;
};
export const setCards = (cards) => {
    studio.cards = cards;
};
export const setPlan = (plan) => {
    if (JSON.stringify(plan) === JSON.stringify(studio.plan))
        return;
    studio.plan = plan;
    studio.planPreview = null;
    window.dispatchEvent(new Event("plan"));
};
export const setPlanPreview = (step) => {
    if (step === studio.planPreview)
        return;
    studio.planPreview = step;
    window.dispatchEvent(new Event("plan"));
};
export const setFocus = (focus) => {
    studio.focus = focus;
};
export const setSettings = (texts, files) => {
    studio.texts = texts;
    studio.files = files;
};
export function isSelected(session, agent) {
    const shown = studio.pending ?? (studio.selection && { id: studio.selection.session.id, agent: studio.selection.agent });
    return shown?.id === session && (agent === undefined || shown.agent === agent);
}
