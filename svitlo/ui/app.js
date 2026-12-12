"use strict";
const { invoke } = window.__TAURI__.core;
const { listen } = window.__TAURI__.event;
const $ = (id) => document.getElementById(id);

/* ============ головний екран ============ */

function pill(text, cls) {
  const s = document.createElement("span");
  s.className = "pill" + (cls ? " " + cls : "");
  s.textContent = text;
  return s;
}

function dayCard(day, nowMin, isToday, emptyText) {
  const card = document.createElement("div");
  card.className = "day";
  const h = document.createElement("h3");
  h.textContent = day ? day.title : emptyText.title;
  card.appendChild(h);
  const row = document.createElement("div");
  row.className = "pills";
  if (!day) {
    const n = document.createElement("span");
    n.className = "none";
    n.textContent = emptyText.body;
    row.appendChild(n);
  } else if (day.intervals.length === 0) {
    const n = document.createElement("span");
    n.className = "none";
    n.textContent = "Відключень не заплановано";
    row.appendChild(n);
  } else {
    for (const iv of day.intervals) {
      let cls = "";
      if (isToday) {
        if (nowMin >= iv.start && nowMin < iv.end) cls = "now";
        else if (iv.end <= nowMin) cls = "past";
      }
      row.appendChild(pill(iv.label, cls));
    }
  }
  card.appendChild(row);
  return card;
}

function render(v) {
  const bulb = $("bulb");
  bulb.setAttribute("class", "bulb " + v.state);
  const h1 = $("headline");
  h1.textContent = v.headline;
  h1.className = v.state;
  $("detail").textContent = v.detail;

  const chip = $("group-chip");
  chip.hidden = !v.configured || !v.group;
  chip.textContent = "Черга " + v.group;
  $("address").textContent = v.configured ? v.address : "";

  // шкала доби
  const tl = $("timeline");
  tl.querySelectorAll(".seg").forEach((n) => n.remove());
  $("timeline-wrap").hidden = !v.today;
  if (v.today) {
    for (const iv of v.today.intervals) {
      const seg = document.createElement("div");
      seg.className = "seg";
      seg.style.left = (iv.start / 1440) * 100 + "%";
      seg.style.width = ((iv.end - iv.start) / 1440) * 100 + "%";
      tl.insertBefore(seg, $("now-marker"));
    }
    $("now-marker").style.left = `calc(${(v.nowMin / 1440) * 100}% - 1px)`;
  }

  // картки днів
  const days = $("days");
  days.replaceChildren();
  if (v.configured) {
    days.appendChild(
      dayCard(v.today, v.nowMin, true, { title: "Сьогодні", body: "Немає даних про графік на сьогодні" })
    );
    days.appendChild(
      dayCard(v.tomorrow, v.nowMin, false, {
        title: "Завтра",
        body: "Графік на завтра ще не опубліковано",
      })
    );
  }

  const err = $("error");
  err.hidden = !v.error;
  err.textContent = v.error ? "Не вдалося оновити графік: " + v.error : "";

  const meta = $("footer-meta");
  meta.replaceChildren();
  for (const t of [
    v.scheduleUpdated && "Графік на сайті: " + v.scheduleUpdated,
    v.lastChecked && "Перевірено: " + v.lastChecked,
  ]) {
    if (!t) continue;
    const d = document.createElement("div");
    d.textContent = t;
    meta.appendChild(d);
  }
}

/* ============ налаштування ============ */

const cityLabel = (c) => (c.otg ? `${c.name} (${c.otg})` : c.name);
let cities = [];
const cityByLabel = new Map();
const streetByLabel = new Map();
let buildings = new Map(); // назва -> {name, group, ambiguous}
let draft = null;

function showView(name) {
  $("view-status").hidden = name !== "status";
  $("view-settings").hidden = name !== "settings";
}

function setError(msg) {
  const e = $("settings-error");
  e.hidden = !msg;
  e.textContent = msg || "";
}

function setMode(mode) {
  draft.mode = mode;
  document.querySelectorAll("#mode-switch button").forEach((b) =>
    b.classList.toggle("active", b.dataset.mode === mode)
  );
  $("address-fields").hidden = mode !== "address";
  $("manual-fields").hidden = mode !== "manual";
  $("city-label").textContent = mode === "address" ? "Населений пункт" : "Населений пункт (необов'язково)";
}

async function ensureCities() {
  if (cities.length) return;
  $("city").placeholder = "Завантажую список…";
  try {
    cities = await invoke("list_cities");
  } catch (e) {
    setError("Не вдалося завантажити список населених пунктів: " + e);
    $("city").placeholder = "Почніть вводити назву";
    return;
  }
  const dl = $("city-list");
  const frag = document.createDocumentFragment();
  cityByLabel.clear();
  for (const c of cities) {
    const label = cityLabel(c);
    cityByLabel.set(label, c);
    const o = document.createElement("option");
    o.value = label;
    frag.appendChild(o);
  }
  dl.replaceChildren(frag);
  $("city").placeholder = "Почніть вводити назву, напр. Львів";
}

function resetStreets() {
  draft.streetId = null;
  draft.streetName = "";
  draft.building = "";
  $("street").value = "";
  $("street").disabled = true;
  $("street-list").replaceChildren();
  streetByLabel.clear();
  resetBuildings();
}

function resetBuildings() {
  buildings = new Map();
  const sel = $("building");
  sel.replaceChildren(new Option("—", ""));
  sel.disabled = true;
  draft.building = "";
  showResolved();
}

function showResolved() {
  const p = $("resolved");
  const b = buildings.get($("building").value);
  p.hidden = !b;
  if (b) {
    p.textContent =
      `Черга для цього будинку: ${b.group}` +
      (b.ambiguous ? " (для цього номера в базі є записи з різними чергами — взято найпоширенішу)" : "");
  }
}

async function loadStreets(cityId) {
  try {
    const streets = await invoke("list_streets", { cityId });
    const frag = document.createDocumentFragment();
    streetByLabel.clear();
    const counts = new Map();
    streets.forEach((s) => counts.set(s.name, (counts.get(s.name) || 0) + 1));
    for (const s of streets) {
      const label = counts.get(s.name) > 1 ? `${s.name} [${s.id}]` : s.name;
      streetByLabel.set(label, s);
      const o = document.createElement("option");
      o.value = label;
      frag.appendChild(o);
    }
    $("street-list").replaceChildren(frag);
    $("street").disabled = false;
    if (streets.length === 0) {
      setError("Для цього населеного пункту в базі немає вулиць — оберіть режим «Вручну (черга)».");
    }
  } catch (e) {
    setError("Не вдалося завантажити вулиці: " + e);
  }
}

async function loadBuildings(cityId, streetId, preselect) {
  try {
    const list = await invoke("list_buildings", { cityId, streetId });
    buildings = new Map(list.map((b) => [b.name, b]));
    const sel = $("building");
    sel.replaceChildren(new Option("Оберіть будинок", ""));
    for (const b of list) sel.appendChild(new Option(b.name, b.name));
    sel.disabled = false;
    if (preselect && buildings.has(preselect)) sel.value = preselect;
    draft.building = sel.value;
    showResolved();
  } catch (e) {
    setError("Не вдалося завантажити будинки: " + e);
  }
}

function renderLeads() {
  const box = $("leads");
  box.replaceChildren();
  if (draft.leads.length === 0) {
    const n = document.createElement("span");
    n.className = "muted";
    n.textContent = "Сповіщення вимкнені";
    box.appendChild(n);
  }
  for (const m of draft.leads) {
    const el = document.createElement("span");
    el.className = "lead";
    el.append(`${m} хв`);
    const x = document.createElement("button");
    x.type = "button";
    x.title = "Прибрати";
    x.textContent = "×";
    x.onclick = () => {
      draft.leads = draft.leads.filter((l) => l !== m);
      renderLeads();
    };
    el.appendChild(x);
    box.appendChild(el);
  }
}

async function openSettings() {
  setError("");
  showView("settings");
  const [s, groups] = await Promise.all([invoke("get_settings"), invoke("list_groups")]);
  draft = { ...s };

  const gsel = $("group");
  gsel.replaceChildren();
  for (const g of groups) gsel.appendChild(new Option(g, g));
  gsel.value = groups.includes(s.group) ? s.group : groups.includes("3.1") ? "3.1" : groups[0];

  $("interval").value = String(s.checkIntervalMin);
  if (![...$("interval").options].some((o) => o.value === String(s.checkIntervalMin))) {
    $("interval").appendChild(new Option(`${s.checkIntervalMin} хв`, String(s.checkIntervalMin)));
    $("interval").value = String(s.checkIntervalMin);
  }
  $("notify-changes").checked = s.notifyChanges;
  $("autostart").checked = s.autostart;
  setMode(s.mode);
  renderLeads();

  $("city").value = "";
  resetStreets();
  await ensureCities();
  if (s.cityId) {
    const c = cities.find((x) => x.id === s.cityId);
    $("city").value = c ? cityLabel(c) : s.cityName;
    if (s.mode === "address") {
      await loadStreets(s.cityId);
      if (s.streetId) {
        const entry = [...streetByLabel.entries()].find(([, st]) => st.id === s.streetId);
        if (entry) {
          $("street").value = entry[0];
          draft.streetId = s.streetId;
          draft.streetName = entry[1].name;
          await loadBuildings(s.cityId, s.streetId, s.building);
        }
      }
    }
  } else if (s.cityName) {
    $("city").value = s.cityName;
  }
}

async function onCityInput() {
  const c = cityByLabel.get($("city").value);
  setError("");
  if (!c) {
    draft.cityId = null;
    draft.cityName = $("city").value.trim();
    resetStreets();
    return;
  }
  if (draft.cityId === c.id) return;
  draft.cityId = c.id;
  draft.cityName = c.name;
  resetStreets();
  if (draft.mode === "address") await loadStreets(c.id);
}

async function onStreetInput() {
  const s = streetByLabel.get($("street").value);
  setError("");
  if (!s) {
    resetBuildings();
    draft.streetId = null;
    return;
  }
  if (draft.streetId === s.id) return;
  draft.streetId = s.id;
  draft.streetName = s.name;
  resetBuildings();
  await loadBuildings(draft.cityId, s.id, null);
}

async function save() {
  setError("");
  draft.building = $("building").value;
  draft.group = $("group").value;
  draft.checkIntervalMin = parseInt($("interval").value, 10);
  draft.notifyChanges = $("notify-changes").checked;
  draft.autostart = $("autostart").checked;
  if (draft.mode === "address") {
    if (!draft.cityId) return setError("Оберіть населений пункт зі списку підказок");
    if (!draft.streetId) return setError("Оберіть вулицю зі списку підказок");
    if (!draft.building) return setError("Оберіть номер будинку");
  }
  $("btn-save").disabled = true;
  try {
    const v = await invoke("save_settings", { settings: draft });
    render(v);
    showView("status");
  } catch (e) {
    setError(String(e));
  } finally {
    $("btn-save").disabled = false;
  }
}

/* ============ події ============ */

$("btn-settings").onclick = openSettings;
$("btn-cancel").onclick = () => showView("status");
$("btn-save").onclick = save;
$("btn-test").onclick = () => invoke("test_notification");
$("btn-refresh").onclick = async (ev) => {
  const b = ev.currentTarget;
  b.disabled = true;
  await invoke("refresh_now");
  setTimeout(() => (b.disabled = false), 2500);
};
document.querySelectorAll("#mode-switch button").forEach((b) => {
  b.onclick = async () => {
    setMode(b.dataset.mode);
    if (b.dataset.mode === "address" && draft.cityId && $("street").disabled) await loadStreets(draft.cityId);
  };
});
$("city").addEventListener("input", onCityInput);
$("street").addEventListener("input", onStreetInput);
$("building").addEventListener("change", () => {
  draft.building = $("building").value;
  showResolved();
});
$("lead-add").onclick = () => {
  const n = parseInt($("lead-input").value, 10);
  if (!Number.isFinite(n) || n < 1 || n > 720) return setError("Вкажіть число хвилин від 1 до 720");
  setError("");
  if (!draft.leads.includes(n)) draft.leads = [...draft.leads, n].sort((a, b) => b - a);
  $("lead-input").value = "";
  renderLeads();
};

(async function init() {
  await listen("status", (e) => render(e.payload));
  render(await invoke("get_status"));
  const s = await invoke("get_settings");
  if (!s.configured) openSettings();
})();
