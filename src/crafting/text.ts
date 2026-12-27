// The engine's texts carry `{name}` placeholders and their values beside
// them (spec 0005, "The simulation"): this fills them in. No text is
// reworded here.
import type { CraftLog } from "../../vendor/lazypoe2/src/item/craft-simulation";

/** Fills `{name}` placeholders from `vars`; a name without a value stays as written. */
export function fill(text: string, vars?: Record<string, string | number>): string {
  if (!vars) return text;
  return text.replace(/\{(\w+)\}/g, (whole, name: string) => (name in vars ? String(vars[name]) : whole));
}

/** One line of a step's log: its values, and its Modifier as `{mod}`. */
export const logText = (log: CraftLog): string => fill(log.text, { ...log.vars, ...(log.mod !== undefined ? { mod: log.mod } : {}) });

/** `3 × Chaos Orb`. */
export const materialText = (m: { name: string; count: number }): string => `${m.count} × ${m.name}`;
