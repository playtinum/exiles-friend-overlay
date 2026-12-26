// Written for Exiles Friend Overlay, not copied from LazyPoe2 (see ../SOURCE.md):
// upstream's settings.ts is the app's whole settings store. Only the type that
// item/trade.ts imports is kept, with upstream's values.

/** Which listings a search returns, as the trade site names them. */
export type SaleType = "securable" | "available" | "onlineleague" | "online" | "any";
