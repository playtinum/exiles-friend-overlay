import { defineConfig } from "vitest/config";

// Unit tests: our own next to the code in `src`, and the tests vendored with
// the LazyPoe2 logic (vendor/lazypoe2, ADR 0005).
export default defineConfig({
  test: {
    include: ["src/**/*.test.ts", "vendor/**/*.test.ts"],
  },
});
