// Builds the unit catalog: imported data + overrides + traits resolved into
// the fields the scoring works with. Pure: takes parsed JSON, returns objects.

function resolve(unit, rules) {
  const resolved = {
    ...unit,
    resistances: { ...unit.resistances },
    damageType: 'physical',
    hits: 1,
    bonusVsTag: [],
    lessPhysical: 1,
    lessFromRanged: 1,
    immuneTo: [],
    vampiric: 0,
    notes: [],
    unknownTraits: [],
  };

  for (const trait of unit.traits) {
    const effect = rules.traits[trait.icon];
    switch (effect?.type) {
      case 'bonusVsTag':
        resolved.bonusVsTag.push({ tag: effect.tag, factor: effect.factor });
        break;
      case 'damageType':
        resolved.damageType = effect.damageType;
        break;
      case 'hits':
        resolved.hits = effect.count;
        break;
      case 'lessFromRanged':
        resolved.lessFromRanged = effect.factor;
        break;
      case 'lessPhysical':
        resolved.lessPhysical = effect.factor;
        break;
      case 'immune':
        resolved.immuneTo.push(effect.damageType);
        break;
      case 'resistance':
        resolved.resistances[effect.element] = effect.value;
        break;
      case 'vampiric':
        resolved.vampiric = effect.perOther;
        break;
      case 'note':
        resolved.notes.push({ group: effect.group, text: trait.text });
        break;
      default:
        // A trait the rules do not know yet (e.g. after a game patch).
        resolved.unknownTraits.push(trait.text);
        resolved.notes.push({ group: 'unknown', text: trait.text });
    }
  }
  return resolved;
}

/**
 * @returns {{ units: object[], byId: Map<string, object> }}
 */
export function buildCatalog(unitsJson, rulesJson, overridesJson = { units: {} }) {
  const units = unitsJson.units.map((unit) =>
    resolve({ ...unit, ...(overridesJson.units?.[unit.id] ?? {}) }, rulesJson),
  );
  return { units, byId: new Map(units.map((u) => [u.id, u])) };
}

/** Parses a count as typed or shown in game: "1.000", "1,000" and "1000" are all 1000. */
export function parseCount(text) {
  const digits = String(text ?? '').replace(/[^0-9]/g, '');
  return digits === '' ? 0 : Number(digits);
}

/** Formats a number the way the game shows it: 1.000 */
export function formatCount(n) {
  return String(Math.round(n)).replace(/\B(?=(\d{3})+(?!\d))/g, '.');
}
