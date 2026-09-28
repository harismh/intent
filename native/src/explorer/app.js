"use strict";

const $ = (id) => document.getElementById(id);
const state = {
  model: null, token: null, byId: new Map(), selected: null,
  query: "", context: "", target: "", incomingAll: false, outgoingAll: false
};
const text = (value) => value == null ? "" : String(value);
const node = (tag, className, content) => {
  const item = document.createElement(tag);
  if (className) item.className = className;
  if (content != null) item.textContent = text(content);
  return item;
};
const contextOf = (spec) => spec.source.path.split("/").slice(0, -1).join("/") || ".";
const labelOf = (spec) => (spec.name || spec.id).split("/").pop();
const shortKind = (kind) => ({ module: "M", entity: "E", rule: "R", surface: "S", contract: "C", question: "?", value: "V" })[kind] || "◇";
const reducedMotion = () => window.matchMedia("(prefers-reduced-motion: reduce)").matches;
let toastTimer;
let highlightTimer;

function toast(message, error = false) {
  const element = $("toast");
  element.textContent = message;
  element.classList.toggle("error", error);
  element.classList.add("show");
  clearTimeout(toastTimer);
  toastTimer = setTimeout(() => element.classList.remove("show"), 3500);
}

async function openFile(path, line = 1) {
  try {
    const response = await fetch("/open", {
      method: "POST", headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ token: state.token, path, line })
    });
    const result = await response.json();
    if (!response.ok) throw new Error(result.error || "Could not open file");
    toast(`Sent ${path} to your editor`);
  } catch (error) { toast(error.message, true); }
}

function visibleSpecs() {
  if (!state.model) return [];
  return state.model.specs.filter((spec) => {
    const query = state.query.toLowerCase();
    const matchesText = !query || [spec.id, spec.name, spec.kind, spec.source.path]
      .some((part) => text(part).toLowerCase().includes(query));
    return matchesText && (!state.context || contextOf(spec) === state.context)
      && (!state.target || spec.bindings.some((binding) => binding.target_id === state.target));
  }).sort((left, right) => contextOf(left).localeCompare(contextOf(right)) || labelOf(left).localeCompare(labelOf(right)));
}

function revealIndexButton(button) {
  const list = $("specList"), box = list.getBoundingClientRect(), item = button.getBoundingClientRect();
  if (item.top < box.top) list.scrollTop += item.top - box.top - 8;
  else if (item.bottom > box.bottom) list.scrollTop += item.bottom - box.bottom + 8;
}

function focusSelection(place) {
  if (place === "index") {
    const button = [...$("specList").querySelectorAll("button[data-spec-id]")]
      .find((item) => item.dataset.specId === state.selected);
    if (button) { revealIndexButton(button); button.focus({ preventScroll: true }); }
  } else if (place === "graph") $("focusCard")?.focus({ preventScroll: true });
  else if (place === "details") $("detailTitle")?.focus({ preventScroll: true });
}

function select(id, options = {}) {
  if (!state.byId.has(id)) return;
  const changed = state.selected !== id;
  if (changed) { state.incomingAll = false; state.outgoingAll = false; }
  state.selected = id;
  const hash = `#${encodeURIComponent(id)}`;
  if (options.history === "replace") window.history.replaceState(null, "", hash);
  else if (options.history !== "none" && changed) window.history.pushState(null, "", hash);
  renderIndex(); renderMap(); renderDetails();
  requestAnimationFrame(() => {
    const button = [...$("specList").querySelectorAll("button[data-spec-id]")]
      .find((item) => item.dataset.specId === state.selected);
    if (button) revealIndexButton(button);
    if (options.focus) focusSelection(options.focus);
  });
}

function syncFromHash() {
  if (!state.model) return;
  let requested = "";
  try { requested = decodeURIComponent(location.hash.slice(1)); } catch (_) { /* Keep the current selection. */ }
  if (state.byId.has(requested)) select(requested, { history: "none" });
}

function renderIndex() {
  const list = $("specList"); list.replaceChildren();
  const specs = visibleSpecs();
  $("visibleCount").textContent = `${specs.length} / ${state.model.specs.length}`;
  let group = "";
  for (const spec of specs) {
    const nextGroup = contextOf(spec);
    if (nextGroup !== group) {
      group = nextGroup;
      list.append(node("div", "group-label", group === "." ? "Root catalog" : group));
    }
    const button = node("button", `spec-item${spec.id === state.selected ? " selected" : ""}`);
    button.type = "button"; button.dataset.specId = spec.id; button.title = spec.id;
    if (spec.id === state.selected) button.setAttribute("aria-current", "true");
    button.append(node("span", "spec-symbol", shortKind(spec.kind)));
    const copy = node("span", "spec-copy");
    copy.append(node("strong", "", labelOf(spec)), node("small", "", spec.id));
    button.append(copy);
    if (spec.bindings.length) button.append(node("span", "spec-targets", `${spec.bindings.length} targets`));
    button.addEventListener("click", () => select(spec.id, { focus: "index" }));
    list.append(button);
  }
  if (!specs.length) list.append(node("p", "empty", "No specs match these filters."));
  $("selectionNotice").hidden = !state.selected || specs.some((spec) => spec.id === state.selected);
}

function groupEdges(edges, endpoint) {
  const groups = new Map();
  for (const edge of edges) {
    const id = edge[endpoint];
    if (!state.byId.has(id)) continue;
    if (!groups.has(id)) groups.set(id, { spec: state.byId.get(id), relations: [] });
    const group = groups.get(id);
    if (!group.relations.includes(edge.relation)) group.relations.push(edge.relation);
  }
  return [...groups.values()].sort((left, right) => labelOf(left.spec).localeCompare(labelOf(right.spec)));
}

function relationBadges(relations) {
  const row = node("span", "relation-badges");
  for (const relation of relations) row.append(node("span", "relation-badge", relation));
  return row;
}

function mapCard(spec, role, relations = [], direction = "") {
  const card = node(role === "focus" ? "div" : "button", `map-card ${role}`);
  if (role === "focus") { card.tabIndex = -1; card.setAttribute("aria-label", `Selected intent: ${spec.name || spec.id}`); }
  else {
    card.type = "button";
    card.setAttribute("aria-label", `${direction} relationship with ${spec.name || spec.id}: ${relations.join(", ")}`);
    card.addEventListener("click", () => select(spec.id, { focus: "graph" }));
  }
  card.append(node("span", "map-type", role === "focus" ? spec.kind : `${direction} spec`));
  card.append(node("strong", "", labelOf(spec)), node("small", "", spec.id));
  if (relations.length) card.append(relationBadges(relations));
  return card;
}

function appendRelationships(column, groups, direction, expanded, setExpanded) {
  if (!groups.length) column.append(node("div", "map-empty", `No ${direction.toLowerCase()} spec relationships`));
  for (const group of (expanded ? groups : groups.slice(0, 7))) {
    const card = mapCard(group.spec, "related", group.relations, direction);
    card.dataset[direction === "Incoming" ? "edgeFrom" : "edgeTo"] = group.spec.id;
    column.append(card);
  }
  if (groups.length > 7) {
    const toggle = node("button", "more-action", expanded ? "Show fewer" : `Show all ${groups.length} related specs`);
    toggle.type = "button"; toggle.dataset.direction = direction;
    toggle.addEventListener("click", () => {
      setExpanded(!expanded); renderMap();
      requestAnimationFrame(() => $("graphStage").querySelector(`[data-direction="${direction}"]`)?.focus({ preventScroll: true }));
    });
    column.append(toggle);
  }
}

function navigateTarget(id) {
  const card = $("target-" + id), container = $("details");
  if (!card) return;
  const withinPanel = container.scrollHeight > container.clientHeight + 2;
  if (withinPanel) {
    const offset = card.getBoundingClientRect().top - container.getBoundingClientRect().top;
    container.scrollTo({ top: container.scrollTop + offset - 16, behavior: reducedMotion() ? "instant" : "smooth" });
  } else card.scrollIntoView({ behavior: reducedMotion() ? "instant" : "smooth", block: "center" });
  card.querySelector(".target-heading")?.focus({ preventScroll: true });
  document.querySelectorAll(".target-card.emphasized").forEach((item) => item.classList.remove("emphasized"));
  card.classList.add("emphasized");
  clearTimeout(highlightTimer);
  highlightTimer = setTimeout(() => card.classList.remove("emphasized"), 1800);
}

function renderMap() {
  const spec = state.byId.get(state.selected); if (!spec) return;
  $("graphIntro").textContent = `${spec.source.path}:${spec.source.line} · ${spec.kind} · ${spec.bindings.length} declared target binding${spec.bindings.length === 1 ? "" : "s"}`;
  const incoming = groupEdges(state.model.relations.filter((edge) => edge.to === spec.id), "from");
  const outgoing = groupEdges(state.model.relations.filter((edge) => edge.from === spec.id), "to");
  const columns = $("graphColumns"); columns.replaceChildren();
  const left = node("div", "map-col incoming-col"), middle = node("div", "map-col focus-col"), right = node("div", "map-col outgoing-col");
  left.append(node("div", "map-col-label", "Incoming · related specs"));
  middle.append(node("div", "map-col-label", "Selected intent"));
  right.append(node("div", "map-col-label", "Outgoing · related specs"));
  appendRelationships(left, incoming, "Incoming", state.incomingAll, (value) => { state.incomingAll = value; });
  middle.append(mapCard(spec, "focus")); middle.lastChild.id = "focusCard";
  appendRelationships(right, outgoing, "Outgoing", state.outgoingAll, (value) => { state.outgoingAll = value; });
  if (spec.bindings.length) right.append(node("div", "map-col-label target-label", "Declared target bindings"));
  for (const binding of spec.bindings) {
    const card = node("button", "map-card target"); card.type = "button"; card.dataset.target = binding.target_id;
    card.setAttribute("aria-label", `Inspect declared ${binding.target_id} target binding and files`);
    card.append(node("span", "map-type", "Target binding"), node("strong", "", binding.target_id), node("small", "", binding.symbol));
    card.addEventListener("click", () => navigateTarget(binding.target_id));
    right.append(card);
  }
  columns.append(left, middle, right);
  requestAnimationFrame(drawLines);
}

function drawLines() {
  const stage = $("graphStage"), columns = $("graphColumns"), svg = $("graphLines"), focus = $("focusCard");
  if (!focus || !stage || !columns) return;
  const compact = stage.clientWidth < 680;
  stage.classList.toggle("compact", compact);
  svg.replaceChildren();
  if (compact) { svg.style.width = "0px"; svg.style.height = "0px"; return; }
  const width = Math.max(columns.offsetWidth, stage.clientWidth);
  const height = Math.max(columns.offsetHeight, stage.clientHeight);
  svg.style.width = `${width}px`; svg.style.height = `${height}px`;
  svg.setAttribute("viewBox", `0 0 ${width} ${height}`);
  const base = stage.getBoundingClientRect();
  const point = (element, side) => {
    const box = element.getBoundingClientRect();
    return [box.left - base.left + stage.scrollLeft + (side === "right" ? box.width : 0),
      box.top - base.top + stage.scrollTop + box.height / 2];
  };
  const connect = (from, to, color) => {
    const [x1, y1] = point(from, "right"), [x2, y2] = point(to, "left");
    const curve = Math.max(20, (x2 - x1) * .45);
    const path = document.createElementNS("http://www.w3.org/2000/svg", "path");
    path.setAttribute("d", `M${x1},${y1} C${x1 + curve},${y1} ${x2 - curve},${y2} ${x2},${y2}`);
    path.setAttribute("fill", "none"); path.setAttribute("stroke", color);
    path.setAttribute("stroke-width", "1.7"); path.setAttribute("opacity", ".75"); svg.append(path);
    const circle = document.createElementNS("http://www.w3.org/2000/svg", "circle");
    circle.setAttribute("cx", x2); circle.setAttribute("cy", y2); circle.setAttribute("r", "3");
    circle.setAttribute("fill", color); svg.append(circle);
  };
  stage.querySelectorAll("[data-edge-from]").forEach((card) => connect(card, focus, "#578d80"));
  stage.querySelectorAll("[data-edge-to]").forEach((card) => connect(focus, card, "#73d3ab"));
  stage.querySelectorAll("[data-target]").forEach((card) => connect(focus, card, "#a2b8df"));
}

function section(title) { const element = node("section", "detail-section"); element.append(node("h3", "", title)); return element; }
function fileButton(file, line, role) {
  const button = node("button", "file-button"); button.type = "button"; button.disabled = file.exists === false;
  const action = button.disabled ? "FILE MISSING" : role || "OPEN FILE ↗";
  button.append(node("span", "", file.path + (line > 1 ? `:${line}` : "")), node("span", "file-role", action));
  if (!button.disabled) button.addEventListener("click", () => openFile(file.path, line));
  return button;
}

function evidenceView(binding) {
  if (binding.support?.length) {
    const rows = binding.support;
    if (rows.every((row) => row.passing)) return { tone: "current", label: "Reviewed mapped tests pass · current" };
    if (rows.some((row) => row.mapping === "stale" || row.review === "stale" || row.observation?.currentness === "stale")) return { tone: "stale", label: "Support needs refresh" };
    if (rows.some((row) => row.observation?.outcome === "failed")) return { tone: "adverse", label: "Observed failure" };
    return { tone: "neutral", label: "Support incomplete · see obligations" };
  }
  const evidence = binding.evidence || "none", freshness = binding.freshness || "not-applicable";
  const labels = { "passing-tests": "Passing tests", failing: "Failing tests", blocked: "Blocked", none: "No observation" };
  const tone = evidence === "none" ? "neutral" : freshness === "stale" ? "stale" : evidence === "passing-tests" ? "current" : "adverse";
  const label = labels[evidence] || evidence;
  return { tone, label: freshness === "stale" ? `${label} · stale` : evidence === "none" ? label : `${label} · ${freshness}` };
}

function checkDetails(check) {
  const details = node("details", "check-detail"), summary = node("summary", "", check.id);
  summary.append(node("small", "", `${check.covers.length} mapped obligation${check.covers.length === 1 ? "" : "s"}`));
  details.append(summary);
  if (check.links && check.links.length) {
    for (const link of check.links) details.append(fileButton(link, link.line, "OPEN TEST ↗"));
  } else details.append(node("p", "scope-note", "No exact test location declared for this check."));
  const list = node("ul", "obligation-list");
  for (const obligation of check.covers) list.append(node("li", "", obligation));
  details.append(list);
  if (Array.isArray(check.cases) && check.cases.length) {
    details.append(node("p", "case-label", "Native case IDs"));
    const cases = node("ul", "obligation-list");
    for (const name of check.cases) cases.append(node("li", "", name));
    details.append(cases);
  }
  return details;
}

function renderDetails() {
  const spec = state.byId.get(state.selected), details = $("details");
  details.replaceChildren(); if (!spec) return;
  details.append(node("div", "detail-id", spec.id));
  const title = node("h2", "detail-title", spec.name || spec.id); title.id = "detailTitle"; title.tabIndex = -1; details.append(title);
  const badges = node("div", "badges");
  badges.append(node("span", "badge", spec.kind));
  badges.append(node("span", "badge neutral", spec.meaning || "authored"));
  details.append(badges);
  details.append(fileButton({ path: spec.source.path, exists: true }, spec.source.line, "OPEN SOURCE ↗"));
  if (state.model.assessment) {
    const accepted = state.model.assessment.accepted;
    details.append(node("p", "muted", accepted?.state === "accepted"
      ? `Workspace accepted commit: ${accepted.source_commit}. Current support is assessed separately.`
      : "No workspace adoption recorded. Passing support does not adopt a candidate."));
  }

  const targets = section(`Declared target bindings · ${spec.bindings.length}`);
  if (!spec.bindings.length) targets.append(node("p", "muted", "No target binding is declared for this spec."));
  for (const binding of spec.bindings) {
    const target = state.model.targets.find((entry) => entry.id === binding.target_id);
    const card = node("article", "target-card"); card.id = "target-" + binding.target_id;
    const heading = node("div", "target-heading"); heading.tabIndex = -1;
    const status = evidenceView(binding);
    heading.append(node("strong", "", binding.target_id), node("span", `evidence-status ${status.tone}`, status.label));
    card.append(heading, node("div", "target-symbol", binding.symbol));
    card.append(node("h4", "", "Implementation"));
    if (binding.implementation_links && binding.implementation_links.length) {
      for (const link of binding.implementation_links) card.append(fileButton(link, link.line, "OPEN CODE ↗"));
    } else card.append(node("p", "scope-note", "No exact code location declared for this binding."));
    const files = node("details", "target-files-disclosure");
    files.open = !(binding.implementation_links?.length && binding.checks.some((check) => check.links?.length));
    files.append(node("summary", "", `Declared target files · ${target?.files.length || 0}`));
    if (target && target.files.length) {
      for (const file of target.files) {
        files.append(fileButton(file, 1, file.role === "runner entry" ? "OPEN RUNNER FILE ↗" : "OPEN FILE ↗"));
      }
    } else files.append(node("p", "muted", "No target files declared."));
    files.append(node("p", "scope-note", "These files belong to the target; exact links are declared per binding or check."));
    card.append(files);
    card.append(node("h4", "", `Mapped checks · ${binding.checks.length}`));
    if (!binding.checks.length) card.append(node("p", "muted", "No check mapping declared."));
    for (const check of binding.checks) card.append(checkDetails(check));
    if (binding.support?.length) {
      const machine = binding.support.filter(row => row.reference.origin === "allium-plan");
      const prose = binding.support.filter(row => row.reference.origin === "declaration-review");
      card.append(node("p", "muted", `Planner obligations: ${machine.filter(row => row.passing).length}/${machine.length} passing support. Declaration reviews: ${prose.filter(row => row.review === "approved").length}/${prose.length} approved.`));
      card.append(node("p", "scope-note", "Prose is reviewed as a whole declaration; individual invariant coverage is not established. Counts are obligations, not native test executions."));
      const obligations = node("details", "detail-disclosure");
      obligations.append(node("summary", "", `Obligations · ${binding.support.length}`));
      for (const row of binding.support) {
        obligations.append(node("p", "muted", `${row.reference.obligation} (${row.reference.origin}): mapping ${row.mapping}; review ${row.review}; observation ${row.observation?.outcome || "missing"}${row.observation ? ` · ${row.observation.currentness}` : ""}.`));
      }
      card.append(obligations);
    }
    targets.append(card);
  }
  details.append(targets);

  if (spec.excerpt) {
    const source = node("details", "detail-disclosure");
    source.append(node("summary", "", "Authored source excerpt"), node("pre", "code-block", spec.excerpt));
    details.append(source);
  }
  const rationale = node("details", "detail-disclosure");
  let explained = 0;
  for (const record of state.model.assessment?.relationships || []) {
    for (const relation of record.relationships) {
      if (relation.behavior !== spec.id && relation.outcome !== spec.id && !relation.assumptions.includes(spec.id)) continue;
      explained++;
      rationale.append(node("p", "muted", `${record.rationale} (${record.current ? "current" : "stale"} judgment)`));
      for (const [role, id] of [["Behavior", relation.behavior], ["Outcome", relation.outcome], ...relation.assumptions.map((id) => ["Assumption", id])]) {
        const label = `${role}: ${state.byId.get(id)?.name || id}`;
        if (state.byId.has(id)) {
          const button = node("button", "file-button relation-button", label); button.type = "button";
          button.addEventListener("click", () => select(id, { focus: "details" })); rationale.append(button);
        } else rationale.append(node("p", "muted", `${label} · historical source unavailable`));
      }
    }
  }
  if (explained) { rationale.prepend(node("summary", "", `Intent and assumptions · ${explained}`)); details.append(rationale); }
  const related = state.model.relations.filter((edge) => edge.from === spec.id || edge.to === spec.id);
  const relationships = node("details", "detail-disclosure");
  relationships.append(node("summary", "", `Spec relationships · ${related.length}`));
  if (!related.length) relationships.append(node("p", "muted", "No direct semantic relationships in this graph."));
  for (const direction of ["Incoming", "Outgoing"]) {
    const groups = groupEdges(related.filter((edge) => direction === "Incoming" ? edge.to === spec.id : edge.from === spec.id), direction === "Incoming" ? "from" : "to");
    for (const group of groups) {
      const button = node("button", "file-button relation-button"); button.type = "button";
      button.append(node("span", "", `${direction === "Incoming" ? "←" : "→"} ${group.spec.name || group.spec.id}`), relationBadges(group.relations));
      button.setAttribute("aria-label", `${direction} relationship with ${group.spec.name || group.spec.id}: ${group.relations.join(", ")}`);
      button.addEventListener("click", () => select(group.spec.id, { focus: "details" }));
      relationships.append(button);
    }
  }
  details.append(relationships);
}

async function start() {
  try {
    const response = await fetch("/data");
    if (!response.ok) throw new Error(`Graph request failed (${response.status})`);
    const result = await response.json();
    state.model = result.model; state.token = result.token;
    state.byId = new Map(state.model.specs.map((spec) => [spec.id, spec]));
    $("loadError").hidden = true;
    $("projectName").textContent = state.model.project || "Current project";
    $("specCount").textContent = state.model.specs.length;
    $("targetCount").textContent = state.model.targets.length;
    $("bindingCount").textContent = state.model.specs.reduce((count, spec) => count + spec.bindings.length, 0);
    $("graphFingerprint").textContent = `graph ${state.model.fingerprint.slice(0, 10)}`;
    $("dataNote").textContent = state.model.note;
    const allContexts = node("option", "", "All contexts"); allContexts.value = "";
    $("contextFilter").replaceChildren(allContexts);
    for (const context of [...new Set(state.model.specs.map(contextOf))].sort()) {
      const option = node("option", "", context); option.value = context; $("contextFilter").append(option);
    }
    const allTargets = node("option", "", "All targets"); allTargets.value = "";
    $("targetFilter").replaceChildren(allTargets);
    for (const target of state.model.targets) {
      const option = node("option", "", target.id); option.value = target.id; $("targetFilter").append(option);
    }
    let requested = "";
    try { requested = decodeURIComponent(location.hash.slice(1)); } catch (_) { /* Use the first spec. */ }
    const first = state.model.specs.find((spec) => spec.bindings.length)?.id || state.model.specs[0]?.id;
    if (first) select(state.byId.has(requested) ? requested : first, { history: "replace" });
    else { renderIndex(); $("graphIntro").textContent = "No spec nodes in this project."; }
  } catch (error) {
    $("projectName").textContent = "Graph unavailable";
    $("loadErrorMessage").textContent = error.message;
    $("loadError").hidden = false;
    $("graphIntro").textContent = "Could not load the graph. Retry above.";
  }
}

$("search").addEventListener("input", (event) => { state.query = event.target.value; renderIndex(); });
$("contextFilter").addEventListener("change", (event) => { state.context = event.target.value; renderIndex(); });
$("targetFilter").addEventListener("change", (event) => { state.target = event.target.value; renderIndex(); });
$("clearFilters").addEventListener("click", () => {
  state.query = ""; state.context = ""; state.target = "";
  $("search").value = ""; $("contextFilter").value = ""; $("targetFilter").value = "";
  renderIndex(); focusSelection("index");
});
$("retryLoad").addEventListener("click", start);
document.addEventListener("keydown", (event) => {
  if (event.key === "/" && !["INPUT", "TEXTAREA", "SELECT"].includes(document.activeElement.tagName)) {
    event.preventDefault(); $("search").focus();
  }
  if (event.key === "Escape" && document.activeElement === $("search")) {
    $("search").value = ""; state.query = ""; renderIndex(); $("search").blur();
  }
});
window.addEventListener("popstate", syncFromHash);
window.addEventListener("hashchange", syncFromHash);
window.addEventListener("resize", () => requestAnimationFrame(drawLines));
const observer = new ResizeObserver(() => requestAnimationFrame(drawLines));
observer.observe($("graphStage")); observer.observe($("graphColumns"));
start();
