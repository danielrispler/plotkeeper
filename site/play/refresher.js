import { isObject } from "./settings.js";
const named = (value, fields) => isObject(value) && fields.every((field) => typeof value[field] === "string");
const isPart = (value) => named(value, ["id"]);
const isLink = (value) => named(value, ["id", "from", "to"]);
const isFlow = (value) => named(value, ["id", "name"]);
const isHop = (value) => named(value, ["link", "text"]);
const listOf = (value, is) => (Array.isArray(value) ? value.filter(is) : []);
export function refresherOf(source, part) {
    let file;
    try {
        file = JSON.parse(source);
    }
    catch {
        return null;
    }
    if (!isObject(file))
        return null;
    const parts = listOf(file.parts, isPart);
    if (!parts.some((each) => each.id === part))
        return null;
    const ids = new Set(listOf(file.links, isLink).flatMap((link) => (link.from === part || link.to === part ? [link.id] : [])));
    const flows = listOf(file.flows, isFlow)
        .map((flow) => ({ id: flow.id, name: flow.name, hops: listOf(flow.hops, isHop).filter((hop) => ids.has(hop.link)).map((hop) => hop.text) }))
        .filter((flow) => flow.hops.length > 0);
    return { flows };
}
const weeks = { 1: 3, 2: 6, 3: 12 };
export const staleWords = (band) => `You last engaged with this part ${weeks[band] ?? 3} weeks or more ago`;
