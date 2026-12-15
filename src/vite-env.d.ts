/// <reference types="vite/client" />

interface ImportMetaEnv {
  /** "demo" forces the demo backend (fake data); see src/backend. */
  readonly VITE_BACKEND?: string;
  /** Features still being built are in this build; see vite.config.ts. */
  readonly VITE_UNFINISHED: boolean;
}

interface ImportMeta {
  readonly env: ImportMetaEnv;
}
