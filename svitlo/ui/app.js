"use strict";
const { invoke } = window.__TAURI__.core;
const { listen } = window.__TAURI__.event;
const $ = (id) => document.getElementById(id);

/* ============ мови ============ */

const DICT = {
  uk: {
    region: "Область", region_lviv: "Львівська область", region_ternopil: "Тернопільська область",
    region_odesa: "Одеська область", region_dnipro: "Дніпропетровська область", region_kyiv_oblast: "Київська область", region_kyiv: "м. Київ", region_zhytomyr: "Житомирська область", region_zaporizhzhia: "Запорізька область", region_cherkasy: "Черкаська область", region_mykolaiv: "Миколаївська область", region_rivne: "Рівненська область", region_khmelnytskyi: "Хмельницька область",
    hint_queue: "Для цієї області обирається лише черга — адреса не потрібна. Свою чергу можна дізнатися на сайті ДТЕК за адресою.",
    hint_addr: "Для цієї області графік доступний лише за адресою.",
    refresh: "Оновити", refresh_title: "Перевірити графік зараз", settings: "Налаштування",
    mode_address: "За адресою", mode_manual: "Вручну (черга)",
    city_label: "Населений пункт", city_label_opt: "Населений пункт (необов'язково)",
    city_ph: "Почніть вводити назву, напр. Львів", street: "Вулиця", street_ph: "Почніть вводити назву",
    building: "Будинок", group_label: "Черга (група відключень)",
    notif_h: "Сповіщення про відключення", leads_hint: "За скільки хвилин до відключення нагадувати:",
    min_ph: "хв", add: "Додати", test_notif: "Перевірити сповіщення",
    notify_state: "Сповіщати про початок і кінець відключення", sound: "Звук сповіщень про відключення",
    check_h: "Перевірка графіка", check_every: "Перевіряти зміни кожні",
    i15: "15 хвилин", i30: "30 хвилин", i60: "1 годину", i120: "2 години", i180: "3 години",
    notify_changes: "Сповіщати, коли графік змінився", autostart: "Запускати разом з Windows",
    app_h: "Застосунок", language: "Мова", uninstall: "Видалити програму…",
    uninstall_confirm: "Видалити Svitlo з комп'ютера? Застосунок закриється, а деінсталятор також приб'є записи в реєстрі.",
    cancel: "Скасувати", save: "Зберегти",
    snd_: "Без звуку", snd_Default: "Стандартний Windows", snd_IM: "Повідомлення (IM)", snd_Mail: "Пошта",
    snd_Reminder: "Нагадування", snd_SMS: "SMS", snd_Alarm: "Сигнал 1", snd_Alarm2: "Сигнал 2",
    snd_Call: "Дзвінок 1", snd_Call2: "Дзвінок 2", sound_play: "Прослухати звук",
    nothing_found: "Нічого не знайдено", no_outages_sched: "Відключень не заплановано",
    chip_test: "Тест", chip_group: "Черга {0}", today: "Сьогодні", tomorrow: "Завтра",
    no_today: "Немає даних про графік на сьогодні", no_tomorrow: "Графік на завтра ще не опубліковано",
    upd_err: "Не вдалося оновити графік: {0}", on_site: "Графік на сайті: {0}", checked: "Перевірено: {0}",
    resolved: "Черга для цього будинку: {0}",
    resolved_amb: " (для цього номера в базі є записи з різними чергами — взято найпоширенішу)",
    no_streets: "Для цього населеного пункту в базі немає вулиць — оберіть режим «Вручну (черга)».",
    err_streets: "Не вдалося завантажити вулиці: {0}", err_buildings: "Не вдалося завантажити будинки: {0}",
    pick_building: "Оберіть будинок", leads_off: "Сповіщення вимкнені", remove: "Прибрати", min_fmt: "{0} хв",
    test_opt: "Тест — відключення через 1,5 хв", cities_loading: "Завантажую список…",
    cities_err: "Не вдалося завантажити список: {0} (клацніть у поле, щоб повторити)", cities_empty: "Список порожній",
    no_streets_short: "Немає вулиць",
    need_city: "Оберіть населений пункт зі списку підказок", need_street: "Оберіть вулицю зі списку підказок",
    need_building: "Оберіть номер будинку", lead_range: "Вкажіть число хвилин від 1 до 720",
  },
  en: {
    region: "Region", region_lviv: "Lviv region", region_ternopil: "Ternopil region",
    region_odesa: "Odesa region", region_dnipro: "Dnipropetrovsk region", region_kyiv_oblast: "Kyiv region", region_kyiv: "Kyiv city", region_zhytomyr: "Zhytomyr region", region_zaporizhzhia: "Zaporizhzhia region", region_cherkasy: "Cherkasy region", region_mykolaiv: "Mykolaiv region", region_rivne: "Rivne region", region_khmelnytskyi: "Khmelnytskyi region",
    hint_queue: "Only the group is chosen for this region — no address needed. You can find your group on the DTEK website by address.",
    hint_addr: "In this region the schedule is only available by address.",
    refresh: "Refresh", refresh_title: "Check the schedule now", settings: "Settings",
    mode_address: "By address", mode_manual: "Manual (group)",
    city_label: "Locality", city_label_opt: "Locality (optional)",
    city_ph: "Start typing a name, e.g. Lviv", street: "Street", street_ph: "Start typing a name",
    building: "Building", group_label: "Group (outage queue)",
    notif_h: "Outage notifications", leads_hint: "Remind me this many minutes before an outage:",
    min_ph: "min", add: "Add", test_notif: "Test notification",
    notify_state: "Notify when an outage starts and ends", sound: "Outage notification sound",
    check_h: "Schedule check", check_every: "Check for changes every",
    i15: "15 minutes", i30: "30 minutes", i60: "1 hour", i120: "2 hours", i180: "3 hours",
    notify_changes: "Notify when the schedule changes", autostart: "Start with Windows",
    app_h: "Application", language: "Language", uninstall: "Uninstall…",
    uninstall_confirm: "Uninstall Svitlo from this computer? The app will close and the uninstaller will also remove its registry entries.",
    cancel: "Cancel", save: "Save",
    snd_: "No sound", snd_Default: "Windows default", snd_IM: "Message (IM)", snd_Mail: "Mail",
    snd_Reminder: "Reminder", snd_SMS: "SMS", snd_Alarm: "Alarm 1", snd_Alarm2: "Alarm 2",
    snd_Call: "Ring 1", snd_Call2: "Ring 2", sound_play: "Play sound",
    nothing_found: "Nothing found", no_outages_sched: "No outages scheduled",
    chip_test: "Test", chip_group: "Group {0}", today: "Today", tomorrow: "Tomorrow",
    no_today: "No schedule data for today", no_tomorrow: "Tomorrow's schedule is not published yet",
    upd_err: "Could not update the schedule: {0}", on_site: "Schedule on the site: {0}", checked: "Checked: {0}",
    resolved: "Group for this building: {0}",
    resolved_amb: " (this number has records with different groups in the database — the most common one is used)",
    no_streets: "No streets in the database for this locality — use the “Manual (group)” mode.",
    err_streets: "Could not load streets: {0}", err_buildings: "Could not load buildings: {0}",
    pick_building: "Choose a building", leads_off: "Notifications are off", remove: "Remove", min_fmt: "{0} min",
    test_opt: "Test — outage in 1.5 min", cities_loading: "Loading the list…",
    cities_err: "Could not load the list: {0} (click the field to retry)", cities_empty: "The list is empty",
    no_streets_short: "No streets",
    need_city: "Choose a locality from the suggestions", need_street: "Choose a street from the suggestions",
    need_building: "Choose a building number", lead_range: "Enter a number of minutes from 1 to 720",
  },
};
let lang = "uk";
const T = (key, ...args) => {
  let str = (DICT[lang] && DICT[lang][key]) ?? DICT.uk[key] ?? key;
  args.forEach((a, i) => (str = str.replace("{" + i + "}", a)));
  return str;
};
const SOUNDS = ["", "Default", "IM", "Mail", "Reminder", "SMS", "Alarm", "Alarm2", "Call", "Call2"];

/** Перекладає статичну розмітку (data-i18n, data-i18n-ph, data-i18n-title). */
function applyI18n() {
  document.documentElement.lang = lang;
  document.querySelectorAll("[data-i18n]").forEach((n) => (n.textContent = T(n.dataset.i18n)));
  document.querySelectorAll("[data-i18n-ph]").forEach((n) => (n.placeholder = T(n.dataset.i18nPh)));
  document.querySelectorAll("[data-i18n-title]").forEach((n) => (n.title = T(n.dataset.i18nTitle)));
}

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
      li.textContent = all.length ? T("nothing_found") : emptyText();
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
    n.textContent = T("no_outages_sched");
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
  chip.textContent = v.group === "TEST" ? T("chip_test") : T("chip_group", v.group.replace("#", " "));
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
      dayCard(v.today, v.nowMin, true, { title: T("today"), body: T("no_today") })
    );
    days.appendChild(
      dayCard(v.tomorrow, v.nowMin, false, {
        title: T("tomorrow"),
        body: T("no_tomorrow"),
      })
    );
  }

  const err = $("error");
  err.hidden = !v.error;
  err.textContent = v.error ? T("upd_err", v.error) : "";

  const meta = $("footer-meta");
  meta.replaceChildren();
  for (const t of [
    v.scheduleUpdated && T("on_site", v.scheduleUpdated),
    v.lastChecked && T("checked", v.lastChecked),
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
let citiesRegion = "";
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
  $("city-label").textContent = T(mode === "address" ? "city_label" : "city_label_opt");
}

const region = () => (draft && draft.region) || "lviv";

const MANUAL_ONLY = new Set(["odesa", "dnipro", "kyiv_oblast", "kyiv", "zhytomyr", "zaporizhzhia", "cherkasy", "mykolaiv", "rivne", "khmelnytskyi"]); // лише черга, без адреси
const ADDRESS_ONLY = new Set(["ternopil"]); // графік видається лише за адресою

/** Підлаштовує екран до області: який спосіб вибору доступний і яка підказка. */
function applyRegionUi() {
  const r = region();
  const manualOnly = MANUAL_ONLY.has(r);
  const addrOnly = ADDRESS_ONLY.has(r);
  $("region").value = r;
  $("mode-switch").hidden = manualOnly || addrOnly;
  if (addrOnly && draft.mode !== "address") setMode("address");
  if (manualOnly && draft.mode !== "manual") setMode("manual");
  $("city").closest("label").hidden = manualOnly;
  const key = manualOnly ? "hint_queue" : addrOnly ? "hint_addr" : "";
  $("region-hint").hidden = !key;
  $("region-hint").textContent = key ? T(key) : "";
}

/** Список черг для ручного вибору в поточній області; вибір зберігається, якщо така черга є. */
async function loadGroups(selected) {
  const groups = await invoke("list_groups", { region: region() });
  const gsel = $("group");
  const keep = selected || gsel.value;
  gsel.replaceChildren();
  for (const g of groups) gsel.appendChild(new Option(g === "TEST" ? T("test_opt") : g, g));
  gsel.value = groups.includes(keep) ? keep : groups.includes("3.1") ? "3.1" : groups[0];
}

async function ensureCities() {
  if (MANUAL_ONLY.has(region())) return; // у ДТЕК-областях немає списку населених пунктів
  if (citiesRegion !== region()) {
    cities = [];
    cityItems = [];
  }
  if (cities.length || citiesLoading) return;
  citiesLoading = true;
  citiesError = "";
  cityCombo.refresh();
  try {
    citiesRegion = region();
    cities = await invoke("list_cities", { region: citiesRegion });
    const seen = new Map();
    cities.forEach((c) => seen.set(cityLabel(c), (seen.get(cityLabel(c)) || 0) + 1));
    // однойменні пункти в одній громаді розрізняємо за id
    cityItems = cities.map((c) => ({
      label: seen.get(cityLabel(c)) > 1 ? `${cityLabel(c)} [${c.id}]` : cityLabel(c),
      alt: c.name,
      data: c,
    }));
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
    p.textContent = T("resolved", b.group.replace("#", " ")) + (b.ambiguous ? T("resolved_amb") : "");
  }
}

async function loadStreets(cityId) {
  try {
    const streets = await invoke("list_streets", { region: region(), cityId });
    const counts = new Map();
    streets.forEach((st) => counts.set(st.name, (counts.get(st.name) || 0) + 1));
    streetItems = streets.map((st) => ({
      label: counts.get(st.name) > 1 ? `${st.name} [${st.id}]` : st.name,
      alt: st.name,
      data: st,
    }));
    $("street").disabled = false;
    if (streets.length === 0) {
      setError(T("no_streets"));
    }
  } catch (e) {
    setError(T("err_streets", e));
  }
}

async function loadBuildings(cityId, streetId, preselect) {
  try {
    const list = await invoke("list_buildings", { region: region(), cityId, streetId });
    buildings = new Map(list.map((b) => [b.name, b]));
    const sel = $("building");
    sel.replaceChildren(new Option(T("pick_building"), ""));
    for (const b of list) sel.appendChild(new Option(b.name, b.name));
    sel.disabled = false;
    if (preselect && buildings.has(preselect)) sel.value = preselect;
    draft.building = sel.value;
    showResolved();
  } catch (e) {
    setError(T("err_buildings", e));
  }
}

function renderLeads() {
  const box = $("leads");
  box.replaceChildren();
  if (draft.leads.length === 0) {
    const n = document.createElement("span");
    n.className = "muted";
    n.textContent = T("leads_off");
    box.appendChild(n);
  }
  for (const m of draft.leads) {
    const el = document.createElement("span");
    el.className = "lead";
    el.append(T("min_fmt", m));
    const x = document.createElement("button");
    x.type = "button";
    x.title = T("remove");
    x.textContent = "×";
    x.onclick = () => {
      draft.leads = draft.leads.filter((l) => l !== m);
      renderLeads();
    };
    el.appendChild(x);
    box.appendChild(el);
  }
}

function fillSounds(current) {
  const sel = $("sound");
  const cur = current === undefined ? sel.value : current;
  sel.replaceChildren();
  for (const n of SOUNDS) sel.appendChild(new Option(T("snd_" + n), n));
  sel.value = SOUNDS.includes(cur) ? cur : "Default";
}

async function openSettings() {
  setError("");
  showView("settings");
  const s = await invoke("get_settings");
  draft = { ...s };
  await loadGroups(s.group);

  fillSounds(s.sound);
  $("notify-state").checked = s.notifyState;
  $("lang").value = s.lang || "uk";

  $("interval").value = String(s.checkIntervalMin);
  if (![...$("interval").options].some((o) => o.value === String(s.checkIntervalMin))) {
    $("interval").appendChild(new Option(T("min_fmt", s.checkIntervalMin), String(s.checkIntervalMin)));
    $("interval").value = String(s.checkIntervalMin);
  }
  $("notify-changes").checked = s.notifyChanges;
  $("autostart").checked = s.autostart;
  setMode(s.mode);
  applyRegionUi();
  renderLeads();

  cityCombo.set("");
  resetStreets();
  await ensureCities();
  if (s.cityId) {
    const c = cities.find((x) => x.id === s.cityId);
    const ci = cityItems.find((it) => it.data.id === s.cityId);
    cityCombo.set(ci ? ci.label : c ? cityLabel(c) : s.cityName);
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
      ? T("cities_loading")
      : citiesError
      ? T("cities_err", citiesError)
      : T("cities_empty"),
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
  emptyText: () => T("no_streets_short"),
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
  draft.notifyState = $("notify-state").checked;
  draft.sound = $("sound").value;
  draft.lang = $("lang").value;
  draft.region = $("region").value;
  if (draft.mode === "address") {
    if (!draft.cityId) return setError(T("need_city"));
    if (!draft.streetId) return setError(T("need_street"));
    if (!draft.building) return setError(T("need_building"));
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
$("btn-test").onclick = () => invoke("test_notification", { sound: $("sound").value });
// прослуховування: кнопка ▶ і автоматично при виборі зі списку (з паузою, щоб стрілки ↑↓ не засипали сповіщеннями)
let soundTimer = 0;
function previewSound() {
  const snd = $("sound").value;
  clearTimeout(soundTimer);
  if (!snd) return; // «Без звуку» — нічого відтворювати
  soundTimer = setTimeout(() => invoke("test_notification", { sound: snd }), 300);
}
$("btn-sound").onclick = previewSound;
$("sound").addEventListener("change", previewSound);
$("btn-uninstall").onclick = async () => {
  if (!window.confirm(T("uninstall_confirm"))) return;
  try {
    await invoke("uninstall_app");
  } catch (e) {
    setError(String(e));
  }
};
// зміна мови діє на інтерфейс одразу; на сервері зберігається разом з іншими налаштуваннями
$("lang").addEventListener("change", async () => {
  lang = $("lang").value;
  draft.lang = lang;
  applyI18n();
  fillSounds();
  setMode(draft.mode);
  applyRegionUi();
  renderLeads();
  showResolved();
  const gsel = $("group");
  for (const o of gsel.options) if (o.value === "TEST") o.textContent = T("test_opt");
  resetBuildingsPlaceholder();
});
// зміна області: список населених пунктів інший, попередній вибір адреси скидаємо
$("region").addEventListener("change", async () => {
  setError("");
  draft.region = $("region").value;
  draft.cityId = null;
  draft.cityName = "";
  cityCombo.set("");
  resetStreets();
  applyRegionUi();
  await Promise.all([loadGroups(), ensureCities()]);
});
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
  if (!Number.isFinite(n) || n < 1 || n > 720) return setError(T("lead_range"));
  setError("");
  if (!draft.leads.includes(n)) draft.leads = [...draft.leads, n].sort((a, b) => b - a);
  $("lead-input").value = "";
  renderLeads();
};

function resetBuildingsPlaceholder() {
  const sel = $("building");
  if (sel.options.length && sel.options[0].value === "" && sel.options.length > 1) {
    sel.options[0].textContent = T("pick_building");
  }
}

(async function init() {
  const s = await invoke("get_settings");
  lang = s.lang || "uk";
  applyI18n();
  await listen("status", (e) => render(e.payload));
  render(await invoke("get_status"));
  if (!s.configured) openSettings();
})();
