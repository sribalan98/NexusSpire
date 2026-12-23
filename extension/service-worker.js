// language: JavaScript (MV3 Service Worker), file: extension/service-worker.js
// NexusSpire Bridge v0.2.0 — complete Chromium management bridge.

const DEFAULT_PORT = 47891;
const KEEPALIVE_ALARM = "nexusspire-keepalive";

let socket = null;
let isConnected = false;
let lastError = null;

async function getConfig() {
  const data = await chrome.storage.local.get(["port", "token"]);
  return {
    port: Number(data.port) || DEFAULT_PORT,
    token: (data.token || "").trim(),
  };
}

async function sendResponse(payload) {
  if (socket && socket.readyState === WebSocket.OPEN) {
    socket.send(JSON.stringify(payload));
  }
}

function getPrivacyTarget(key) {
  const map = {
    thirdPartyCookiesAllowed: chrome.privacy?.websites?.thirdPartyCookiesAllowed,
    doNotTrackEnabled: chrome.privacy?.websites?.doNotTrackEnabled,
    hyperlinkAuditingEnabled: chrome.privacy?.websites?.hyperlinkAuditingEnabled,
    referrersEnabled: chrome.privacy?.websites?.referrersEnabled,
    autofillEnabled: chrome.privacy?.services?.autofillEnabled,
    autofillAddressEnabled: chrome.privacy?.services?.autofillAddressEnabled,
    autofillCreditCardEnabled: chrome.privacy?.services?.autofillCreditCardEnabled,
    passwordSavingEnabled: chrome.privacy?.services?.passwordSavingEnabled,
    safeBrowsingEnabled: chrome.privacy?.services?.safeBrowsingEnabled,
    searchSuggestEnabled: chrome.privacy?.services?.searchSuggestEnabled,
    spellingServiceEnabled: chrome.privacy?.services?.spellingServiceEnabled,
    translationServiceEnabled: chrome.privacy?.services?.translationServiceEnabled,
    networkPredictionEnabled: chrome.privacy?.network?.networkPredictionEnabled,
  };
  return map[key] || null;
}

function readSetting(obj, query = {}) {
  return new Promise((resolve) => {
    if (!obj || typeof obj.get !== "function") {
      resolve(null);
      return;
    }
    obj.get(query, (details) => resolve(details));
  });
}

function writeSetting(obj, details) {
  return new Promise((resolve, reject) => {
    if (!obj || typeof obj.set !== "function") {
      reject(new Error("Setting API not available"));
      return;
    }
    obj.set(details, () => {
      if (chrome.runtime.lastError) {
        reject(new Error(chrome.runtime.lastError.message));
      } else {
        resolve(true);
      }
    });
  });
}

async function handleAction(action, params = {}) {
  switch (action) {
    // ── Tabs & Tab Groups ──────────────────────────────────────────────
    case "list_tabs": {
      const tabs = await chrome.tabs.query({});
      return tabs.map((t) => ({
        id: t.id,
        windowId: t.windowId,
        groupId: t.groupId,
        title: t.title,
        url: t.url,
        pinned: t.pinned,
        active: t.active,
      }));
    }

    case "open_tab": {
      const tab = await chrome.tabs.create({
        url: params.url,
        active: params.active !== false,
      });
      return { id: tab.id, url: tab.url, title: tab.title };
    }

    case "close_tabs": {
      const ids = (params.tabIds || []).map(Number).filter(Boolean);
      if (ids.length === 0) throw new Error("tabIds is required");
      await chrome.tabs.remove(ids);
      return { closed: ids };
    }

    case "group_tabs": {
      const groups = Array.isArray(params.groups) ? params.groups : [];
      const results = [];
      for (const g of groups) {
        const tabIds = (g.tabIds || []).map(Number).filter(Boolean);
        if (tabIds.length === 0) continue;
        const groupId = await chrome.tabs.group({ tabIds });
        const props = {};
        if (typeof g.title === "string") props.title = g.title;
        if (typeof g.color === "string") props.color = g.color;
        if (typeof g.collapsed === "boolean") props.collapsed = g.collapsed;
        if (Object.keys(props).length > 0) {
          await chrome.tabGroups.update(groupId, props);
        }
        results.push({ groupId, title: g.title, color: g.color, count: tabIds.length });
      }
      return { ok: true, groups: results };
    }

    case "ungroup_tabs": {
      const ids = (params.tabIds || []).map(Number).filter(Boolean);
      if (ids.length === 0) throw new Error("tabIds is required");
      await chrome.tabs.ungroup(ids);
      return { ungrouped: ids };
    }

    case "organize_tabs_by_domain": {
      const minTabs = Number(params.min_tabs) || 2;
      const tabs = await chrome.tabs.query({ currentWindow: true });
      const byDomain = new Map();

      for (const tab of tabs) {
        if (!tab.url || tab.pinned) continue;
        try {
          const url = new URL(tab.url);
          if (url.protocol !== "http:" && url.protocol !== "https:") continue;
          const host = url.hostname.replace(/^www\./, "");
          if (!byDomain.has(host)) byDomain.set(host, []);
          byDomain.get(host).push(tab.id);
        } catch {
          // Ignore non-standard URLs
        }
      }

      const created = [];
      for (const [domain, tabIds] of byDomain.entries()) {
        if (tabIds.length >= minTabs) {
          const groupId = await chrome.tabs.group({ tabIds });
          await chrome.tabGroups.update(groupId, { title: domain });
          created.push({ domain, groupId, count: tabIds.length });
        }
      }
      return { groups_created: created };
    }

    // ── Bookmarks ──────────────────────────────────────────────────────
    case "list_bookmarks": {
      return await chrome.bookmarks.getTree();
    }

    case "bookmark_ops": {
      const ops = Array.isArray(params.ops) ? params.ops : [];
      const createdFolders = {};
      const results = [];

      for (const op of ops) {
        if (op.type === "create_folder") {
          const parentId = createdFolders[op.parentRef] || op.parentId || "1";
          const folder = await chrome.bookmarks.create({ parentId, title: op.title });
          if (op.ref) createdFolders[op.ref] = folder.id;
          results.push({ type: "create_folder", ref: op.ref, id: folder.id, title: op.title });
        } else if (op.type === "create") {
          const parentId = createdFolders[op.parentRef] || op.parentId || "1";
          const node = await chrome.bookmarks.create({
            parentId,
            title: op.title || "",
            url: op.url,
          });
          results.push({ type: "create", id: node.id, title: node.title });
        } else if (op.type === "move") {
          const parentId = createdFolders[op.parentRef] || op.parentId;
          await chrome.bookmarks.move(String(op.id), { parentId });
          results.push({ type: "move", id: op.id, parentId });
        } else if (op.type === "update") {
          const changes = {};
          if (typeof op.title === "string") changes.title = op.title;
          if (typeof op.url === "string") changes.url = op.url;
          await chrome.bookmarks.update(String(op.id), changes);
          results.push({ type: "update", id: op.id, changes });
        } else if (op.type === "remove") {
          await chrome.bookmarks.remove(String(op.id));
          results.push({ type: "remove", id: op.id });
        } else if (op.type === "remove_tree") {
          await chrome.bookmarks.removeTree(String(op.id));
          results.push({ type: "remove_tree", id: op.id });
        }
      }
      return { ok: true, count: results.length, createdFolders, results };
    }

    // ── Downloads & History ────────────────────────────────────────────
    case "list_downloads": {
      const limit = Number(params.limit) || 30;
      const items = await chrome.downloads.search({
        limit,
        orderBy: ["-startTime"],
      });
      return items.map((d) => ({
        id: d.id,
        filename: d.filename,
        url: d.url,
        state: d.state,
        fileSize: d.fileSize,
        startTime: d.startTime,
      }));
    }

    case "search_history": {
      const items = await chrome.history.search({
        text: params.query || "",
        maxResults: Number(params.limit) || 50,
      });
      return items.map((h) => ({
        id: h.id,
        url: h.url,
        title: h.title,
        visitCount: h.visitCount,
        lastVisitTime: h.lastVisitTime,
      }));
    }

    // ── Extensions ─────────────────────────────────────────────────────
    case "list_extensions": {
      const exts = await chrome.management.getAll();
      return exts.map((e) => ({
        id: e.id,
        name: e.name,
        version: e.version,
        enabled: e.enabled,
        type: e.type,
      }));
    }

    case "set_extension_enabled": {
      if (!params.id || typeof params.enabled !== "boolean") {
        throw new Error("id and enabled (boolean) are required");
      }
      await chrome.management.setEnabled(String(params.id), params.enabled);
      return { id: params.id, enabled: params.enabled };
    }

    // ── Privacy & Site Content Settings ────────────────────────────────
    case "get_privacy_status": {
      const keys = [
        "thirdPartyCookiesAllowed",
        "doNotTrackEnabled",
        "autofillEnabled",
        "autofillAddressEnabled",
        "autofillCreditCardEnabled",
        "passwordSavingEnabled",
        "safeBrowsingEnabled",
        "searchSuggestEnabled",
        "networkPredictionEnabled",
      ];
      const out = {};
      await Promise.all(
        keys.map(async (k) => {
          out[k] = await readSetting(getPrivacyTarget(k));
        })
      );
      return out;
    }

    case "set_privacy_setting": {
      const target = getPrivacyTarget(params.key);
      if (!target) {
        throw new Error(`Unsupported or unavailable privacy key: ${params.key}`);
      }
      await writeSetting(target, { value: params.value });
      return { key: params.key, value: params.value, ok: true };
    }

    case "get_content_setting": {
      const settingObj = chrome.contentSettings?.[params.type];
      if (!settingObj) {
        throw new Error(`Unsupported content setting type: ${params.type}`);
      }
      const primaryUrl = params.url || "https://example.com/*";
      return await readSetting(settingObj, { primaryUrl });
    }

    case "set_content_setting": {
      const settingObj = chrome.contentSettings?.[params.type];
      if (!settingObj) {
        throw new Error(`Unsupported content setting type: ${params.type}`);
      }
      await writeSetting(settingObj, {
        primaryPattern: params.pattern,
        setting: params.setting,
      });
      return { type: params.type, pattern: params.pattern, setting: params.setting, ok: true };
    }

    default:
      throw new Error(`Unsupported action: ${action}`);
  }
}

async function connect() {
  if (
    socket &&
    (socket.readyState === WebSocket.OPEN ||
      socket.readyState === WebSocket.CONNECTING)
  ) {
    return;
  }

  const { port, token } = await getConfig();
  if (!token) {
    isConnected = false;
    lastError = "No auth token configured. Paste token from ~/.nexusspire/token.";
    return;
  }

  try {
    socket = new WebSocket(`ws://127.0.0.1:${port}`);
  } catch (err) {
    isConnected = false;
    lastError = String(err);
    return;
  }

  socket.addEventListener("open", () => {
    lastError = null;
    socket.send(JSON.stringify({ type: "auth", token }));
  });

  socket.addEventListener("message", async (event) => {
    let msg;
    try {
      msg = JSON.parse(event.data);
    } catch {
      return;
    }

    if (msg.type === "auth_ok") {
      isConnected = true;
      lastError = null;
      return;
    }
    if (msg.type === "auth_error") {
      isConnected = false;
      lastError = msg.error || "Authentication rejected";
      socket.close();
      return;
    }

    if (!msg.id || !msg.action) return;
    try {
      const data = await handleAction(msg.action, msg.params);
      await sendResponse({ id: msg.id, ok: true, data });
    } catch (err) {
      await sendResponse({
        id: msg.id,
        ok: false,
        error: err?.message || String(err),
      });
    }
  });

  socket.addEventListener("close", () => {
    isConnected = false;
    socket = null;
  });

  socket.addEventListener("error", () => {
    isConnected = false;
    lastError = `Could not reach ws://127.0.0.1:${port}`;
  });
}

chrome.runtime.onInstalled.addListener(async () => {
  await chrome.alarms.create(KEEPALIVE_ALARM, { periodInMinutes: 0.5 });
  await connect();
});

chrome.runtime.onStartup.addListener(async () => {
  await chrome.alarms.create(KEEPALIVE_ALARM, { periodInMinutes: 0.5 });
  await connect();
});

chrome.alarms.onAlarm.addListener(async (alarm) => {
  if (alarm.name !== KEEPALIVE_ALARM) return;
  if (socket && socket.readyState === WebSocket.OPEN) {
    socket.send(JSON.stringify({ type: "ping" }));
  } else {
    await connect();
  }
});

chrome.runtime.onMessage.addListener((message, _sender, sendResp) => {
  (async () => {
    if (message?.type === "get_status") {
      sendResp({ connected: isConnected, error: lastError });
      return;
    }
    if (message?.type === "reconnect") {
      if (socket) {
        socket.close();
        socket = null;
      }
      await connect();
      sendResp({ ok: true });
      return;
    }
    sendResp({ ok: false });
  })();
  return true;
});
