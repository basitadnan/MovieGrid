const invoke = window.__TAURI__?.core?.invoke;
const $ = (s) => document.querySelector(s);

const WATCH_KEY = "moviegrid.watchlist";
const POS_KEY = "moviegrid.positions";
const WEB_SAFE = ["mp4", "m4v", "webm", "mov"];

let config = null;
let library = { movies: [], series: [] };
let user = null;
let watchlist = new Set();
let watched = new Set();
let positions = {};
let collections = [];
let view = "home";
let heroIndex = 0;
let currentMovie = null;
let saveTick = 0;
let completedThisPlayback = false;
let meta = { first_seen: {} };
let overrides = {};
let hiddenItems = [];
let editing = null;

const supported = (item) => WEB_SAFE.includes(item.path.toLowerCase().split(".").pop());
const idOf = (item, kind) => (kind === "tv" ? "tv:" : "") + (item.tmdb_id ?? item.path);
const isSaved = (item, kind) => watchlist.has(idOf(item, kind));

function esc(s) {
  return String(s ?? "").replace(/[&<>"]/g, (c) =>
    ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" }[c])
  );
}

function saveUser() {
  if (!user) return;
  user.watchlist = [...watchlist];
  user.watched = [...watched];
  user.progress = positions;
  user.collections = collections;
  user.overrides = overrides;
  invoke("save_user", { user }).catch(() => {});
}

// Manual edits win over TMDb. Hidden paths are pulled out of the library so
// every view (grids, hero, recent, collections, similar) stays consistent.
const EDITABLE = ["title", "year", "tmdb_id", "poster", "backdrop"];

function applyOverrides() {
  const hidden = [];
  const fix = (it, kind) => {
    const o = overrides[it.path];
    if (o) {
      EDITABLE.forEach((k) => {
        if (o[k] !== undefined && o[k] !== null && o[k] !== "") it[k] = o[k];
      });
      if (o.hidden) {
        hidden.push({ path: it.path, title: it.title, kind });
        return false;
      }
    }
    return true;
  };

  library.movies = library.movies.filter((m) => fix(m, "movie"));
  library.series = library.series.filter((s) => fix(s, "tv"));
  hiddenItems = hidden;
}

// Move the old localStorage data into user.json once, and only drop the
// originals after a reload proves the write landed.
async function migrateLocalStorage() {
  const rawWatch = localStorage.getItem(WATCH_KEY);
  const rawPos = localStorage.getItem(POS_KEY);
  if (!rawWatch && !rawPos) return;

  const empty = !user.watchlist.length && !Object.keys(user.progress || {}).length;
  if (!empty) {
    localStorage.removeItem(WATCH_KEY);
    localStorage.removeItem(POS_KEY);
    return;
  }

  let watch = [];
  let old = {};
  try { watch = JSON.parse(rawWatch || "[]"); } catch { watch = []; }
  try { old = JSON.parse(rawPos || "{}"); } catch { old = {}; }

  const progress = {};
  for (const [path, v] of Object.entries(old)) {
    progress[path] = typeof v === "number" ? { pos: v, dur: 0, updated: 0 } : v;
  }

  await invoke("save_user", { user: { ...user, watchlist: watch, progress } });
  const check = await invoke("load_user");
  const ok =
    check.watchlist.length === watch.length &&
    Object.keys(check.progress || {}).length === Object.keys(progress).length;
  if (!ok) return; // keep localStorage and retry next launch

  user = check;
  localStorage.removeItem(WATCH_KEY);
  localStorage.removeItem(POS_KEY);
}

function toggleWatch(item, kind) {
  const id = idOf(item, kind);
  watchlist.has(id) ? watchlist.delete(id) : watchlist.add(id);
  saveUser();
  render();
  syncMovieButtons();
}

function prefs() {
  return (user && user.prefs) || { sort: "", genre: "", watched: "" };
}

// A show counts as watched only when every episode is.
function isWatched(x, kind) {
  if (kind === "tv") return x.episodes.length > 0 && x.episodes.every((e) => watched.has(e.path));
  return watched.has(idOf(x, "movie"));
}

function itemStamp(it) {
  if (it.episodes) {
    return it.episodes.reduce((max, e) => Math.max(max, meta.first_seen[e.path] || 0), 0);
  }
  return meta.first_seen[it.path] || 0;
}

function sortCmp() {
  const s = prefs().sort || "title";
  const byTitle = (a, b) => a.title.localeCompare(b.title);
  if (s === "added") return (a, b) => itemStamp(b) - itemStamp(a) || byTitle(a, b);
  if (s === "year") return (a, b) => (b.year || 0) - (a.year || 0) || byTitle(a, b);
  if (s === "rating") return (a, b) => (b.rating || 0) - (a.rating || 0) || byTitle(a, b);
  return byTitle;
}

function filtered() {
  const q = $("#search").value.trim().toLowerCase();
  const p = prefs();
  const ok = (x, kind) =>
    (!q || x.title.toLowerCase().includes(q)) &&
    (!p.genre || (x.genres || []).includes(p.genre)) &&
    (!p.watched || (p.watched === "watched") === isWatched(x, kind));

  const cmp = sortCmp();
  const movies = library.movies.filter((m) => ok(m, "movie")).sort(cmp);
  const series = library.series.filter((s) => ok(s, "tv")).sort(cmp);
  const isAnim = (x) => (x.genres || []).includes("Animation");

  const animated = [
    ...movies.filter(isAnim).map((m) => [m, "movie"]),
    ...series.filter(isAnim).map((s) => [s, "tv"]),
  ].sort((a, b) => cmp(a[0], b[0]));

  const saved = [
    ...movies.filter((m) => isSaved(m, "movie")).map((m) => [m, "movie"]),
    ...series.filter((s) => isSaved(s, "tv")).map((s) => [s, "tv"]),
  ].sort((a, b) => cmp(a[0], b[0]));

  return {
    movies: movies.map((m) => [m, "movie"]),
    series: series.map((s) => [s, "tv"]),
    animated,
    saved,
  };
}

function card(item, kind) {
  const el = document.createElement("div");
  el.className = "card";

  const poster = document.createElement("div");
  poster.className = "poster";
  if (item.poster) poster.style.backgroundImage = `url(${item.poster})`;
  else poster.textContent = item.title;
  el.appendChild(poster);

  const heart = document.createElement("button");
  heart.className = "heart" + (isSaved(item, kind) ? " on" : "");
  heart.textContent = isSaved(item, kind) ? "♥" : "♡";
  heart.onclick = (e) => {
    e.stopPropagation();
    toggleWatch(item, kind);
  };
  el.appendChild(heart);

  if (kind === "movie" && !watched.has(idOf(item, "movie"))) {
    const p = positions[item.path];
    if (p && p.dur > 0 && p.pos > 0) {
      const bar = document.createElement("div");
      bar.className = "progress";
      bar.innerHTML = `<span style="width:${Math.min(100, (p.pos / p.dur) * 100)}%"></span>`;
      poster.appendChild(bar);
    }
  }

  const cap = document.createElement("div");
  cap.className = "caption";
  const extra = kind === "tv" ? `${item.episodes.length} eps` : item.year ?? "";
  cap.innerHTML = `<span class="t">${esc(item.title)}</span><span class="y">${esc(extra)}</span>`;
  el.appendChild(cap);

  el.onclick = () => (kind === "tv" ? openSeries(item) : openMovie(item));
  return el;
}

// Everything with a saved position that is still in the library, newest first.
function continueEntries() {
  const out = [];
  const add = (path, play, title, sub, art) => {
    const p = positions[path];
    if (!p || !p.pos || p.pos < 5) return;
    if (watched.has(idOf(play, "movie"))) return;
    out.push({ path, play, title, sub, art, updated: p.updated || 0, pos: p.pos, dur: p.dur || 0 });
  };

  library.movies.forEach((m) => {
    const p = positions[m.path];
    if (!p) return;
    add(m.path, m, m.title, `Resume ${fmt(p.pos)}`, m.backdrop || m.poster);
  });
  library.series.forEach((s) => {
    const label = (x) => `${s.title} S${pad2(x.season)}E${pad2(x.episode)}`;
    s.episodes.forEach((e) =>
      add(
        e.path,
        { path: e.path, title: label(e), series: s },
        s.title,
        `S${pad2(e.season)}E${pad2(e.episode)}`,
        s.backdrop || s.poster
      )
    );
  });
  return out.sort((a, b) => b.updated - a.updated).slice(0, 10);
}

function continueCard(e) {
  const el = document.createElement("div");
  el.className = "cw-card";
  const pct = e.dur ? Math.min(100, (e.pos / e.dur) * 100) : 0;

  const thumb = document.createElement("div");
  thumb.className = "cw-thumb";
  if (e.art) thumb.style.backgroundImage = `url(${e.art})`;
  thumb.innerHTML = `
    <div class="cw-play">▶</div>
    <button class="cw-remove" title="Remove from Continue Watching">✕</button>`;
  el.appendChild(thumb);

  // Progress sits under the artwork so it never covers the image.
  const bar = document.createElement("div");
  bar.className = "cw-progress";
  bar.innerHTML = `<span style="width:${pct}%"></span>`;
  el.appendChild(bar);

  const title = document.createElement("div");
  title.className = "cw-title";
  title.textContent = e.title;
  el.appendChild(title);

  if (e.sub) {
    const sub = document.createElement("div");
    sub.className = "cw-sub";
    sub.textContent = e.sub;
    el.appendChild(sub);
  }

  el.onclick = () => openPlayer(e.play);
  thumb.querySelector(".cw-remove").onclick = (ev) => {
    ev.stopPropagation();
    delete positions[e.path];
    saveUser();
    render();
  };
  return el;
}

// Home preview: newest files first, using the first-seen stamps kept in
// library.json. Shows take the newest stamp of any episode.
function recentlyAdded(limit = 10) {
  const stamp = (p) => meta.first_seen[p] || 0;
  const rows = [];
  library.movies.forEach((m) => {
    const t = stamp(m.path);
    if (t) rows.push([t, m, "movie"]);
  });
  library.series.forEach((s) => {
    const t = s.episodes.reduce((max, e) => Math.max(max, stamp(e.path)), 0);
    if (t) rows.push([t, s, "tv"]);
  });
  return rows
    .sort((a, b) => b[0] - a[0])
    .slice(0, limit)
    .map(([, it, kind]) => [it, kind]);
}

// User collections first, then TMDb franchises that have 2+ local titles.
function collectionsData() {
  const out = [];
  collections.forEach((c) => {
    const items = c.items.map((p) => library.movies.find((m) => m.path === p)).filter(Boolean);
    if (!items.length) return;
    out.push({
      key: `user:${c.id}`,
      name: c.name,
      art: c.poster || items[0].backdrop || items[0].poster,
      items,
      user: c,
    });
  });

  const auto = new Map();
  library.movies.forEach((m) => {
    if (!m.collection_id) return;
    if (!auto.has(m.collection_id)) auto.set(m.collection_id, { name: m.collection_name, items: [] });
    auto.get(m.collection_id).items.push(m);
  });
  [...auto.entries()]
    .filter(([, g]) => g.items.length >= 2)
    .sort((a, b) => b[1].items.length - a[1].items.length)
    .forEach(([id, g]) =>
      out.push({ key: `auto:${id}`, name: g.name, art: g.items[0].backdrop || g.items[0].poster, items: g.items, user: null })
    );
  return out;
}

function collectionCard(c) {
  const el = document.createElement("div");
  el.className = "coll-card";
  if (c.art) el.style.backgroundImage = `url(${c.art})`;
  el.innerHTML = `<div class="coll-label">
    <div class="coll-name">${esc(c.name)}</div>
    <div class="coll-count">${c.items.length} movie${c.items.length === 1 ? "" : "s"}</div>
  </div>`;
  el.onclick = () => openCollection(c);
  return el;
}

let currentCollection = null;

function openCollection(c) {
  // Re-resolve so a movie added from the details page shows up without a reload.
  c = collectionsData().find((x) => x.key === c.key) || c;
  currentCollection = c;
  $("#main-view").classList.add("hidden");
  $("#series-page").classList.add("hidden");
  $("#movie-page").classList.add("hidden");
  $("#collection-page").classList.remove("hidden");
  window.scrollTo(0, 0);

  $("#coll-hero").style.backgroundImage = c.art ? `url(${c.art})` : "";
  $("#coll-title").textContent = c.name;
  $("#coll-meta").innerHTML = `<span class="yr">${c.items.length} movie${c.items.length === 1 ? "" : "s"}</span>`;

  const grid = $("#coll-grid");
  grid.innerHTML = "";
  c.items.forEach((m) => grid.appendChild(card(m, "movie")));

  const acts = $("#coll-actions");
  acts.innerHTML = "";
  if (c.user) {
    const del = document.createElement("button");
    del.className = "ghost";
    del.textContent = "Delete collection";
    del.onclick = () => {
      collections = collections.filter((x) => x.id !== c.user.id);
      saveUser();
      closeCollection();
      render();
    };
    acts.appendChild(del);
  }
}

function closeCollection() {
  currentCollection = null;
  $("#collection-page").classList.add("hidden");
  $("#main-view").classList.remove("hidden");
  window.scrollTo(0, 0);
}

function renderCollModal() {
  const list = $("#coll-list");
  list.innerHTML = "";
  if (!collections.length) list.innerHTML = `<p class="hint">No collections yet — name one below.</p>`;

  collections.forEach((c) => {
    const on = c.items.includes(currentMoviePage.path);
    const b = document.createElement("button");
    b.className = "coll-item" + (on ? " on" : "");
    b.innerHTML = `<span>${esc(c.name)}</span>
      <span class="coll-tail"><span class="tick">${on ? "✓" : ""}</span><span class="coll-del" title="Delete collection">✕</span></span>`;
    b.onclick = () => {
      const path = currentMoviePage.path;
      c.items = on ? c.items.filter((p) => p !== path) : [...c.items, path];
      saveUser();
      renderCollModal();
      render();
    };
    b.querySelector(".coll-del").onclick = (ev) => {
      ev.stopPropagation();
      collections = collections.filter((x) => x.id !== c.id);
      saveUser();
      renderCollModal();
      render();
    };
    list.appendChild(b);
  });
}

function fillGrid(id, pairs) {
  const grid = $(id);
  grid.innerHTML = "";
  pairs.forEach(([it, kind]) => grid.appendChild(card(it, kind)));
}

function fillFilters() {
  const genres = [...new Set([...library.movies, ...library.series].flatMap((x) => x.genres || []))].sort();
  const p = prefs();
  if (p.genre && !genres.includes(p.genre)) {
    p.genre = "";
    saveUser();
  }

  const sel = $("#genre");
  const have = [...sel.options].slice(1).map((o) => o.value);
  if (have.length === genres.length && have.every((g, i) => g === genres[i])) return;

  sel.innerHTML =
    `<option value="">All genres</option>` + genres.map((g) => `<option>${esc(g)}</option>`).join("");
}

function render() {
  fillFilters();
  const list = filtered();
  const moviePairs = list.movies;
  const tvPairs = list.series;

  fillGrid("#grid-movies", moviePairs);
  fillGrid("#grid-animated", list.animated);
  fillGrid("#grid-series", tvPairs);
  fillGrid("#grid-watch", list.saved);

  const q = $("#search").value.trim().toLowerCase();

  const cw = continueEntries().filter((e) => !q || e.title.toLowerCase().includes(q));
  const cwGrid = $("#grid-continue");
  cwGrid.innerHTML = "";
  cw.forEach((e) => cwGrid.appendChild(continueCard(e)));
  $("#count-continue").textContent = `${cw.length} in progress`;

  const colls = collectionsData().filter((c) => !q || c.name.toLowerCase().includes(q));
  const collGrid = $("#grid-collections");
  collGrid.innerHTML = "";
  colls.forEach((c) => collGrid.appendChild(collectionCard(c)));
  $("#count-coll").textContent = `${colls.length} collection${colls.length === 1 ? "" : "s"}`;

  const recent = recentlyAdded().filter(([it]) => !q || it.title.toLowerCase().includes(q));
  const recentGrid = $("#grid-recent");
  recentGrid.innerHTML = "";
  recent.forEach(([it, kind]) => recentGrid.appendChild(card(it, kind)));
  $("#count-recent").textContent = `${recent.length} newest`;

  const wMovies = moviePairs.filter(([m]) => isWatched(m, "movie")).length;
  const hours = Math.round(moviePairs.reduce((sum, [m]) => sum + (m.runtime || 0), 0) / 60);
  const episodes = tvPairs.reduce((n, [s]) => n + s.episodes.length, 0);
  $("#count").textContent = `${moviePairs.length} movie${moviePairs.length === 1 ? "" : "s"} · ${wMovies} watched · ${hours} h`;
  $("#count-animated").textContent = `${list.animated.length} titles`;
  $("#count-series").textContent = `${tvPairs.length} show${tvPairs.length === 1 ? "" : "s"} · ${episodes} episodes`;
  $("#count-watch").textContent = `${list.saved.length} saved`;

  // One section per page - no cross-promotion rows.
  const show = (id, on) => $(id).classList.toggle("hidden", !on);
  const libraryView = ["movies", "animated", "tv", "watchlist"].includes(view);
  show("#filters", libraryView);
  if (libraryView) {
    $("#sort").value = prefs().sort || "title";
    $("#fwatched").value = prefs().watched || "";
    $("#genre").value = prefs().genre || "";
  }
  show("#row-recent", view === "home");
  show("#row-continue", view === "continue");
  show("#row-collections", view === "collections");
  show("#row-movies", view === "movies");
  show("#row-animated", view === "animated");
  show("#row-series", view === "tv");
  show("#row-watch", view === "watchlist");

  const active =
    view === "animated" ? list.animated :
    view === "tv" ? tvPairs :
    view === "watchlist" ? list.saved :
    moviePairs;

  const emptyText = {
    home: "Nothing here yet. Point MovieGrid at your folder in Settings.",
    movies: "Nothing found. Check the folder in Settings.",
    animated: "No animated titles yet.",
    tv: "No shows yet.",
    watchlist: "Nothing saved yet.",
    continue: "Nothing in progress. Start something and it will appear here.",
    collections: "No collections yet. Add one from any movie page.",
  };
  const isEmpty =
    view === "home" ? !recent.length :
    view === "continue" ? !cw.length :
    view === "collections" ? !colls.length :
    !active.length;
  $("#empty").textContent = emptyText[view] || "Nothing here yet.";
  $("#empty").classList.toggle("hidden", !isEmpty);

  // The featured hero belongs to Home only.
  renderHero(view === "home" ? [...library.movies, ...library.series] : []);
}

function renderHero(pool) {
  const withArt = pool.filter((m) => m.backdrop);
  const hero = $("#hero");
  if (!withArt.length) {
    hero.classList.add("hidden");
    return;
  }
  hero.classList.remove("hidden");
  const m = withArt[heroIndex % withArt.length];
  const kind = library.series.includes(m) ? "tv" : "movie";
  hero.style.backgroundImage = `url(${m.backdrop})`;

  const genres = (m.genres || []).map((g) => `<span class="chip">${esc(g)}</span>`).join("");
  const score = m.rating ? `<span class="score">★ ${m.rating.toFixed(1)}</span>` : "";
  const year = m.year ? `<span class="yr">${m.year}</span>` : "";

  hero.innerHTML = `
    <div class="hero-inner">
      <h1>${esc(m.title)}</h1>
      <div class="meta">${genres}${score}${year}</div>
      <p>${esc(m.plot || "")}</p>
      <div class="actions">
        <button class="play" id="hero-play">▶ Play</button>
        <button class="ghost" id="hero-watch">${isSaved(m, kind) ? "♥ In watchlist" : "+ Watchlist"}</button>
      </div>
    </div>
    <button class="arrow left" id="hero-prev">‹</button>
    <button class="arrow right" id="hero-next">›</button>`;

  $("#hero-play").onclick = () =>
    kind === "tv" ? openSeries(m) : openPlayer(m);
  $("#hero-watch").onclick = () => toggleWatch(m, kind);
  $("#hero-prev").onclick = () => {
    heroIndex = (heroIndex - 1 + withArt.length) % withArt.length;
    renderHero(pool);
  };
  $("#hero-next").onclick = () => {
    heroIndex = (heroIndex + 1) % withArt.length;
    renderHero(pool);
  };
}

/* ---------- movie details page ---------- */

let currentMoviePage = null;

const fmtRuntime = (min) => (min >= 60 ? `${Math.floor(min / 60)}h ${min % 60}m` : `${min}m`);

const initials = (name) =>
  (name || "")
    .split(/\s+/)
    .filter(Boolean)
    .slice(0, 2)
    .map((w) => w[0])
    .join("")
    .toUpperCase();

function similarTo(m) {
  const score = (x) => {
    let s = 0;
    if (m.collection_id && x.collection_id === m.collection_id) s += 100;
    s += (x.genres || []).filter((g) => (m.genres || []).includes(g)).length * 10;
    if (m.director && x.director === m.director) s += 5;
    return s ? s + (x.rating || 0) : 0;
  };
  return library.movies
    .filter((x) => x.path !== m.path)
    .map((x) => [x, score(x)])
    .filter(([, s]) => s > 0)
    .sort((a, b) => b[1] - a[1])
    .slice(0, 8)
    .map(([x]) => x);
}

function openMovie(m) {
  currentMoviePage = m;
  $("#main-view").classList.add("hidden");
  $("#series-page").classList.add("hidden");
  $("#collection-page").classList.add("hidden");
  $("#movie-page").classList.remove("hidden");
  window.scrollTo(0, 0);

  const art = m.backdrop || m.poster;
  $("#movie-hero").style.backgroundImage = art ? `url(${art})` : "";
  const poster = $("#movie-poster");
  poster.style.backgroundImage = m.poster ? `url(${m.poster})` : "";
  poster.textContent = m.poster ? "" : m.title;

  $("#movie-title").textContent = m.title;

  const bits = [];
  if (m.year) bits.push(`<span class="yr">${m.year}</span>`);
  if (m.runtime) bits.push(`<span class="yr">${fmtRuntime(m.runtime)}</span>`);
  if (m.rating) bits.push(`<span class="score">★ ${m.rating.toFixed(1)}</span>`);
  (m.genres || []).forEach((g) => bits.push(`<span class="chip">${esc(g)}</span>`));
  $("#movie-meta").innerHTML = bits.join("");

  $("#movie-plot").textContent = m.plot || "No description available.";

  const saved = positions[m.path];
  $("#movie-play").textContent = saved && saved.pos > 5 ? `▶ Resume ${fmt(saved.pos)}` : "▶ Play";
  $("#movie-play").onclick = () => openPlayer(m);

  syncMovieButtons();

  const crew = [];
  if (m.director) crew.push(`Directed by <strong>${esc(m.director)}</strong>`);
  if ((m.studios || []).length) crew.push(esc(m.studios.slice(0, 2).join(" · ")));
  $("#movie-crew").innerHTML = crew.join(" &nbsp;·&nbsp; ");
  $("#movie-people").classList.toggle("hidden", !crew.length && !(m.cast || []).length);

  const cast = $("#movie-cast");
  cast.innerHTML = "";
  (m.cast || []).forEach((c) => {
    const el = document.createElement("div");
    el.className = "cast-person";
    el.innerHTML = `
      <div class="cast-photo"${c.photo ? ` style="background-image:url(${c.photo})"` : ""}>${
      c.photo ? "" : esc(initials(c.name))
    }</div>
      <div class="cast-name">${esc(c.name)}</div>
      <div class="cast-role">${esc(c.role || "")}</div>`;
    cast.appendChild(el);
  });

  const more = similarTo(m);
  $("#movie-more-section").classList.toggle("hidden", !more.length);
  const grid = $("#movie-more");
  grid.innerHTML = "";
  more.forEach((x) => grid.appendChild(card(x, "movie")));
}

function syncMovieButtons() {
  if (!currentMoviePage) return;
  $("#movie-watch").textContent = isSaved(currentMoviePage, "movie")
    ? "♥ In watchlist"
    : "+ Watchlist";
  const seen = watched.has(idOf(currentMoviePage, "movie"));
  $("#movie-seen").textContent = seen ? "✓ Watched" : "Mark watched";
  $("#movie-seen").classList.toggle("on", seen);
}

function closeMovie() {
  currentMoviePage = null;
  $("#movie-page").classList.add("hidden");
  if (currentCollection) return openCollection(currentCollection);
  $("#main-view").classList.remove("hidden");
  window.scrollTo(0, 0);
}

/* ---------- series page ---------- */

const pad2 = (n) => String(n).padStart(2, "0");
let currentSeries = null;
let activeSeason = 1;
const seasonInfo = {};

function seasonsOf(s) {
  return [...new Set(s.episodes.map((e) => e.season))].sort((a, b) => a - b);
}

function openSeries(s) {
  currentSeries = s;
  activeSeason = seasonsOf(s)[0] || 1;
  $("#main-view").classList.add("hidden");
  $("#series-page").classList.remove("hidden");
  window.scrollTo(0, 0);

  $("#series-hero").style.backgroundImage = s.backdrop
    ? `url(${s.backdrop})`
    : s.poster
    ? `url(${s.poster})`
    : "";
  $("#series-title").textContent = s.title;
  const genres = (s.genres || []).map((g) => `<span class="chip">${esc(g)}</span>`).join("");
  const score = s.rating ? `<span class="score">★ ${s.rating.toFixed(1)}</span>` : "";
  const year = s.year ? `<span class="yr">${s.year}</span>` : "";
  $("#series-meta").innerHTML = genres + score + year + `<span class="yr">${s.episodes.length} episodes</span>`;
  $("#series-plot").textContent = s.plot || "";

  renderSeasonPicker(s);
  renderEpisodes(s);
}

function closeSeries() {
  currentSeries = null;
  $("#series-page").classList.add("hidden");
  $("#main-view").classList.remove("hidden");
  $("#season-menu").classList.add("hidden");
  window.scrollTo(0, 0);
}

function renderSeasonPicker(s) {
  $("#season-btn").textContent = `Season ${activeSeason}`;
  const menu = $("#season-menu");
  menu.innerHTML = "";
  seasonsOf(s).forEach((n) => {
    const b = document.createElement("button");
    b.className = "season-item" + (n === activeSeason ? " active" : "");
    b.textContent = `Season ${n}`;
    b.onclick = (e) => {
      e.stopPropagation();
      activeSeason = n;
      menu.classList.add("hidden");
      renderSeasonPicker(s);
      renderEpisodes(s);
    };
    menu.appendChild(b);
  });
}

async function renderEpisodes(s) {
  const list = $("#episode-list");
  const local = s.episodes.filter((e) => e.season === activeSeason);
  const key = `${s.tmdb_id}:${activeSeason}`;

  if (seasonInfo[key] === undefined && s.tmdb_id) {
    list.innerHTML = `<p class="loading">Loading episodes…</p>`;
    try {
      seasonInfo[key] = await invoke("fetch_season", {
        tmdbId: s.tmdb_id,
        season: activeSeason,
        apiKey: config.tmdb_key,
      });
    } catch {
      seasonInfo[key] = [];
    }
  }
  if (currentSeries !== s) return;

  const info = seasonInfo[key] || [];
  const label = (x) => `${s.title} S${pad2(x.season)}E${pad2(x.episode)}`;
  list.innerHTML = "";
  local.forEach((e) => {
    const meta = info.find((x) => x.episode === e.episode);
    const card = document.createElement("div");
    card.className = "ep";
    card.innerHTML = `
      <div class="ep-thumb"${meta?.still ? ` style="background-image:url(${meta.still})"` : ""}>${
      meta?.still ? "" : "E" + e.episode
    }</div>
      <div class="ep-info">
        <div class="ep-num">S${pad2(e.season)}E${pad2(e.episode)}</div>
        <div class="ep-name">${esc(meta?.name || "Episode " + e.episode)}</div>
        <div class="ep-over">${esc(meta?.overview || "")}</div>
      </div>
      <button class="ep-play">▶</button>`;
    card.onclick = () => {
      // s.episodes is sorted across seasons, so the player rolls into the next season.
      playFile(e.path, label(e), s);
    };
    list.appendChild(card);
  });
}

/* ---------- playback ---------- */

function assetUrl(path) {
  const encoded = encodeURIComponent(path);
  return navigator.userAgent.includes("Windows")
    ? `http://asset.localhost/${encoded}`
    : `asset://localhost/${encoded}`;
}

function setFullscreen(on) {
  try {
    window.__TAURI__.window.getCurrentWindow().setFullscreen(on);
  } catch {
    /* window API unavailable */
  }
}

function savePosition(force) {
  if (!currentMovie) return;
  // Finished or already seen: no resume point to keep.
  if (completedThisPlayback || watched.has(idOf(currentMovie, "movie"))) return;
  const t = video.currentTime;
  if (!t || t < 5) return;
  if (!force && Date.now() - saveTick < 5000) return;
  saveTick = Date.now();
  positions[currentMovie.path] = { pos: t, dur: video.duration || 0, updated: Date.now() };
  saveUser();
}

function completeCurrent() {
  if (!currentMovie) return;
  completedThisPlayback = true;
  delete positions[currentMovie.path];
  watched.add(idOf(currentMovie, "movie"));
  saveUser();
}

function playFile(path, title, series) {
  openPlayer({ path, title, series });
}

// Episodes know their show, so the next one is always one lookup away.
function nextOf(item) {
  if (!item) return null;
  if (item.next) return item.next;
  const eps = item.series?.episodes;
  if (!eps) return null;
  const nx = eps[eps.findIndex((e) => e.path === item.path) + 1];
  if (!nx) return null;
  return {
    path: nx.path,
    title: `${item.series.title} S${pad2(nx.season)}E${pad2(nx.episode)}`,
    series: item.series,
  };
}

function openPlayer(item) {
  // WebView2 can't play MKV/AVI/HEVC - hand those to mpv
  if (!supported(item)) return playInMpv(item);
  currentMovie = item;
  completedThisPlayback = false;
  $("#p-next").classList.toggle("hidden", !nextOf(item));
  const p = $("#player");
  p.classList.remove("hidden");
  p.classList.add("paused");
  document.body.classList.add("playing");
  setFullscreen(true);
  $("#p-error").classList.add("hidden");
  video.querySelectorAll("track").forEach((t) => t.remove());
  video.src = assetUrl(item.path);
  video.currentTime = 0;
  video.play().catch(() => {});
  $("#p-toggle").textContent = "▶";
  attachSubtitle(item.path);
}

let subtitleUrl = null;

async function attachSubtitle(path) {
  const cc = $("#p-cc");
  cc.classList.add("hidden");
  cc.classList.remove("on");
  if (subtitleUrl) {
    URL.revokeObjectURL(subtitleUrl);
    subtitleUrl = null;
  }
  const text = await invoke("load_subtitle", { path }).catch(() => null);
  if (!text) return;
  if (!currentMovie || currentMovie.path !== path) return;
  subtitleUrl = URL.createObjectURL(new Blob([text], { type: "text/vtt" }));
  const track = document.createElement("track");
  track.kind = "subtitles";
  track.label = "English";
  track.srclang = "en";
  track.default = true;
  track.src = subtitleUrl;
  video.appendChild(track);
  cc.classList.remove("hidden");
  cc.classList.add("on");
}

async function playInMpv(item) {
  try {
    await invoke("play_movie", {
      path: item.path,
      start: positions[item.path]?.pos || null,
      mpv: config.mpv_path || null,
    });
  } catch (e) {
    alert(e);
  }
}

function closePlayer() {
  savePosition(true);
  video.pause();
  video.querySelectorAll("track").forEach((t) => t.remove());
  if (subtitleUrl) {
    URL.revokeObjectURL(subtitleUrl);
    subtitleUrl = null;
  }
  video.removeAttribute("src");
  video.load();
  $("#player").classList.add("hidden");
  document.body.classList.remove("playing");
  setFullscreen(false);
  currentMovie = null;
  render();
  if (currentMoviePage) {
    const s = positions[currentMoviePage.path];
    $("#movie-play").textContent = s && s.pos > 5 ? `▶ Resume ${fmt(s.pos)}` : "▶ Play";
  }
}

function fmt(sec) {
  if (!isFinite(sec)) return "0:00";
  const s = Math.floor(sec % 60);
  const m = Math.floor((sec / 60) % 60);
  const h = Math.floor(sec / 3600);
  const mm = h ? String(m).padStart(2, "0") : m;
  return (h ? h + ":" : "") + mm + ":" + String(s).padStart(2, "0");
}

const video = $("#video");

video.addEventListener("loadedmetadata", () => {
  const p = currentMovie && positions[currentMovie.path];
  if (p) {
    // Old migrated rows have no duration yet; fill it in once we know it.
    if (!p.dur && video.duration) {
      p.dur = video.duration;
      saveUser();
    }
    if (p.pos && p.pos < (video.duration || p.dur || 0) - 15) {
      video.currentTime = p.pos;
    }
  }
  video.play().catch(() => {});
});
video.addEventListener("play", () => {
  $("#player").classList.remove("paused");
  $("#p-toggle").textContent = "⏸";
});
video.addEventListener("pause", () => {
  $("#player").classList.add("paused");
  $("#p-toggle").textContent = "▶";
});
video.addEventListener("timeupdate", () => {
  const d = video.duration || 0;
  if (d) $("#p-seek").value = String(Math.round((video.currentTime / d) * 1000));
  $("#p-time").textContent = `${fmt(video.currentTime)} / ${fmt(d)}`;
  if (d && video.currentTime / d >= 0.95) {
    if (!completedThisPlayback) completeCurrent();
    return;
  }
  savePosition(false);
});
video.addEventListener("ended", completeCurrent);
video.addEventListener("error", () => {
  if (currentMovie) $("#p-error").classList.remove("hidden");
});

$("#p-back").onclick = closePlayer;
$("#p-toggle").onclick = () => (video.paused ? video.play() : video.pause());
$("#p-seek").oninput = () => {
  if (video.duration) video.currentTime = (Number($("#p-seek").value) / 1000) * video.duration;
};

const VOL_KEY = "moviegrid.volume";

function setVolume(v) {
  video.volume = Math.min(1, Math.max(0, v));
  video.muted = video.volume === 0;
  $("#p-vol").value = String(Math.round(video.volume * 100));
  $("#p-mute").textContent = video.muted ? "🔇" : "🔊";
  localStorage.setItem(VOL_KEY, String(video.volume));
}

const savedVol = localStorage.getItem(VOL_KEY);
if (savedVol !== null && Number.isFinite(Number(savedVol))) setVolume(Number(savedVol));

$("#p-vol").oninput = () => setVolume(Number($("#p-vol").value) / 100);
$("#p-mute").onclick = () => {
  video.muted = !video.muted;
  $("#p-mute").textContent = video.muted ? "🔇" : "🔊";
};
$("#p-next").onclick = () => {
  const n = nextOf(currentMovie);
  if (n) openPlayer(n);
};
video.onclick = () => (video.paused ? video.play() : video.pause());
video.ondblclick = () => $("#p-full").click();
$("#p-cc").onclick = () => {
  const track = video.textTracks[0];
  if (!track) return;
  const show = track.mode !== "showing";
  track.mode = show ? "showing" : "hidden";
  $("#p-cc").classList.toggle("on", show);
};
$("#p-full").onclick = () => {
  const fs = !document.body.classList.contains("fs");
  document.body.classList.toggle("fs", fs);
  setFullscreen(fs);
};
$("#p-mpv").onclick = () => currentMovie && playInMpv(currentMovie);

/* ---------- data ---------- */

async function scan() {
  library = await invoke("scan_movies", { folder: config.folder });
  meta = await invoke("load_library_meta").catch(() => meta);
  applyOverrides();
  render();
  library = await invoke("fetch_metadata", {
    library,
    apiKey: config.tmdb_key,
  });
  applyOverrides();
  render();
}

async function boot() {
  if (!invoke) {
    document.body.innerHTML = "<p style='padding:40px'>Tauri bridge not available.</p>";
    return;
  }
  config = await invoke("get_config");
  user = await invoke("load_user");
  await migrateLocalStorage();
  watchlist = new Set(user.watchlist);
  watched = new Set(user.watched);
  positions = user.progress || {};
  collections = user.collections || [];
  overrides = user.overrides || {};
  await scan();
}

/* ---------- UI wiring ---------- */

$("#search").addEventListener("input", render);

["#sort", "#genre", "#fwatched"].forEach((sel) => {
  $(sel).onchange = () => {
    user.prefs = {
      sort: $("#sort").value,
      genre: $("#genre").value,
      watched: $("#fwatched").value,
    };
    saveUser();
    render();
  };
});

document.querySelectorAll(".nav-btn").forEach((btn) => {
  btn.onclick = () => {
    document.querySelectorAll(".nav-btn").forEach((b) => b.classList.remove("active"));
    btn.classList.add("active");
    view = btn.dataset.view;
    render();
  };
});

const SIDE_KEY = "moviegrid.sidebar";

function setSidebar(collapsed) {
  $("#sidebar").classList.toggle("collapsed", collapsed);
  $("#side-toggle").title = collapsed ? "Expand sidebar" : "Collapse sidebar";
  localStorage.setItem(SIDE_KEY, collapsed ? "1" : "0");
}

setSidebar(localStorage.getItem(SIDE_KEY) === "1");
$("#side-toggle").onclick = () => setSidebar(!$("#sidebar").classList.contains("collapsed"));

$("#rescan").onclick = () => scan();
$("#series-back").onclick = closeSeries;
$("#season-btn").onclick = (e) => {
  e.stopPropagation();
  const menu = $("#season-menu");
  if (menu.children.length < 2) return;
  menu.classList.toggle("hidden");
};
document.addEventListener("click", () => $("#season-menu").classList.add("hidden"));

$("#movie-back").onclick = closeMovie;
$("#coll-back").onclick = closeCollection;

$("#movie-coll").onclick = () => {
  if (!currentMoviePage) return;
  renderCollModal();
  $("#coll-name").value = "";
  $("#coll-modal").classList.remove("hidden");
};

$("#close-coll").onclick = () => $("#coll-modal").classList.add("hidden");
$("#coll-modal").onclick = (e) => {
  if (e.target.id === "coll-modal") $("#coll-modal").classList.add("hidden");
};

$("#coll-create").onclick = () => {
  if (!currentMoviePage) return;
  const name = $("#coll-name").value.trim();
  if (!name) return;
  collections.push({
    id: String(Date.now()),
    name,
    poster: currentMoviePage.poster || null,
    items: [currentMoviePage.path],
  });
  $("#coll-name").value = "";
  saveUser();
  renderCollModal();
  render();
};

$("#coll-name").addEventListener("keydown", (e) => {
  if (e.key === "Enter") $("#coll-create").click();
});

/* ---------- edit details / hidden titles ---------- */

function openEdit(item, kind) {
  editing = { item, kind };
  $("#edit-title").value = item.title || "";
  $("#edit-year").value = item.year || "";
  $("#edit-poster").value = "";
  $("#edit-backdrop").value = "";
  $("#edit-modal").classList.remove("hidden");
}

function closeEdit() {
  editing = null;
  $("#edit-modal").classList.add("hidden");
}

$("#movie-edit").onclick = () => currentMoviePage && openEdit(currentMoviePage, "movie");
$("#series-edit").onclick = () => currentSeries && openEdit(currentSeries, "tv");
$("#close-edit").onclick = closeEdit;
$("#edit-modal").onclick = (e) => {
  if (e.target.id === "edit-modal") closeEdit();
};

$("#edit-save").onclick = () => {
  if (!editing) return;
  const { item, kind } = editing;
  const o = overrides[item.path] || {};

  const title = $("#edit-title").value.trim();
  if (title) o.title = title;
  const year = parseInt($("#edit-year").value, 10);
  if (Number.isFinite(year)) o.year = year;
  const poster = $("#edit-poster").value.trim();
  const backdrop = $("#edit-backdrop").value.trim();
  if (poster) o.poster = poster;
  if (backdrop) o.backdrop = backdrop;

  overrides[item.path] = o;
  saveUser();
  applyOverrides();
  closeEdit();
  if (kind === "tv") openSeries(item);
  else openMovie(item);
  render();
};

$("#edit-hide").onclick = () => {
  if (!editing) return;
  const { item, kind } = editing;
  overrides[item.path] = { ...(overrides[item.path] || {}), hidden: true };
  saveUser();
  applyOverrides();
  closeEdit();
  if (kind === "tv") closeSeries();
  else closeMovie();
  render();
};

$("#edit-reset").onclick = async () => {
  if (!editing) return;
  const { item, kind } = editing;
  const path = item.path;
  delete overrides[path];
  saveUser();
  closeEdit();
  await scan();
  const fresh =
    kind === "tv"
      ? library.series.find((x) => x.path === path)
      : library.movies.find((x) => x.path === path);
  if (!fresh) return;
  if (kind === "tv") openSeries(fresh);
  else openMovie(fresh);
};

function renderHidden() {
  const list = $("#hidden-list");
  list.innerHTML = "";
  if (!hiddenItems.length) {
    list.innerHTML = `<p class="hint">Nothing hidden.</p>`;
    return;
  }
  hiddenItems.forEach((h) => {
    const b = document.createElement("button");
    b.className = "coll-item";
    b.innerHTML = `<span>${esc(h.title)}</span><span class="tick">Restore</span>`;
    b.onclick = () => {
      const o = overrides[h.path];
      if (o) {
        delete o.hidden;
        if (!Object.keys(o).length) delete overrides[h.path];
      }
      saveUser();
      applyOverrides();
      render();
      renderHidden();
    };
    list.appendChild(b);
  });
}

$("#movie-watch").onclick = () => currentMoviePage && toggleWatch(currentMoviePage, "movie");
$("#movie-seen").onclick = () => {
  if (!currentMoviePage) return;
  const id = idOf(currentMoviePage, "movie");
  if (watched.has(id)) watched.delete(id);
  else watched.add(id);
  delete positions[currentMoviePage.path];
  saveUser();
  syncMovieButtons();
  render();
};

$("#settings").onclick = () => {
  $("#cfg-folder").value = config.folder;
  $("#cfg-mpv").value = config.mpv_path || "";
  $("#cfg-key").value = config.tmdb_key;
  renderHidden();
  $("#settings-modal").classList.remove("hidden");
};

$("#close-settings").onclick = () => $("#settings-modal").classList.add("hidden");
$("#settings-modal").onclick = (e) => {
  if (e.target.id === "settings-modal") $("#settings-modal").classList.add("hidden");
};

$("#save-settings").onclick = async () => {
  config = {
    folder: $("#cfg-folder").value.trim() || config.folder,
    tmdb_key: $("#cfg-key").value.trim(),
    mpv_path: $("#cfg-mpv").value.trim() || null,
  };
  await invoke("save_config", { config });
  $("#settings-modal").classList.add("hidden");
  await scan();
};

$("#export-data").onclick = async () => {
  try {
    const path = await invoke("export_user");
    $("#data-msg").textContent = `Saved to ${path}`;
  } catch (e) {
    $("#data-msg").textContent = String(e);
  }
};

$("#import-data").onclick = () => $("#import-file").click();

$("#import-file").onchange = async (e) => {
  const file = e.target.files[0];
  if (!file) return;
  try {
    user = await invoke("import_user", { json: await file.text() });
    watchlist = new Set(user.watchlist);
    watched = new Set(user.watched);
    positions = user.progress || {};
    render();
    $("#data-msg").textContent = "Imported.";
  } catch (err) {
    $("#data-msg").textContent = String(err);
  }
  e.target.value = "";
};

document.addEventListener("keydown", (e) => {
  if (e.key === "Escape") {
    if (!$("#season-menu").classList.contains("hidden")) {
      $("#season-menu").classList.add("hidden");
      return;
    }
    if (!$("#player").classList.contains("hidden")) {
      closePlayer();
      return;
    }
    if (currentSeries) {
      closeSeries();
      return;
    }
    if (currentMoviePage) {
      closeMovie();
      return;
    }
    $("#settings-modal").classList.add("hidden");
  }
  if ($("#player").classList.contains("hidden")) return;
  if (e.target === $("#p-seek") && e.key.startsWith("Arrow")) return;
  if (e.key === " ") {
    e.preventDefault();
    video.paused ? video.play() : video.pause();
  }
  if (e.key === "ArrowRight") video.currentTime += 10;
  if (e.key === "ArrowLeft") video.currentTime -= 10;
  if (e.key === "ArrowUp") {
    e.preventDefault();
    setVolume(video.volume + 0.05);
  }
  if (e.key === "ArrowDown") {
    e.preventDefault();
    setVolume(video.volume - 0.05);
  }
  if (e.key === "c" || e.key === "C") $("#p-cc").click();
  if (e.key === "m" || e.key === "M") $("#p-mute").click();
  if (e.key === "f" || e.key === "F") $("#p-full").click();
  if (e.key === "n" || e.key === "N") $("#p-next").click();
});

document.addEventListener("keydown", (e) => {
  if (e.key === "/" && document.activeElement !== $("#search")) {
    e.preventDefault();
    $("#search").focus();
  }
});

boot();
