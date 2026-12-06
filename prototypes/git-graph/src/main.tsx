import ReactDOM from "react-dom/client";
import "../../../src/styles/fonts.css";
import "../../../src/styles/tokens.css";
import "../../../src/styles/base.css";
import { Prototype } from "./Prototype";

// No StrictMode: it draws everything twice in development, which would
// double the frame times the scroll test measures.
ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(<Prototype />);
