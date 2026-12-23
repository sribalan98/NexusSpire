// language: JavaScript (Extension Popup), file: extension/popup.js

async function refreshStatus() {
  const el = document.getElementById("status");
  const resp = await chrome.runtime.sendMessage({ type: "get_status" });
  if (resp?.connected) {
    el.textContent = "Connected to NexusSpire server";
    el.className = "status ok";
  } else {
    el.textContent = resp?.error || "Disconnected";
    el.className = "status err";
  }
}

document.addEventListener("DOMContentLoaded", async () => {
  const { port, token } = await chrome.storage.local.get(["port", "token"]);
  document.getElementById("port").value = port || 47891;
  document.getElementById("token").value = token || "";
  await refreshStatus();

  document.getElementById("save").addEventListener("click", async () => {
    const nextPort = Number(document.getElementById("port").value) || 47891;
    const nextToken = document.getElementById("token").value.trim();
    await chrome.storage.local.set({ port: nextPort, token: nextToken });
    await chrome.runtime.sendMessage({ type: "reconnect" });
    setTimeout(refreshStatus, 400);
  });
});
