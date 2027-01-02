/** Potongan yang dipakai bersama oleh Peta Disk dan File Besar. */
import { useEffect, useState } from "react";
import { ExternalLink, Lock } from "lucide-react";
import { Button } from "../components/Button";
import { TombolHapus } from "../components/TombolHapus";
import { Num } from "../components/Num";
import { BottomBar } from "../components/Shell";
import { api, toAppError } from "../lib/api";
import { driveLetter } from "../lib/drive";
import { karakter } from "../lib/format";
import { driveRoot } from "../lib/path";
import { useApp } from "../lib/store";
import { TERLINDUNGI } from "../treemap/Treemap";

export function Gembok() {
  return (
    <span title={TERLINDUNGI} className="inline-flex shrink-0">
      <Lock aria-hidden="true" size={14} className="text-sec" />
      <span className="sr-only">{TERLINDUNGI}</span>
    </span>
  );
}

/** Detik epoch sekarang, diperbarui tiap `ms`. */
export function useSekarang(ms = 30_000): number {
  const [t, setT] = useState(() => Date.now() / 1000);
  useEffect(() => {
    const id = setInterval(() => setT(Date.now() / 1000), ms);
    return () => clearInterval(id);
  }, [ms]);
  return t;
}

/** Pemberitahuan bila drive hasil yang sedang dilihat sudah dicabut atau tidak terbaca. */
export function useDriveHilang(path: string | null): string | null {
  const drives = useApp((s) => s.drives);
  const root = path ? driveRoot(path) : null;
  if (!root || !drives) return null;
  const d = drives.find((x) => x.root === root);
  return !d || d.status === "tidak_tersedia" ? driveLetter({ root }) : null;
}

/**
 * Bilah bawah: item terpilih, "Buka di Explorer" (R-38), dan Hapus. Item terlindungi tidak bisa dihapus (R-12).
 */
export function BilahPilihan({ nama, kosong, ukuran, path, menunggu, usang, terlindungi, keterangan, hapus }: { /** null = tidak ada item yang bisa dikenai aksi: barisnya belum dimuat, atau (`kosong`) tidak ada yang dipilih. */ nama: string | null; kosong?: boolean; ukuran: string; path: string | null; /** Sedang dimuat ulang: aksi mati seketika, tetapi tampilan redupnya baru muncul bila lama. */ menunggu?: boolean; /** Barisnya mungkin sudah tidak benar: aksi mati. */ usang?: boolean; terlindungi: boolean; keterangan?: string | null; hapus?: { alasan: string | null; onHapus: () => void } }) {
  return (
    <BottomBar
      left={
        <div className="min-w-0">
          <p className="flex min-w-0 items-center gap-2">
            <span className="truncate font-semibold" title={nama ?? undefined}>{nama !== null ? `${nama} dipilih` : kosong ? "Tidak ada yang dipilih" : "Memuat baris yang dipilih…"}</span>
            <Num className="shrink-0 text-small text-sec">{ukuran}</Num>
            {terlindungi ? (
              <span className="flex shrink-0 items-center gap-1 text-small text-sec">
                <Lock aria-hidden="true" size={14} />
                {TERLINDUNGI}
              </span>
            ) : null}
          </p>
          {/* Teks terlihat, bukan tooltip: terbaca juga tanpa mouse. */}
          {keterangan ? <p role="status" className="truncate text-meta text-sec" title={keterangan}>{keterangan}</p> : null}
        </div>
      }
      right={
        <>
        <Button
          icon={ExternalLink}
          disabled={path === null || menunggu || usang}
          className={menunggu ? "transition-opacity! disabled:delay-300" : undefined}
          onClick={() => {
            if (path !== null) api.revealPath({ path }).catch((e) => useApp.getState().pushToast({ tone: "error", message: toAppError(e).pesan }));
          }}
        >
          Buka di Explorer
        </Button>
        {hapus ? <TombolHapus alasan={hapus.alasan} onHapus={hapus.onHapus} /> : null}
        </>
      }
    />
  );
}

/** Nama di kolom sempit dipotong di tengah oleh CSS: awalnya yang menyusut, akhir dan ekstensinya selalu tampil. */
export function NamaTengah({ nama }: { nama: string }) {
  const huruf = karakter(nama);
  const potong = Math.max(huruf.length - 12, 0);
  return (
    <span data-nama className="flex min-w-0 whitespace-pre" title={nama}>
      {potong > 0 ? <span className="truncate whitespace-pre!">{huruf.slice(0, potong).join("")}</span> : null}
      <span className="shrink-0">{huruf.slice(potong).join("")}</span>
    </span>
  );
}
