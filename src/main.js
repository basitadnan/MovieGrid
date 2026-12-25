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
