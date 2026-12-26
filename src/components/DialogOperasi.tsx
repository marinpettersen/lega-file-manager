/** Dialog operasi global: tampil di layar mana pun, jadi masalah sebuah operasi tidak bisa terlewat. */
import { useEffect, useId, useRef, useState, type ReactNode } from "react";
import { Trash2, TriangleAlert, Undo2 } from "lucide-react";
import {
  jalankanHapus, karantinakan, kosongkanBin, kosongkanKarantina, mintaUrungTerakhir, tutupOperasi, urungkan, useAksi,
  type CaraHapus, type PermintaanHapus, type TampilOperasi,
} from "../lib/actions";
import { driveLetter, recycleView } from "../lib/drive";
import { useDup } from "../lib/dupes";
import { bytesOrNA, formatBytes, formatCount, formatWaktu, NA } from "../lib/format";
import { driveRoot } from "../lib/path";
import { useRapikan } from "../lib/rapikan";
import { NAMA_URUNG } from "../lib/riwayat";
import { usePindai } from "../lib/scan";
import { useShortcut } from "../lib/shortcuts";
import { useApp } from "../lib/store";
import type { DriveDto, HistoryRow, OpReport, Skip } from "../lib/types";
import { Button } from "./Button";
import { ConfirmDialog } from "./ConfirmDialog";
import { Dialog } from "./Dialog";
import { DaftarItem, Sesudah } from "./Laporan";
import { Meter } from "./Meter";
import { Num } from "./Num";

/** Ketukan yang datang tepat sesudah dialog muncul (klik ganda pada tombol sebelumnya) diabaikan. */
const JEDA_KLIK_MS = 400;

/** Tutup dialog ini saja: dialog yang sudah diganti oleh yang lain tidak boleh ikut tertutup. */
const tutupIni = (t: TampilOperasi) => () => {
  if (useAksi.getState().tampil === t) tutupOperasi();
};

function ringkasanHapus(p: PermintaanHapus): string {
  const ukuran = p.bytes === null ? `ukurannya ${NA}` : p.tidakLengkap ? `ukuran minimal ${formatBytes(p.bytes)} (tidak lengkap)` : `total ${formatBytes(p.bytes)}`;
  const isi = p.satuan === "item" && p.berkas !== p.jumlah ? (p.berkas === null ? `jumlah file di dalamnya ${NA}` : `${formatCount(p.berkas)} file`) : null;
  return `${formatCount(p.jumlah)} ${p.satuan}${isi ? ` (${isi})` : ""}, ${ukuran}, dipindahkan ke Recycle Bin. Bisa diurungkan selama Recycle Bin belum dikosongkan.`;
}

function KonfirmasiHapus({ t, p }: { t: TampilOperasi; p: PermintaanHapus }) {
  const [usang, setUsang] = useState(false);
  useEffect(() => {
    // Sekali usang tetap usang: pengguna harus melihat daftarnya lagi.
    const cek = () => {
      if (!p.masihSama()) setUsang(true);
    };
    const lepas = [usePindai.subscribe(cek), useDup.subscribe(cek), useRapikan.subscribe(cek), p.ikuti?.(cek)];
    cek();
    return () => lepas.forEach((l) => l?.());
  }, [p]);
  return (
    <ConfirmDialog
      open
      onClose={tutupIni(t)}
      onConfirm={() => jalankanHapus(p)}
      title={`Hapus ${formatCount(p.jumlah)} ${p.satuan} ke Recycle Bin?`}
      summary={ringkasanHapus(p)}
      paths={p.paths}
      total={p.jumlah}
      note={p.catatan}
      alasanMati={usang ? "Daftarnya berubah sejak dialog ini dibuka. Tutup, periksa lagi, lalu hapus." : null}
      confirmLabel="Hapus ke Recycle Bin"
    >
      {p.peringatan.map((w) => (
        <p key={w} className="mt-2 flex gap-2 text-small font-semibold text-text">
          <TriangleAlert aria-hidden="true" size={16} className="mt-1 shrink-0" />
          {w}
        </p>
      ))}
    </ConfirmDialog>
  );
}

function Kepala({ judul, children }: { judul: string; children: ReactNode }) {
  return <h2 id={judul} className="text-panel font-semibold text-text">{children}</h2>;
}

/** Judul dan tombol menempel di atas dan bawah panel: ringkasan panjang menggulir di antaranya. */
const KEPALA = "sticky -top-6 -mx-6 -mt-6 bg-card px-6 pt-6 pb-1";
const KAKI = "sticky -bottom-6 -mx-6 -mb-6 flex flex-wrap justify-end gap-2 bg-card px-6 pt-2 pb-6";

function Berjalan({ judul, teks, label }: { judul: string; teks: string; label: string }) {
  return (
    <div className="flex flex-col gap-3">
      <Kepala judul={judul}>{label}…</Kepala>
      <p role="status" className="text-body text-text">{teks}</p>
      <p className="text-small text-sec">Jangan tutup Lega sampai selesai. Bila tertutup, operasi ini tercatat di Riwayat sebagai Tidak selesai.</p>
      <Meter value={null} label={label} />
    </div>
  );
}

/** Mengapa Recycle Bin menolak, per drive (R-28a, R-32). */
function sebabTolak(ditolak: Skip[], drives: DriveDto[] | null): { teks: string[]; bisaDinaikkan: boolean } {
  const roots = [...new Set(ditolak.map((s) => driveRoot(s.path)))];
  let bisaDinaikkan = false;
  const teks = roots.map((root) => {
    const d = drives?.find((x) => x.root === root);
    const v = d ? recycleView(d) : null;
    const nama = root ? `drive ${driveLetter({ root })}` : "lokasi ini";
    if (v?.jenis === "tanpa") return `${nama[0].toUpperCase()}${nama.slice(1)} tidak punya Recycle Bin, jadi Windows akan menghapusnya permanen.`;
    bisaDinaikkan = true;
    if (v?.jenis === "mati") return `Windows di ${nama} diatur menghapus langsung tanpa Recycle Bin.`;
    if (v?.jenis === "tidak_tersedia") return `Kapasitas Recycle Bin ${nama} tidak bisa dibaca, jadi Lega tidak menghapus ke sana.`;
    return `Item ini lebih besar daripada yang muat di Recycle Bin ${nama}, jadi Windows akan menghapusnya permanen.`;
  });
  return { teks, bisaDinaikkan };
}

function HasilHapus({ judul, cara, r }: { judul: string; cara: CaraHapus; r: OpReport }) {
  const drives = useApp((s) => s.drives);
  const dibukaPada = useRef(Date.now());
  const tombol = useRef<HTMLDivElement>(null);
  const berhasil = r.done.filter((d) => d.ok).length;
  const ditolak = cara === "hapus" ? r.skipped.filter((s) => s.kode === "terlalu_besar") : [];
  const lain = [
    ...r.done.filter((d) => !d.ok).map((d) => ({ path: d.from, pesan: d.error ?? "Gagal dipindahkan" })),
    ...r.skipped.filter((s) => !(cara === "hapus" && s.kode === "terlalu_besar")),
  ];
  const tujuan = cara === "hapus" ? "Recycle Bin" : "karantina";
  const sebab = sebabTolak(ditolak, drives);
  const judulTeks =
    berhasil === 0
      ? ditolak.length > 0 && lain.length === 0
        ? "Tidak bisa ke Recycle Bin"
        : "Tidak ada yang dipindahkan"
      : ditolak.length + lain.length > 0
        ? "Sebagian tidak dipindahkan"
        : `Dipindahkan ke ${tujuan}`;
  // Fokus di Tutup: karantina adalah keputusan tersendiri, bukan akibat Enter yang masih ditahan.
  useEffect(() => {
    const t = setTimeout(() => tombol.current?.querySelector("button")?.focus({ preventScroll: true }), 0);
    return () => clearTimeout(t);
  }, []);
  return (
    <div className="flex flex-col gap-3">
      <div className={KEPALA}>
        <Kepala judul={judul}>{judulTeks}</Kepala>
      </div>
      <div role="status" className="flex flex-col gap-1 text-body text-text">
        {berhasil > 0 ? (
          <p>
            <Num>{formatCount(berhasil)}</Num> item dipindahkan ke {tujuan}
            {r.bytes > 0 ? <> (<Num>{formatBytes(r.bytes)}</Num>)</> : null}
          </p>
        ) : (
          <p>Tidak ada yang dihapus.</p>
        )}
        {cara === "karantina" && berhasil > 0 ? <p>Ruang belum bertambah sampai karantina dikosongkan dari Riwayat.</p> : null}
        {ditolak.length > 0 ? <p><Num>{formatCount(ditolak.length)}</Num> item tidak dihapus karena Recycle Bin tidak bisa menampungnya</p> : null}
        {lain.length > 0 ? <p><Num>{formatCount(lain.length)}</Num> item dilewati</p> : null}
        {r.renamed.length > 0 ? <p><Num>{formatCount(r.renamed.length)}</Num> item diberi nama lain</p> : null}
      </div>
      {ditolak.length > 0 ? (
        <div className="flex flex-col gap-2 text-small text-sec">
          {sebab.teks.map((t) => <p key={t} className="text-text">{t}</p>)}
          <p>Karantina memindahkannya ke folder .lega-karantina di drive yang sama. Bisa diurungkan, dan ruang baru bertambah setelah karantina dikosongkan.</p>
          {sebab.bisaDinaikkan ? <p>Atau naikkan batasnya: klik kanan Recycle Bin di desktop, pilih Properties, lalu hapus lagi.</p> : null}
          <DaftarItem ringkas label="Ditolak Recycle Bin" items={ditolak.map((s) => ({ path: s.path }))} />
        </div>
      ) : null}
      <DaftarItem ringkas label="Dilewati" items={lain} />
      <Sesudah r={r} tutup={tutupOperasi} />
      <div ref={tombol} className={KAKI}>
        <Button keycap="Esc" onClick={tutupOperasi}>Tutup</Button>
        {berhasil > 0 ? <Button icon={Undo2} onClick={() => void urungkan(r.op_id)}>Urungkan</Button> : null}
        {ditolak.length > 0 ? (
          <Button
            kind="primary"
            onClick={(e) => {
              if (e.detail > 1 || (e.detail === 1 && Date.now() - dibukaPada.current < JEDA_KLIK_MS)) return;
              karantinakan(ditolak.map((s) => s.path));
            }}
          >
            Pindahkan {formatCount(ditolak.length)} item ke karantina
          </Button>
        ) : null}
      </div>
    </div>
  );
}

function HasilUrung({ r, judul }: { r: OpReport; judul: string }) {
  const kembali = r.done.filter((d) => d.ok).length;
  const gagal = [...r.done.filter((d) => !d.ok).map((d) => ({ path: d.from, pesan: d.error ?? "Gagal dikembalikan" })), ...r.skipped];
  return (
    <div className="flex flex-col gap-3">
      <div className={KEPALA}>
        <Kepala judul={judul}>Urungkan selesai</Kepala>
      </div>
      <div role="status" className="text-body text-text">
        <p><Num>{formatCount(kembali)}</Num> item dikembalikan</p>
        {gagal.length > 0 ? <p><Num>{formatCount(gagal.length)}</Num> item tidak bisa dikembalikan. Lihat Riwayat.</p> : null}
        {r.renamed.length > 0 ? <p><Num>{formatCount(r.renamed.length)}</Num> item kembali dengan nama lain karena nama lamanya sudah terisi</p> : null}
      </div>
      <DaftarItem ringkas label="Tidak dikembalikan" items={gagal} />
      <DaftarItem ringkas label="Kembali dengan nama lain" items={r.renamed.map((n) => ({ path: n.pulih, pesan: `Semula ${n.asal}` }))} />
      <Sesudah r={r} tutup={tutupOperasi} />
      <div className={KAKI}>
        <Button kind="primary" onClick={tutupOperasi}>Selesai</Button>
      </div>
    </div>
  );
}

function KonfirmasiUrung({ t, b }: { t: TampilOperasi; b: HistoryRow }) {
  return (
    <ConfirmDialog
      open
      tone="primary"
      icon={Undo2}
      onClose={tutupIni(t)}
      onConfirm={() => {
        if (useAksi.getState().tampil === t) void urungkan(b.id);
      }}
      title={`Urungkan ${NAMA_URUNG[b.jenis]}?`}
      summary={`${formatCount(b.item_total)} item (${bytesOrNA(b.size === 0 ? null : b.size)}), ${formatWaktu(b.time)}, dikembalikan ke tempat asalnya.`}
      paths={b.sampel.map((i) => i.from)}
      total={b.item_total}
      confirmLabel="Urungkan"
    />
  );
}

function KosongkanBin({ t, root }: { t: TampilOperasi; root: string }) {
  const d = useApp((s) => s.drives?.find((x) => x.root === root));
  const v = d ? recycleView(d) : null;
  // Sesudah dikosongkan ukurannya nol: dialog yang sedang bekerja tidak boleh berganti angka.
  const awal = useRef(v?.jenis === "ada" ? v : null);
  const huruf = driveLetter({ root });
  if (!awal.current) return null;
  return (
    <ConfirmDialog
      open
      onClose={tutupIni(t)}
      onConfirm={() => kosongkanBin(root)}
      title={`Kosongkan Recycle Bin drive ${huruf}?`}
      permanent={{ scope: `Recycle Bin drive ${huruf}`, size: awal.current.bytes, count: awal.current.items, extra: "Item yang dihapus di luar Lega ikut terhapus." }}
      confirmLabel="Kosongkan Recycle Bin"
    />
  );
}

function KosongkanKarantina({ t, b }: { t: TampilOperasi; b: HistoryRow }) {
  return (
    <ConfirmDialog
      open
      onClose={tutupIni(t)}
      onConfirm={() => kosongkanKarantina(b.id)}
      title="Kosongkan karantina?"
      permanent={{ scope: "karantina ini", size: b.size === 0 ? null : b.size, count: b.item_ok }}
      paths={b.sampel.map((i) => i.from)}
      total={b.item_ok}
      confirmLabel="Kosongkan karantina"
    />
  );
}

export function DialogOperasi() {
  const t = useAksi((s) => s.tampil);
  const sibuk = useAksi((s) => s.sibuk);
  const judul = useId();
  const pernah = useRef(false);
  const buka = t !== null;
  useShortcut("ctrl+z", () => void mintaUrungTerakhir(), { enabled: sibuk === null });
  // Pembukanya (toast atau tombol bilah) sering sudah hilang atau mati: fokus jangan jatuh ke body.
  useEffect(() => {
    if (buka) {
      pernah.current = true;
      return;
    }
    if (!pernah.current) return;
    const tunda = setTimeout(() => {
      if (document.activeElement !== document.body) return;
      const sasaran = document.querySelector<HTMLElement>('input[type="search"]') ?? document.querySelector<HTMLElement>('main [role="grid"], main [role="list"]');
      sasaran?.focus();
    }, 0);
    return () => clearTimeout(tunda);
  }, [buka]);

  if (!t) return null;
  if (t.jenis === "konfirmasi_hapus") return <KonfirmasiHapus t={t} p={t.p} />;
  if (t.jenis === "konfirmasi_urung") return <KonfirmasiUrung t={t} b={t.baris} />;
  if (t.jenis === "kosongkan_bin") return <KosongkanBin t={t} root={t.root} />;
  if (t.jenis === "kosongkan_karantina") return <KosongkanKarantina t={t} b={t.baris} />;
  const jalan = t.jenis === "menjalankan" || t.jenis === "mengurungkan";
  return (
    <Dialog open labelledBy={judul} dismissible={!jalan} onClose={tutupOperasi}>
      {t.jenis === "menjalankan" ? (
        t.cara === "hapus" ? (
          <Berjalan judul={judul} label="Menghapus" teks="Memindahkan item ke Recycle Bin." />
        ) : (
          <Berjalan judul={judul} label="Memindahkan ke karantina" teks="Memindahkan item ke folder karantina." />
        )
      ) : t.jenis === "mengurungkan" ? (
        <Berjalan judul={judul} label="Mengurungkan" teks="Mengembalikan item ke tempat asalnya." />
      ) : t.jenis === "hasil_urung" ? (
        <HasilUrung r={t.laporan} judul={judul} />
      ) : t.jenis === "hasil_hapus" ? (
        <HasilHapus key={t.laporan.op_id} judul={judul} cara={t.cara} r={t.laporan} />
      ) : (
        <div className="flex flex-col gap-3">
          <Kepala judul={judul}>{t.judul}</Kepala>
          <p role="alert" className="flex gap-2 text-body text-text">
            <Trash2 aria-hidden="true" size={16} className="mt-1 shrink-0 text-sec" />
            {t.pesan}
          </p>
          <div className="flex justify-end">
            <Button kind="primary" onClick={tutupOperasi}>Tutup</Button>
          </div>
        </div>
      )}
    </Dialog>
  );
}
