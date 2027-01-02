import { useEffect, useId, useRef, useState, type KeyboardEvent, type ReactNode } from "react";
import { Check, CircleAlert, Trash2, TriangleAlert, type LucideIcon } from "lucide-react";
import { toAppError } from "../lib/api";
import { bytesOrNA, countOrNA, formatCount, NA } from "../lib/format";
import { isKeyHeld } from "../lib/shortcuts";
import { Button } from "./Button";
import { Dialog } from "./Dialog";
import { PathText } from "./PathText";

/** Jeda sesudah dialog terbuka sebelum Enter dianggap disengaja. */
const JEDA_ENTER_MS = 250;
/** Paling banyak path yang disebut di dialog; sisanya "dan N lainnya" (R-28). */
const MAKS_PATH = 5;

export interface ConfirmDialogProps {
  open: boolean;
  /** Cancel, Esc, klik di luar, dan setelah konfirmasi berhasil. Induk menutup dialog di sini. */
  onClose: () => void;
  /** Dijalankan sekali. Bila menolak, galatnya tampil di dialog dan pengguna boleh mencoba lagi. */
  onConfirm: () => void | Promise<unknown>;
  title: string;
  /** Kalimat ringkasan: jumlah, ukuran, dan apa yang terjadi. */
  summary?: ReactNode;
  /** Path yang terdampak; ditampilkan paling banyak 5. */
  paths?: readonly string[];
  /** Jumlah sebenarnya bila lebih besar dari `paths` (mis. grup duplikat dengan lebih dari 500 salinan). */
  total?: number;
  /** Ada bila tindakan tidak boleh dikonfirmasi (mis. daftarnya sudah berubah); ditulis di dialog. */
  alasanMati?: string | null;
  /** Angkanya masih dihitung: belum boleh dikonfirmasi. */
  belumSiap?: boolean;
  /** Bersama `alasanMati`: tombol untuk membuka dialog yang sama dengan angka terbaru. */
  onBukaLagi?: () => void;
  /** Catatan bertanda centang di bawah daftar, mis. "Satu salinan di setiap grup tetap disimpan". */
  note?: ReactNode;
  /**
   * Penghapusan permanen (Kosongkan Recycle Bin/karantina, R-31). Kalimat ringkasan dan catatan peringatan disusun di
   * sini supaya sama di semua tempat: permanen, ukuran, jumlah item, dan "Tidak tersedia" bila tidak diketahui.
   */
  permanent?: { scope: string; size: number | null; count: number | null; extra?: string; minimal?: boolean };
  confirmLabel: string;
  cancelLabel?: string;
  /** `danger` (bawaan): tombol merah penuh, satu-satunya di aplikasi (R-29). `primary` untuk konfirmasi biasa. */
  tone?: "danger" | "primary";
  icon?: LucideIcon;
  /** Fokus awal di tombol batal, sehingga Enter membatalkan. Bawaan untuk tombol merah. */
  fokusBatal?: boolean;
  children?: ReactNode;
}

/**
 * Dialog konfirmasi (R-28, R-29, R-31, R-U6). Esc membatalkan; Enter menjalankan tombol yang sedang fokus. Di dialog
 * berbahaya (`danger`) hanya tombol merah yang difokus yang bisa mengonfirmasi, dan sesudah galat atau saat menjadi usang
 * fokus kembali ke "Batal"; di dialog biasa Enter di luar tombol juga mengonfirmasi. Tidak pernah untuk Enter yang sedang
 * ditahan saat dialog dibuka, penekanan berulang, atau penekanan dalam {JEDA_ENTER_MS} ms pertama. Konfirmasi hanya
 * terkirim sekali.
 */
export function ConfirmDialog(props: ConfirmDialogProps) {
  return props.open ? <Isi {...props} /> : null;
}

/** Kalimat ringkasan R-31: permanen, ukuran, dan jumlah item (angka yang tidak diketahui ditulis "Tidak tersedia", bukan 0). */
export function ringkasPermanen(p: { scope: string; size: number | null; count: number | null; extra?: string; minimal?: boolean }): string {
  const jumlah = p.count == null ? `jumlah item ${NA}` : `${countOrNA(p.count)} item`;
  return `Langkah ini permanen dan tidak bisa diurungkan. Isi ${p.scope} akan dihapus selamanya: ukuran ${p.minimal && p.size != null ? "minimal " : ""}${bytesOrNA(p.size)}, ${jumlah}.${p.extra ? ` ${p.extra}` : ""}`;
}

function Isi({ onClose, onConfirm, title, summary: ringkasan, paths, note, permanent, confirmLabel, cancelLabel = "Batal", tone = "danger", icon: Ikon = Trash2, children, total, alasanMati, belumSiap, onBukaLagi, fokusBatal = tone === "danger" }: ConfirmDialogProps) {
  const idJudul = useId();
  const idUraian = useId();
  const [sibuk, setSibuk] = useState(false);
  const [galat, setGalat] = useState<string | null>(null);
  const terkirim = useRef(false);
  const dibukaPada = useRef(Date.now());
  // Enter yang sudah ditahan saat dialog dibuka (mis. membuka dengan Enter lalu menahannya).
  const enterTertahan = useRef(isKeyHeld("Enter"));
  const barisTombol = useRef<HTMLDivElement>(null);

  // Sesudah Dialog memfokus panelnya (efek anak berjalan lebih dulu, jadi tunggu satu putaran).
  useEffect(() => {
    if (!fokusBatal) return;
    const t = setTimeout(() => barisTombol.current?.querySelector("button")?.focus(), 0);
    return () => clearTimeout(t);
  }, [fokusBatal]);

  // Tombol merah yang baru dimatikan (usang) atau baru gagal tidak boleh meninggalkan fokus menggantung.
  useEffect(() => {
    if (tone === "danger" && !sibuk && (galat || alasanMati)) barisTombol.current?.querySelector("button")?.focus();
  }, [tone, sibuk, galat, alasanMati]);

  useEffect(() => {
    const lepas = (e: globalThis.KeyboardEvent) => {
      if (e.key === "Enter") enterTertahan.current = false;
    };
    window.addEventListener("keyup", lepas, true);
    return () => window.removeEventListener("keyup", lepas, true);
  }, []);

  // Dialog di atasnya baru ditutup: penekanan yang menutupnya (atau yang langsung menyusul) bukan untuk dialog ini.
  // Perlakukan seperti baru dibuka: Enter harus dilepas dulu dan jeda berlalu.
  function kembaliTeratas() {
    dibukaPada.current = Date.now();
    enterTertahan.current = isKeyHeld("Enter");
  }

  async function konfirmasi(e?: { detail: number }) {
    // Klik kedua sebuah klik ganda, atau klik yang datang tepat sesudah dialog muncul di bawah penunjuk, bukan
    // persetujuan. `detail` 0 = dari keyboard, yang dijaga tersendiri di bawah.
    if (e && (e.detail > 1 || (e.detail === 1 && Date.now() - dibukaPada.current < JEDA_ENTER_MS))) return;
    if (terkirim.current || alasanMati || belumSiap) return;
    terkirim.current = true;
    setSibuk(true);
    setGalat(null);
    try {
      await onConfirm();
      onClose();
    } catch (e) {
      terkirim.current = false;
      setSibuk(false);
      setGalat(toAppError(e).pesan);
    }
  }

  function onPanelKeyDown(e: KeyboardEvent<HTMLDivElement>) {
    if (e.key !== "Enter") return;
    const siap = !e.repeat && !enterTertahan.current && Date.now() - dibukaPada.current >= JEDA_ENTER_MS && !terkirim.current;
    if (!siap) {
      e.preventDefault(); // juga mencegah klik bawaan tombol yang sedang fokus
      return;
    }
    // Enter menjalankan tombol yang difokus (R-U6). Di luar tombol, dialog berbahaya tidak mengirim apa pun; dialog
    // biasa mengonfirmasi.
    if ((e.target as HTMLElement).tagName === "BUTTON") return;
    e.preventDefault();
    if (tone !== "danger") void konfirmasi();
  }

  const summary = permanent ? ringkasPermanen(permanent) : ringkasan;
  const tampil = paths?.slice(0, MAKS_PATH) ?? [];
  const sisa = (total ?? paths?.length ?? 0) - tampil.length;

  return (
    <Dialog open labelledBy={idJudul} describedBy={summary ? idUraian : undefined} role="alertdialog" dismissible={!sibuk} onClose={onClose} onPanelKeyDown={onPanelKeyDown} onRevealed={kembaliTeratas}>
      <div className="flex items-center gap-3">
        <span className={`flex size-10 shrink-0 items-center justify-center rounded-full bg-raised ${tone === "danger" ? "text-neg" : "text-sec"}`}>
          <Ikon aria-hidden="true" size={20} />
        </span>
        <h2 id={idJudul} className="text-panel font-semibold text-text">{title}</h2>
      </div>
      {summary ? <p id={idUraian} className="mt-4 text-body text-sec">{summary}</p> : null}
      {children}
      {tampil.length > 0 ? (
        <div className="mt-4 rounded-control bg-raised px-3 py-3 text-small text-text">
          <ul className="flex flex-col gap-1">
            {tampil.map((p, i) => (
              <li key={`${i}-${p}`}><PathText path={p} max={56} /></li>
            ))}
          </ul>
          {sisa > 0 ? <p className="mt-1 text-sec">dan {formatCount(sisa)} lainnya</p> : null}
        </div>
      ) : null}
      {note ? (
        <p className="mt-4 flex items-center gap-2 text-small text-sec">
          <Check aria-hidden="true" size={16} className="shrink-0" />
          {note}
        </p>
      ) : null}
      {permanent ? (
        <p data-catatan="permanen" className="mt-4 flex items-center gap-2 text-small text-sec">
          <TriangleAlert aria-hidden="true" size={16} className="shrink-0 text-text" />
          Entri Riwayat terkait menjadi tidak bisa diurungkan.
        </p>
      ) : null}
      {galat && !alasanMati ? (
        <p role="alert" className="mt-4 flex items-center gap-2 text-small font-medium text-text">
          <CircleAlert aria-hidden="true" size={16} className="shrink-0" />
          {galat}
        </p>
      ) : null}
      {alasanMati ? (
        <p role="alert" className="mt-4 flex items-center gap-2 text-small font-medium text-text">
          <CircleAlert aria-hidden="true" size={16} className="shrink-0" />
          {alasanMati}
        </p>
      ) : null}
      {alasanMati && onBukaLagi ? (
        <div className="mt-2">
          <Button size="sm" disabled={sibuk} onClick={onBukaLagi}>Buka lagi dengan angka terbaru</Button>
        </div>
      ) : null}
      <div ref={barisTombol} className="mt-6 flex justify-end gap-2">
        <Button kind="secondary" keycap="Esc" onClick={onClose} disabled={sibuk}>{cancelLabel}</Button>
        <Button kind={tone === "danger" ? "danger" : "primary"} icon={tone === "danger" ? Trash2 : undefined} loading={sibuk} disabled={Boolean(alasanMati) || belumSiap} onClick={(e) => void konfirmasi(e)}>{confirmLabel}</Button>
      </div>
    </Dialog>
  );
}
