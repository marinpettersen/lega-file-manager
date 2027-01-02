import React from "react";
import ReactDOM from "react-dom/client";
import { isTauri } from "@tauri-apps/api/core";
import App from "./App";
import "./styles/app.css";

async function mulai() {
  let galeri: React.ReactNode;
  // Mock hanya di dev di luar Tauri. `import.meta.env.DEV` menjadi `false` saat build, jadi cabang ini dan
  // seluruh src/dev dibuang dari bundel produksi (dibuktikan oleh `npm run cek:bundel`).
  if (import.meta.env.DEV && !isTauri()) {
    const { installMock } = await import("./dev/mock");
    installMock();
    if (new URLSearchParams(location.search).has("galeri")) {
      const { Galeri } = await import("./dev/Galeri");
      galeri = <Galeri />;
    }
  }
  ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(
    <React.StrictMode>
      <App galeri={galeri} />
    </React.StrictMode>,
  );
}

void mulai();
