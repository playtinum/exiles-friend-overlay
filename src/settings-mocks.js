// Dev-only mock Settings models for running settings.html standalone in a
// browser (settings.html?mock=<name>). Never used inside Tauri. Shape matches
// the Settings window contract from the Rust core.
export const SETTINGS_MOCKS = (() => {
  const H = 3600000, M = 60000, S = 1000;
  const hotkeys = { pause: "Ctrl+Shift+P", reset: "Ctrl+Shift+R", finish: "Ctrl+Shift+F" };
  const characters = [
    { name: "Newbie", class: "Witch", level: 12 },
    { name: "Oldie", class: "Monk", level: 47 },
    { name: "Friend", class: "Warrior", level: 14 },
  ];
  const actions = (o) => Object.assign({ pause: true, resume: false, reset: true, startRun: false, finish: true, undoFinish: false }, o);
  const currentActs = [{ act: 1, ms: 59 * M + 30 * S }, { act: 2, ms: 47 * M + 12 * S }];
  const run = (o) => Object.assign({
    runId: "2026-12-03T10:00:30#111", character: "Newbie", class: "Witch",
    startedAt: "2026-12-03T10:00:30", finishedAt: null, status: "current", acts: currentActs, runMs: 1 * H + 46 * M + 42 * S,
  }, o);
  const olderRuns = [
    run({ runId: "2026-11-20T18:02:11#9", character: "Oldie", class: "Monk", startedAt: "2026-11-20T18:02:11", finishedAt: "2026-11-23T21:40:00", status: "finished",
      acts: [{ act: 1, ms: 1 * H + 2 * M }, { act: 2, ms: 1 * H + 15 * M + 4 * S }, { act: 3, ms: 1 * H + 31 * M + 9 * S }, { act: 4, ms: 1 * H + 48 * M + 50 * S }], runMs: 5 * H + 37 * M + 3 * S }),
    run({ runId: "2026-11-15T09:12:40#7", character: null, class: null, startedAt: "2026-11-15T09:12:40", status: "unfinished",
      acts: [{ act: 1, ms: 12 * M + 3 * S }], runMs: 12 * M + 3 * S }),
  ];
  const base = () => ({
    clientLogFound: true,
    configError: null,
    characters,
    activeCharacter: "Newbie",
    xpPenalty: { enabled: true },
    actTimer: {
      enabled: true,
      hotkeys,
      row: { status: "running", pauseReason: null, act: 2, actMs: 47 * M + 12 * S, runMs: 1 * H + 46 * M + 42 * S },
      currentRun: { runId: "2026-12-03T10:00:30#111", character: "Newbie", class: "Witch", acts: currentActs },
      actions: actions({}),
      history: [run({}), ...olderRuns],
    },
  });
  const mocks = {};
  mocks.default = base();

  mocks["no-active-character"] = Object.assign(base(), { activeCharacter: null, characters: [] });
  mocks["no-active-character"].actTimer = Object.assign(mocks["no-active-character"].actTimer, {
    row: { status: "noRun", pauseReason: null, act: null, actMs: 0, runMs: 0 },
    currentRun: null,
    actions: actions({ reset: false, finish: false }),
    history: olderRuns,
  });

  mocks["config-error"] = Object.assign(base(), {
    configError: "config.json is not valid JSON. Fix or delete it to change settings here.",
    clientLogFound: false,
  });

  mocks["timer-off"] = base();
  mocks["timer-off"].actTimer.enabled = false;
  mocks["timer-off"].actTimer.row = { status: "paused", pauseReason: "manual", act: 2, actMs: 47 * M + 12 * S, runMs: 1 * H + 46 * M + 42 * S };
  mocks["timer-off"].actTimer.actions = actions({ pause: false, resume: true });

  mocks["unbound-run"] = base();
  Object.assign(mocks["unbound-run"].actTimer, {
    row: { status: "running", pauseReason: null, act: 1, actMs: 41 * S, runMs: 41 * S },
    currentRun: { runId: "2026-12-04T20:15:02#4242", character: null, class: null, acts: [{ act: 1, ms: 41 * S }] },
    actions: actions({ reset: false, finish: false }),
    history: [run({ runId: "2026-12-04T20:15:02#4242", character: null, class: null, startedAt: "2026-12-04T20:15:02", acts: [{ act: 1, ms: 41 * S }], runMs: 41 * S }),
      run({ status: "unfinished" }), ...olderRuns],
  });

  mocks["finished-run"] = base();
  const done = [{ act: 1, ms: 59 * M + 30 * S }, { act: 2, ms: 48 * M }, { act: 3, ms: 1 * H + 3 * M + 1 * S }, { act: 4, ms: 1 * H + 2 * M + 33 * S }];
  Object.assign(mocks["finished-run"].actTimer, {
    row: { status: "finished", pauseReason: null, act: 4, actMs: 1 * H + 2 * M + 33 * S, runMs: 3 * H + 53 * M + 4 * S },
    currentRun: { runId: "2026-12-03T10:00:30#111", character: "Newbie", class: "Witch", acts: done },
    actions: actions({ reset: false, finish: false, undoFinish: true }),
    history: [run({ acts: done, runMs: 3 * H + 53 * M + 4 * S, finishedAt: "2026-12-05T22:10:00" }), ...olderRuns],
  });

  mocks["long-history"] = base();
  const many = [run({})];
  for (let i = 1; i < 30; i++) {
    const day = String(28 - (i % 27)).padStart(2, "0");
    const finished = i % 3 === 0;
    const acts = [];
    for (let a = 1; a <= 1 + (i % 6); a++) acts.push({ act: a, ms: (40 + ((i * 7 + a * 13) % 50)) * M + ((i * a) % 60) * S });
    const total = acts.reduce((t, x) => t + x.ms, 0);
    many.push(run({
      runId: "2026-11-" + day + "T1" + (i % 10) + ":00:00#" + i,
      character: i % 5 === 0 ? null : "Char" + i, class: i % 5 === 0 ? null : ["Witch", "Monk", "Ranger", "Warrior"][i % 4],
      startedAt: "2026-11-" + day + "T1" + (i % 10) + ":00:00",
      finishedAt: finished ? "2026-11-" + day + "T23:00:00" : null,
      status: finished ? "finished" : "unfinished", acts, runMs: total,
    }));
  }
  mocks["long-history"].actTimer.history = many;

  // Layout section (spec 0003).
  const layout = (o) => Object.assign({ grouped: true, direction: "vertical", align: "left", order: ["xpPenalty", "actTimer"] }, o);
  mocks.grouped = Object.assign(base(), { _layout: layout({}) });
  mocks["grouped-right"] = Object.assign(base(), { _layout: layout({ align: "right", order: ["actTimer", "xpPenalty"] }) });
  mocks["grouped-side-by-side"] = Object.assign(base(), { _layout: layout({ direction: "horizontal" }) });
  mocks["grouped-timer-off"] = Object.assign(base(), { _layout: layout({}) });
  mocks["grouped-timer-off"].actTimer.enabled = false;
  mocks["grouped-none-on"] = Object.assign(base(), { _layout: layout({}) });
  mocks["grouped-none-on"].xpPenalty.enabled = false;
  mocks["grouped-none-on"].actTimer.enabled = false;
  mocks["grouped-config-error"] = Object.assign(base(), {
    configError: "config.json is not valid JSON. Fix or delete it to change settings here.",
    _layout: layout({ direction: "horizontal" }),
  });

  // Every mock gets the `layout` block the Rust side would build: the
  // Modules in order with their switches.
  const names = { xpPenalty: "XP Penalty", actTimer: "Act Timer" };
  for (const m of Object.values(mocks)) {
    const l = m._layout || layout({ grouped: false });
    delete m._layout;
    m.layout = {
      grouped: l.grouped,
      direction: l.direction,
      align: l.align,
      modules: l.order.map((id) => ({ module: id, name: names[id], enabled: m[id].enabled })),
    };
  }
  return mocks;
})();
