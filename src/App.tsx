import { useEffect, useMemo, useState } from "react";
import { createBackend } from "./backend";
import "./App.css";

function App() {
  const backend = useMemo(() => createBackend(), []);
  const [gitVersion, setGitVersion] = useState<string>("…");

  useEffect(() => {
    backend
      .gitVersion()
      .then(setGitVersion)
      .catch((e: unknown) => setGitVersion(`error: ${String(e)}`));
  }, [backend]);

  return (
    <main className="shell">
      <h1>Whylens</h1>
      <p>Read-only review of what coding agents change in your git repos.</p>
      <dl>
        <dt>Backend</dt>
        <dd>{backend.kind}</dd>
        <dt>Git</dt>
        <dd>{gitVersion}</dd>
      </dl>
    </main>
  );
}

export default App;
