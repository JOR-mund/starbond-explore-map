/**
 * Compile-time single-source-of-truth application version injected by `vite.config.ts`
 * directly from `package.json`. Updated automatically by `tools/bump-version.mjs`.
 */
export const APP_VERSION: string =
  typeof __APP_VERSION__ === 'string' && __APP_VERSION__.trim().length > 0
    ? __APP_VERSION__.trim()
    : '0.0.0';
