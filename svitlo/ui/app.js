"use strict";
const { invoke } = window.__TAURI__.core;
const { listen } = window.__TAURI__.event;
const $ = (id) => document.getElementById(id);

/* ============ власний випадаючий список (datalist у WebView2 ненадійний) ============ */

document.head.appendChild(
  Object.assign(document.createElement("style"), {
    textContent: `
.combo{position:relative}
.combo ul{position:absolute;z-index:20;left:0;right:0;top:100%;margin:4px 0 0;padding:4px;list-style:none;max-height:230px;overflow:auto;background:var(--card);border:1px solid var(--line);border-radius:9px;box-shadow:0 6px 20px rgba(0,0,0,.18)}
.combo li{padding:7px 9px;border-radius:6px;cursor:pointer}
.combo li.active,.combo li:hover{background:var(--track)}
.combo li.empty{color:var(--muted);cursor:default}
.combo li.empty:hover{background:transparent}`,
  })
);
document.querySelectorAll("datalist").forEach((d) => d.remove());

/**
 * items(): [{label, alt?, data}]; onPick(item); onEdit() — користувач змінює текст (скидає попередній вибір).
 * Повертає { set(label), refresh() }.
 */
function makeCombo(input, { items, emptyText, onPick, onEdit, onFocus }) {
  input.removeAttribute("list");
  const box = document.createElement("div");
  box.className = "combo";
  input.parentNode.insertBefore(box, input);
  box.appendChild(input);
  const ul = document.createElement("ul");
  ul.hidden = true;
  box.appendChild(ul);

  const norm = (t) => t.trim().toLowerCase();
  let shown = [];
  let active = -1;
  let picked = false;

  const close = () => {
    ul.hidden = true;
    active = -1;
  };
  const pick = (it) => {
    input.value = it.label;
    picked = true;
    close();
    onPick(it);
  };
  const render = () => {
    const q = norm(input.value);
    const all = items();
    const starts = [];
    const inc = [];
    for (const it of all) {
      const l = norm(it.label);
      if (!q || l.startsWith(q)) starts.push(it);
      else if (l.includes(q)) inc.push(it);
    }
    shown = starts.concat(inc).slice(0, 60);
    ul.replaceChildren();
    if (shown.length === 0) {
      const li = document.createElement("li");
      li.className = "empty";
      li.textContent = all.length ? "Нічого не знайдено" : emptyText();
      ul.appendChild(li);
    }
    for (const it of shown) {
      const li = document.createElement("li");
      li.textContent = it.label;
      li.addEventListener("mousedown", (e) => {
        e.preventDefault();
        pick(it);
      });
      ul.appendChild(li);
    }
    ul.hidden = input.disabled || document.activeElement !== input;
    active = -1;
  };
  const setActive = (i) => {
    const lis = [...ul.querySelectorAll("li:not(.empty)")];
    lis.forEach((l) => l.classList.remove("active"));
    active = Math.max(0, Math.min(i, lis.length - 1));
    if (lis[active]) {
      lis[active].classList.add("active");
      lis[active].scrollIntoView({ block: "nearest" });
    }
  };

  input.addEventListener("focus", () => {
    if (onFocus) onFocus();
    render();
  });
  input.addEventListener("input", () => {
    picked = false;
    onEdit();
    render();
  });
  input.addEventListener("keydown", (e) => {
    if (e.key === "ArrowDown") {
      e.preventDefault();
      if (ul.hidden) render();
      setActive(active + 1);
    } else if (e.key === "ArrowUp") {
      e.preventDefault();
      setActive(active - 1);
    } else if (e.key === "Enter") {
      const it = shown[active >= 0 ? active : 0];
      if (it && !ul.hidden) {
        e.preventDefault();
        pick(it);
      }
    } else if (e.key === "Escape") {
      close();
    }
  });
  input.addEventListener("blur", () => {
    // повна назва без вибору зі списку («Львів») — приймаємо, якщо збіг єдиний
    if (!picked && input.value.trim()) {
      const q = norm(input.value);
      const exact = items().filter((it) => norm(it.label) === q || (it.alt && norm(it.alt) === q));
      if (exact.length === 1) pick(exact[0]);
    }
    close();
  });

  return {
    set(label) {
      input.value = label;
      picked = !!label;
      close();
    },
    refresh: render,
  };
}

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
  chip.textContent = v.group === "TEST" ? "Тест" : "Черга " + v.group;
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
let cityItems = [];
let streetItems = [];
let citiesLoading = false;
let citiesError = "";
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
  if (cities.length || citiesLoading) return;
  citiesLoading = true;
  citiesError = "";
  cityCombo.refresh();
  try {
    cities = await invoke("list_cities");
    cityItems = cities.map((c) => ({ label: cityLabel(c), alt: c.name, data: c }));
  } catch (e) {
    citiesError = String(e);
  } finally {
    citiesLoading = false;
    cityCombo.refresh();
  }
}

function resetStreets() {
  draft.streetId = null;
  draft.streetName = "";
  draft.building = "";
  streetCombo.set("");
  $("street").disabled = true;
  streetItems = [];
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
    const counts = new Map();
    streets.forEach((st) => counts.set(st.name, (counts.get(st.name) || 0) + 1));
    streetItems = streets.map((st) => ({
      label: counts.get(st.name) > 1 ? `${st.name} [${st.id}]` : st.name,
      alt: st.name,
      data: st,
    }));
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
  for (const g of groups) {
    gsel.appendChild(new Option(g === "TEST" ? "Тест — відключення через 1,5 хв" : g, g));
  }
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

  cityCombo.set("");
  resetStreets();
  await ensureCities();
  if (s.cityId) {
    const c = cities.find((x) => x.id === s.cityId);
    cityCombo.set(c ? cityLabel(c) : s.cityName);
    if (s.mode === "address") {
      await loadStreets(s.cityId);
      if (s.streetId) {
        const entry = streetItems.find((it) => it.data.id === s.streetId);
        if (entry) {
          streetCombo.set(entry.label);
          draft.streetId = s.streetId;
          draft.streetName = entry.data.name;
          await loadBuildings(s.cityId, s.streetId, s.building);
        }
      }
    }
  } else if (s.cityName) {
    cityCombo.set(s.cityName);
  }
}

const cityCombo = makeCombo($("city"), {
  items: () => cityItems,
  emptyText: () =>
    citiesLoading
      ? "Завантажую список…"
      : citiesError
      ? "Не вдалося завантажити список: " + citiesError + " (клацніть у поле, щоб повторити)"
      : "Список порожній",
  onFocus: () => {
    if (!cities.length && !citiesLoading) ensureCities();
  },
  onEdit: () => {
    setError("");
    draft.cityId = null;
    draft.cityName = $("city").value.trim();
    resetStreets();
  },
  onPick: async (it) => {
    setError("");
    draft.cityId = it.data.id;
    draft.cityName = it.data.name;
    resetStreets();
    if (draft.mode === "address") await loadStreets(it.data.id);
  },
});

const streetCombo = makeCombo($("street"), {
  items: () => streetItems,
  emptyText: () => "Немає вулиць",
  onEdit: () => {
    setError("");
    draft.streetId = null;
    resetBuildings();
  },
  onPick: async (it) => {
    draft.streetId = it.data.id;
    draft.streetName = it.data.name;
    resetBuildings();
    await loadBuildings(draft.cityId, it.data.id, null);
  },
});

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
