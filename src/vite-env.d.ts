/// <reference types="vite/client" />

interface ImportMetaEnv {
  /** "demo" forces the demo backend (fake data); see src/backend. */
  readonly VITE_BACKEND?: string;
}

interface ImportMeta {
  readonly env: ImportMetaEnv;
}
