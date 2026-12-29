/** Dialog operasi global: tampil di layar mana pun, jadi masalah sebuah operasi tidak bisa terlewat. */
import { useEffect, useId, useRef, useState, type ReactNode } from "react";
import { Trash2, TriangleAlert, Undo2 } from "lucide-react";
import {
  bukaLagi, jalankanHapus, karantinakan, kosongkanBin, kosongkanKarantina, mintaUrungTerakhir, tutupOperasi, urungkan, useAksi,
  type CaraHapus, type PermintaanHapus, type TampilOperasi,
} from "../lib/actions";
import { api, toAppError } from "../lib/api";
import { driveLetter, recycleView } from "../lib/drive";
import { useDup } from "../lib/dupes";
import { formatBytes, formatCount, formatWaktu, NA } from "../lib/format";
import { driveRoot } from "../lib/path";
import { useRapikan } from "../lib/rapikan";
import { NAMA_URUNG } from "../lib/riwayat";
import { usePindai } from "../lib/scan";
import { useShortcut } from "../lib/shortcuts";
import { useApp } from "../lib/store";
import type { DriveDto, HistoryRow, IsiOperasi, OpReport, Skip } from "../lib/types";
import { Button } from "./Button";
import { PathText } from "./PathText";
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
      note={p.perintah.jenis === "duplikat" ? p.catatan : undefined}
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

function HasilHapus({ judul, cara, r, tidakLengkap }: { judul: string; cara: CaraHapus; r: OpReport; tidakLengkap: boolean }) {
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
        ? `Sebagian item tidak ${cara === "hapus" ? "dihapus" : "dipindahkan"}`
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
            {r.bytes > 0 ? <> ({tidakLengkap && cara === "hapus" ? "minimal " : ""}<Num>{formatBytes(r.bytes)}</Num>)</> : null}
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

let tokenIsi = 0;

/** Isi sebuah entri menurut backend saat ini: sumber angka dialog urungkan dan kosongkan karantina. */
function useIsi(opId: number) {
  const [isi, setIsi] = useState<IsiOperasi | null>(null);
  const [galat, setGalat] = useState<string | null>(null);
  useEffect(() => {
    let lepas = false;
    let tuntas = false;
    const token = ++tokenIsi;
    api.operationContents({ op_id: opId, token }).then(
      (x) => void ((tuntas = true), lepas || setIsi(x)),
      (e) => void ((tuntas = true), lepas || setGalat(`Isi operasi ini tidak terbaca. ${toAppError(e).pesan}`)),
    );
    return () => {
      lepas = true;
      // Folder karantina yang besar lama ditelusuri: dialog yang ditutup menghentikannya.
      if (!tuntas) api.cancelOperationContents({ token }).catch(() => {});
    };
  }, [opId]);
  return { isi, galat };
}

function KonfirmasiUrung({ t, b }: { t: TampilOperasi; b: HistoryRow }) {
  const { isi, galat } = useIsi(b.id);
  // Operasi Recycle Bin yang terputus tidak punya catatan per item: jumlahnya batas atas.
  const batas = b.status === "tidak_selesai" && b.jenis !== "karantina" ? "Paling banyak " : "";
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
      summary={isi ? `${batas}${formatCount(isi.jumlah)} item (${isi.tak_terbaca.length > 0 ? "minimal " : ""}${formatBytes(isi.bytes)}), ${formatWaktu(b.time)}, dikembalikan ke tempat asalnya.` : galat ? undefined : "Menghitung isi operasi ini…"}
      paths={isi?.sampel.map((i) => i.from)}
      total={isi?.jumlah}
      belumSiap={!isi}
      alasanMati={galat}
      onBukaLagi={() => void bukaLagi(t)}
      confirmLabel="Urungkan"
    />
  );
}

type Bin = { volume: string | null; bytes: number | null; items: number | null };

/** Keadaan bin yang bisa dikosongkan sekarang, atau null. Ukuran dan jumlah null = tidak terbaca. */
function binSekarang(d: DriveDto | undefined): Bin | null {
  const v = d ? recycleView(d) : null;
  if (!d || (v?.jenis !== "ada" && v?.jenis !== "tidak_tersedia")) return null;
  return v.jenis === "ada" ? { volume: d.volume, bytes: v.bytes, items: v.items } : { volume: d.volume, bytes: null, items: null };
}

/** Mengapa dialog yang menyebut `awal` tidak lagi benar; null = masih persis sama. */
function sebabBeda(awal: Bin, root: string): string | null {
  const d = useApp.getState().drives?.find((x) => x.root === root);
  const huruf = driveLetter({ root });
  if (!d) return `Drive ${huruf} sudah tidak terpasang.`;
  if (d.status !== "siap") return `Drive ${huruf} sedang tidak bisa dibaca.`;
  if (d.volume !== awal.volume) return `Drive ${huruf} sekarang berisi media lain.`;
  const kini = binSekarang(d);
  if (!kini) return `Recycle Bin drive ${huruf} sekarang tidak dipakai.`;
  return kini.bytes === awal.bytes && kini.items === awal.items ? null : `Isi Recycle Bin drive ${huruf} berubah sejak dialog ini dibuka.`;
}

function KosongkanBin({ t, root }: { t: TampilOperasi; root: string }) {
  // Dibekukan saat dibuka: dialog tidak pernah berganti angka, ia menjadi usang.
  const [awal] = useState(() => binSekarang(useApp.getState().drives?.find((x) => x.root === root)));
  const [usang, setUsang] = useState<string | null>(null);
  const huruf = driveLetter({ root });
  useEffect(() => {
    if (!awal) {
      tutupIni(t)();
      return;
    }
    const cek = () => {
      // Sesudah dikosongkan angkanya memang berubah.
      if (useAksi.getState().sibuk !== null) return;
      const sebab = sebabBeda(awal, root);
      if (sebab) setUsang((lama) => lama ?? sebab);
    };
    cek();
    return useApp.subscribe(cek);
  }, [awal, root, t]);
  if (!awal) return null;
  return (
    <ConfirmDialog
      open
      onClose={tutupIni(t)}
      onConfirm={async () => {
        await useApp.getState().refreshDrives(root);
        const sebab = sebabBeda(awal, root);
        if (sebab) {
          setUsang(sebab);
          throw { kode: "isi_berubah", pesan: sebab };
        }
        try {
          await kosongkanBin(root, awal);
        } catch (e) {
          const galat = toAppError(e);
          if (galat.kode === "isi_berubah") setUsang(galat.pesan);
          throw e;
        }
      }}
      title={`Kosongkan Recycle Bin drive ${huruf}?`}
      permanent={{ scope: `Recycle Bin drive ${huruf}`, size: awal.bytes, count: awal.items, extra: awal.bytes === null || awal.items === null
          ? "Item yang dihapus di luar Lega ikut terhapus. Karena angkanya tidak terbaca, Lega tidak bisa memeriksa apakah isinya berubah selagi dialog ini terbuka."
          : "Item yang dihapus di luar Lega ikut terhapus." }}
      alasanMati={usang}
      onBukaLagi={() => void bukaLagi(t)}
      confirmLabel="Kosongkan Recycle Bin"
    />
  );
}

const MAKS_TAK_TERBACA = 3;

/** Apa yang tidak sama lagi dengan yang dipindahkan, supaya bisa dilihat dulu sebelum dihapus selamanya (R-31). */
function PerubahanKarantina({ isi }: { isi: IsiOperasi }) {
  const beda = [
    isi.ditambah > 0 ? `${formatCount(isi.ditambah)} file ditambahkan atau diganti` : null,
    isi.hilang > 0 ? `${formatCount(isi.hilang)} file sudah tidak ada` : null,
  ].filter(Boolean);
  const kalimat = beda.length > 0 ? `Isi karantina berubah sejak dipindahkan: ${beda.join(", ")}.` : isi.ukuran_beda ? "Ukuran isi karantina berbeda dari catatan saat dipindahkan." : null;
  const tak = isi.tak_terbaca;
  if (!kalimat && tak.length === 0) return null;
  return (
    <div className="mt-4 flex flex-col items-start gap-2 text-small text-text">
      {kalimat ? (
        <p className="flex items-center gap-2 font-medium">
          <TriangleAlert aria-hidden="true" size={16} className="shrink-0" />
          {kalimat}
        </p>
      ) : null}
      {isi.ditambah > 0 && isi.ubah_di ? (
        <Button size="sm" onClick={() => void api.revealPath({ path: isi.ubah_di! }).catch((e) => useApp.getState().pushToast({ tone: "error", message: toAppError(e).pesan }))}>Buka di Explorer</Button>
      ) : null}
      {tak.length > 0 ? (
        <div>
          <p>Tidak bisa dibaca, jadi tidak dihitung dan tidak akan dihapus:</p>
          {tak.slice(0, MAKS_TAK_TERBACA).map((p) => (
            <p key={p}><PathText path={p} max={56} /></p>
          ))}
          {tak.length > MAKS_TAK_TERBACA ? <p>dan {formatCount(tak.length - MAKS_TAK_TERBACA)} lainnya</p> : null}
        </div>
      ) : null}
    </div>
  );
}

function KosongkanKarantina({ t, b }: { t: TampilOperasi; b: HistoryRow }) {
  const { isi, galat } = useIsi(b.id);
  const [usang, setUsang] = useState<string | null>(null);
  return (
    <ConfirmDialog
      open
      onClose={tutupIni(t)}
      onConfirm={async () => {
        if (!isi) return;
        try {
          await kosongkanKarantina(b.id, isi.sidik);
        } catch (e) {
          const err = toAppError(e);
          // Sesudah gagal sebagian, angka di dialog ini tidak lagi benar.
          if (err.kode === "isi_berubah") setUsang(err.pesan);
          else if (err.kode === "sebagian_gagal") setUsang(`${err.pesan}. Sebagian sudah terhapus.`);
          throw e;
        }
      }}
      title="Kosongkan karantina?"
      permanent={isi ? {
        scope: "karantina ini",
        // Bagian tak terbaca tidak pernah dihitung nol: ukurannya "minimal", atau "Tidak tersedia" bila tidak ada yang terbaca.
        size: isi.tak_terbaca.length > 0 && isi.bytes === 0 ? null : isi.bytes,
        minimal: isi.tak_terbaca.length > 0,
        count: isi.jumlah,
        extra: isi.berkas !== isi.jumlah ? `Ada ${formatCount(isi.berkas)} file di dalamnya.` : undefined,
      } : undefined}
      summary={isi || galat ? undefined : "Menghitung isi karantina…"}
      paths={isi?.sampel.map((i) => i.from)}
      total={isi?.jumlah}
      belumSiap={!isi}
      alasanMati={usang ?? galat}
      onBukaLagi={() => void bukaLagi(t)}
      confirmLabel="Kosongkan karantina"
    >
      {isi ? <PerubahanKarantina isi={isi} /> : null}
    </ConfirmDialog>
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
      // Daftarnya dulu: di Rapikan, mengetik lagi di kolom cari bukan langkah berikutnya sesudah menghapus.
      const sasaran = document.querySelector<HTMLElement>('main [role="grid"], main [role="list"][aria-label]') ?? document.querySelector<HTMLElement>('input[type="search"]');
      sasaran?.focus();
    }, 0);
    return () => clearTimeout(tunda);
  }, [buka]);

  if (!t) return null;
  if (t.jenis === "konfirmasi_hapus") return <KonfirmasiHapus t={t} p={t.p} />;
  if (t.jenis === "konfirmasi_urung") return <KonfirmasiUrung key={t.ke ?? 0} t={t} b={t.baris} />;
  if (t.jenis === "kosongkan_bin") return <KosongkanBin key={t.ke ?? 0} t={t} root={t.root} />;
  if (t.jenis === "kosongkan_karantina") return <KosongkanKarantina key={t.ke ?? 0} t={t} b={t.baris} />;
  const jalan = t.jenis === "menjalankan" || t.jenis === "mengurungkan";
  return (
    <Dialog open labelledBy={judul} dismissible={!jalan} onClose={tutupOperasi} lebar={t.jenis === "hasil_hapus"}>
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
        <HasilHapus key={t.laporan.op_id} judul={judul} cara={t.cara} r={t.laporan} tidakLengkap={t.tidakLengkap} />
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
