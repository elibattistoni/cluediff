import ReactDOM from "react-dom/client";
import "../../../src/styles/fonts.css";
import "../../../src/styles/tokens.css";
import "../../../src/styles/base.css";
import { Prototype } from "./Prototype";

// What the content security policy blocked (see PROTO_CSP in vite.config.ts), for the measurements.
const blocked: string[] = [];
(window as unknown as { cspBlocked: string[] }).cspBlocked = blocked;
document.addEventListener("securitypolicyviolation", (event) => {
  blocked.push(`${event.effectiveDirective}: ${event.blockedURI}`);
});

// No StrictMode: it draws everything twice in development, which would
// double the frame times the scroll test measures.
ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(<Prototype />);
