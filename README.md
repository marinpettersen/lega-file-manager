# Lega

Aplikasi desktop Windows (Rust + Tauri 2 + React) untuk melihat ke mana ruang disk habis, lalu membebaskan dan merapikannya dengan aman.

Sumber kebenaran: `SPEC.md`. Panduan kerja: `CLAUDE.md`. Catatan pengembangan: `DEV-LOG.md`.

## Perintah

```
npm install
npm run tauri dev        # jalankan aplikasi
cargo test -p lega-core  # tes logika inti
npm test                 # tes frontend
```

## Struktur

- `crates/lega-core/`: logika murni, tanpa Tauri
- `src-tauri/`: shell Tauri yang tipis
- `src/`: frontend React + TypeScript + Tailwind v4
