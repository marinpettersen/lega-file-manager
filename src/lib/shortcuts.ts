/**
 * Satu-satunya tempat pintasan keyboard (SPEC R-U6). Layar tidak boleh memasang `keydown` sendiri untuk
 * Del, Backspace, Esc, atau Ctrl+Z, supaya aturan penjagaannya sama di mana-mana:
 *  - tombol tunggal tidak aktif saat pengguna mengetik di kolom isian (Backspace menghapus huruf, bukan naik folder);
 *  - tidak aktif saat dialog terbuka (dialog mengurus tombolnya sendiri);
 *  - tidak aktif saat komposisi IME, dan tidak mengulang saat tombol ditahan.
 */
import { useEffect, useRef } from "react";

// --- Pelacak tombol yang sedang ditahan (dipakai dialog untuk Enter yang sudah ditahan saat dialog dibuka) ---
const ditahan = new Set<string>();
let terpasang = false;

function pasangPelacak() {
  if (terpasang || typeof window === "undefined") return;
  terpasang = true;
  window.addEventListener("keydown", (e) => void ditahan.add(e.key), true);
  window.addEventListener("keyup", (e) => void ditahan.delete(e.key), true);
  window.addEventListener("blur", () => ditahan.clear());
}
pasangPelacak();

/** Apakah tombol ini sedang ditahan (keydown terlihat, keyup belum)? */
export const isKeyHeld = (key: string): boolean => ditahan.has(key);

// --- Tumpukan dialog ---
// Dialog bisa bertumpuk (dialog di atas dialog): hanya yang teratas menangani Esc, Enter, Tab, dan fokus.
interface Entri {
  id: symbol;
  panel: HTMLElement | null;
  /** Elemen yang memegang fokus saat dialog dibuka; fokus dikembalikan ke sini saat ditutup. */
  opener: Element | null;
  /** Dipanggil saat dialog ini kembali menjadi yang teratas karena dialog di atasnya ditutup. */
  onRevealed?: () => void;
}
const tumpukan: Entri[] = [];
// Dialog yang terakhir dilepas, untuk pertukaran dialog (tombol di A menutup A dan membuka B dalam satu pembaruan).
let terakhirLepas: Entri | null = null;
/**
 * `inert` hanya diatur di sini (bukan lewat render): tepat sesudah tumpukan berubah dan sebelum fokus dipindahkan, karena
 * browser menolak fokus di dalam subpohon `inert`. Wadah dialog adalah induk panelnya.
 */
function aturInert() {
  tumpukan.forEach((e, i) => e.panel?.parentElement?.toggleAttribute("inert", i !== tumpukan.length - 1));
}

/** Dipanggil dialog saat terbuka; mengembalikan penanda dan fungsi pelepas (yang juga mengembalikan fokus). */
export function registerDialog(panel: HTMLElement | null, opener: Element | null, onRevealed?: () => void): { id: symbol; opener: Element | null; release: () => void } {
  // Pembuka yang sudah terlepas karena ada di dalam dialog yang baru ditutup: warisi pembuka dialog itu.
  if (opener && !opener.isConnected && terakhirLepas?.panel?.contains(opener)) opener = terakhirLepas.opener;
  const entri: Entri = { id: Symbol("dialog"), panel, opener, onRevealed };
  tumpukan.push(entri);
  aturInert();
  let lepas = false;
  return {
    id: entri.id,
    // Pembuka yang sudah diselesaikan: dialog menyimpannya lagi, supaya pendaftaran ulang (StrictMode) tidak kehilangannya.
    opener,
    release: () => {
      if (lepas) return;
      lepas = true;
      const i = tumpukan.indexOf(entri);
      if (i < 0) return;
      const teratas = i === tumpukan.length - 1;
      const di_atas = tumpukan[i + 1];
      tumpukan.splice(i, 1);
      terakhirLepas = entri;
      aturInert();
      if (!teratas) {
        // Ditutup lebih dulu daripada dialog di atasnya: jangan mencuri fokus. Bila pembuka dialog di atas ada di
        // dalam dialog ini (atau sudah terlepas), pembuka asal diwariskan supaya tidak hilang.
        if (di_atas && (!di_atas.opener?.isConnected || entri.panel?.contains(di_atas.opener))) di_atas.opener = entri.opener;
      } else {
        const baru = tumpukan[tumpukan.length - 1];
        baru?.onRevealed?.();
        const sasaran = entri.opener instanceof HTMLElement && entri.opener.isConnected ? entri.opener : null;
        sasaran?.focus();
        // Pembuka hilang atau menolak fokus (mis. nonaktif): jatuh ke panel dialog teratas.
        if (!sasaran || document.activeElement !== sasaran) baru?.panel?.focus();
      }
    },
  };
}

export const isTopDialog = (id: symbol): boolean => tumpukan[tumpukan.length - 1]?.id === id;
export const dialogCount = (): number => tumpukan.length;
/** Memindahkan fokus ke dialog teratas (mis. setelah toast yang difokus ditutup). */
export function focusTopDialog(): void {
  tumpukan[tumpukan.length - 1]?.panel?.focus();
}
/** Ada dialog terbuka? Pintasan tunggal global mati selama ya. */
export const isDialogOpen = (): boolean =>
  tumpukan.length > 0 || (typeof document !== "undefined" && document.querySelector('[aria-modal="true"]') !== null);

// --- Penjaga ---
const INPUT_BUKAN_TEKS = new Set(["checkbox", "radio", "button", "submit", "reset", "range", "image", "file", "color"]);
const PERAN_KETIK = new Set(["textbox", "searchbox", "combobox", "spinbutton"]);

/** Apakah target ini kolom tempat pengguna mengetik? */
export function isTypingTarget(target: EventTarget | null): boolean {
  if (!(target instanceof HTMLElement)) return false;
  const tag = target.tagName;
  if (tag === "TEXTAREA" || tag === "SELECT") return true;
  if (tag === "INPUT") return !INPUT_BUKAN_TEKS.has((target as HTMLInputElement).type);
  const ce = target.closest("[contenteditable]")?.getAttribute("contenteditable");
  if (ce !== undefined && ce !== null && ce !== "false") return true;
  const peran = target.getAttribute("role");
  return peran !== null && PERAN_KETIK.has(peran);
}

export interface ShortcutOptions {
  /** Tetap aktif saat mengetik (mis. Esc untuk membatalkan). Bawaan: tidak. */
  allowTyping?: boolean;
  /** Tetap aktif saat tombol ditahan (pengulangan otomatis). Bawaan: tidak. */
  allowRepeat?: boolean;
  /** Matikan tanpa melepas hook. */
  enabled?: boolean;
}

interface Kombinasi {
  key: string;
  ctrl: boolean;
  shift: boolean;
  alt: boolean;
}

/** "Delete", "Backspace", "Escape", "ctrl+z". */
export function parseCombo(combo: string): Kombinasi {
  const bagian = combo.split("+");
  const key = bagian[bagian.length - 1];
  const pengubah = bagian.slice(0, -1).map((p) => p.toLowerCase());
  return { key: key.toLowerCase(), ctrl: pengubah.includes("ctrl"), shift: pengubah.includes("shift"), alt: pengubah.includes("alt") };
}

/** Apakah `keydown` ini cocok dengan kombinasi dan lolos semua penjagaan? Murni, mudah diuji. */
export function matchesShortcut(e: KeyboardEvent, combo: string, opts: ShortcutOptions = {}): boolean {
  const k = parseCombo(combo);
  if (e.key.toLowerCase() !== k.key) return false;
  if ((e.ctrlKey || e.metaKey) !== k.ctrl || e.shiftKey !== k.shift || e.altKey !== k.alt) return false;
  if (e.isComposing || e.defaultPrevented) return false;
  if (e.repeat && !opts.allowRepeat) return false;
  if (isDialogOpen()) return false;
  if (!opts.allowTyping && isTypingTarget(e.target)) return false;
  return true;
}

/** Pasang satu pintasan global. `combo` bisa satu atau beberapa (dipisah spasi tidak dipakai; kirim larik). */
export function useShortcut(combo: string | string[], handler: (e: KeyboardEvent) => void, opts: ShortcutOptions = {}): void {
  const ref = useRef({ handler, opts });
  ref.current = { handler, opts };
  const kunci = Array.isArray(combo) ? combo.join("|") : combo;
  useEffect(() => {
    const daftar = kunci.split("|");
    const onKey = (e: KeyboardEvent) => {
      const { handler: h, opts: o } = ref.current;
      if (o.enabled === false) return;
      if (daftar.some((c) => matchesShortcut(e, c, o))) {
        e.preventDefault();
        h(e);
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [kunci]);
}
