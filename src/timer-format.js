// Act Timer row text and formatting (spec 0002, "The Overlay rows"), shared
// by the Overlay (main.js) and the Settings window (settings.js).

// H:MM:SS, hours unbounded and not padded, rounded down to whole seconds.
export function formatHms(ms) {
  const total = Math.max(0, Math.floor(ms / 1000));
  const h = Math.floor(total / 3600);
  const m = Math.floor(total / 60) % 60;
  const s = total % 60;
  return h + ":" + String(m).padStart(2, "0") + ":" + String(s).padStart(2, "0");
}

// The values a row shows `sinceMs` after it was received: a running timer
// adds the elapsed time, everything else is static.
export function timerValues(row, sinceMs) {
  const add = row && row.status === "running" ? Math.max(0, sinceMs) : 0;
  return { actMs: (row.actMs || 0) + add, runMs: (row.runMs || 0) + add };
}

// What a timer row shows: its accent state, whether the times are muted, and
// the segments ([cls, text]). `hold` is "reset", "finish" or null.
export function timerRowParts(row, hold, sinceMs) {
  if (hold === "reset") return { state: "red", hold, parts: [["area", "Hold to reset"]] };
  if (hold === "finish") return { state: "yellow", hold, parts: [["area", "Hold to finish"]] };
  row = row || { status: "noRun" };
  if (row.status === "noRun") return { state: "neutral", parts: [["hint", "No Run yet"]] };
  if (row.status === "ready") return { state: "neutral", parts: [["hint", "Starts in next Area"]] };
  const v = timerValues(row, sinceMs);
  const manual = row.status === "paused" && row.pauseReason === "manual";
  const t = manual ? "num t muted" : "num t";
  const parts = [
    ["num act", "Act " + (row.act != null ? row.act : "?")],
    [t, formatHms(v.actMs)],
    [t, "Run " + formatHms(v.runMs)],
  ];
  if (manual) parts.push(["paused", "Paused"]);
  if (row.status === "finished") parts.push(["done", "Done"]);
  const state = row.status === "running" ? "green" : manual ? "yellow" : "neutral";
  return { state, parts };
}

export function timerRowText(row, hold, sinceMs) {
  return timerRowParts(row, hold, sinceMs).parts.map((p) => p[1]).join(" · ");
}
