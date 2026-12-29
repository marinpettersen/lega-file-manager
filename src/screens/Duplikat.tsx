import { useCallback, useEffect, useMemo, useRef, useState, type FocusEvent, type KeyboardEvent, type ReactNode, type RefObject } from "react";
import { Columns2, Copy, ExternalLink, File, FileArchive, FileSpreadsheet, FileText, FileType, FolderOpen, HardDrive, Image, Music, Pause, Play, Search, Video } from "lucide-react";
import { Button } from "../components/Button";
import { Checkbox } from "../components/Checkbox";
import { ConfirmDialog } from "../components/ConfirmDialog";
import { Meter } from "../components/Meter";
import { Num } from "../components/Num";
import { Preview } from "../components/Preview";
import { BottomBar } from "../components/Shell";
import { Spinner } from "../components/Spinner";
import { TeksPath } from "../components/TeksPath";
import { ColumnHeader, GridCell, VirtualList } from "../components/VirtualList";
import { api, toAppError } from "../lib/api";
import { cx } from "../lib/cx";
import { simpanan, useDup, usePilihanHapus, AMBANG_BAWAAN, type AturanSimpan, pilihanHapus } from "../lib/dupes";
import { formatBytes, formatCount, formatExif } from "../lib/format";
import { ROW_TWO_LINES } from "../lib/layout";
import { namaDanFolder } from "../lib/path";
import { usePindai } from "../lib/scan";
import { useApp, useSelectedDrive } from "../lib/store";
import { mintaHapus } from "../lib/actions";
import { useShortcut } from "../lib/shortcuts";
import { TombolHapus } from "../components/TombolHapus";
import type { DupFile, DupGroup, Exif, PreviewResult } from "../lib/types";
import { Bandingkan, DaftarSalinan, isFoto, kalimatTanda } from "./DupSalinan";
import { NamaTengah } from "./umum";

const KOLOM = "24px minmax(0,1fr) 64px";
const ATURAN: { nilai: AturanSimpan; nama: string }[] = [
  { nilai: "terlama", nama: "Terlama" },
  { nilai: "terbaru", nama: "Terbaru" },
  { nilai: "path_terpendek", nama: "Path terpendek" },
];
const namaGrup = (g: DupGroup) => namaDanFolder(g.files[0].path).nama;

/** Ikon daftar menurut ekstensi. */
const JENIS = [
  { jenis: "gambar", ikon: Image, pola: /\.(jpe?g|png|webp|gif|bmp|heic|heif|tiff?)$/i },
  { jenis: "video", ikon: Video, pola: /\.(mp4|mkv|avi|mov|webm|wmv)$/i },
  { jenis: "audio", ikon: Music, pola: /\.(mp3|wav|flac|m4a|ogg|aac)$/i },
  { jenis: "arsip", ikon: FileArchive, pola: /\.(zip|rar|7z|tar|gz|tgz)$/i },
  { jenis: "dokumen", ikon: FileText, pola: /\.(pdf|docx?|odt|rtf|pptx?)$/i },
  { jenis: "lembar", ikon: FileSpreadsheet, pola: /\.(xlsx?|ods|csv)$/i },
  { jenis: "teks", ikon: FileType, pola: /\.(txt|md|log|json|xml|ya?ml)$/i },
];
const jenisFile = (nama: string) => JENIS.find((j) => j.pola.test(nama)) ?? { jenis: "lainnya", ikon: File };

/** File yang bisa menjalankan kode ditanyakan dulu (R-38). */
interface Tanya {
  path: string;
  pesan: string;
}

const toastGalat = (e: unknown) => useApp.getState().pushToast({ tone: "error", message: toAppError(e).pesan });

/** Layar Duplikat (R-13 sampai R-18, R-36 sampai R-38). Penghapusan datang di Tugas 18. */
export function Duplikat() {
  const scans = usePindai((s) => s.scans);
  const galatDaftar = usePindai((s) => s.galatDaftar);
  const { drive } = useSelectedDrive();
  const fasa = useDup((s) => s.fasa);
  const grup = useDup((s) => s.grup);
  const pesan = useDup((s) => s.pesan);
  const menyelaraskan = useDup((s) => s.menyelaraskan);
  const jumlahTandai = useDup((s) => s.tandai.size);
  /** Aksi yang membuang tandaan, menunggu konfirmasi. Terikat ke keadaan saat ditanyakan. */
  const [buang, setBuang] = useState<"batal" | "ulang" | null>(null);
  const [gulir, setGulir] = useState(0);
  const daftar = useRef<HTMLDivElement>(null);
  // Pertanyaan yang alasannya sudah hilang dilupakan, supaya tidak muncul lagi sendiri.
  if (buang !== null && !(jumlahTandai > 0 && fasa === (buang === "batal" ? "berjalan" : "selesai"))) setBuang(null);
  // Permintaan gulir berlaku sekali; urutan ulang sesudahnya tidak menarik daftar lagi.
  useEffect(() => {
    if (gulir) setGulir(0);
  }, [gulir]);

  const ada = (scans?.length ?? 0) > 0;
  const usang = scans?.filter((s) => s.perlu_pindai_ulang) ?? [];
  const total = useMemo(() => [...grup.values()].reduce((n, g) => n + g.savings, 0), [grup]);

  const cari = () => useDup.getState().mulai();
  const cariLagi = () => (jumlahTandai > 0 ? setBuang("ulang") : cari());
  const tombolLagi = (
    <Button kind="primary" icon={Search} className="mt-2" onClick={cariLagi}>Cari lagi</Button>
  );

  if (scans === null && galatDaftar) {
    return (
      <Tengah judul="Hasil pindaian tidak bisa dibaca">
        <p role="alert" className="text-body text-sec">{galatDaftar.pesan}</p>
        <Button onClick={() => void usePindai.getState().muat()}>Coba lagi</Button>
      </Tengah>
    );
  }
  if (scans === null) return <p className="text-body text-sec">Memuat…</p>;

  const daftarAda = (fasa === "berjalan" || fasa === "selesai") && grup.size > 0;
  if (!ada && !daftarAda && fasa !== "berjalan") {
    return (
      <Tengah judul="Belum ada hasil pindaian" ikon={HardDrive}>
        <p className="max-w-[360px] text-body text-sec">Duplikat dicari di hasil pindaian. Pindai drive atau folder dulu.</p>
        {drive?.status === "siap" ? (
          <Button kind="primary" icon={Play} className="mt-2" onClick={() => useApp.getState().requestScan(drive.root)}>Pindai {drive.root.slice(0, 2)}</Button>
        ) : null}
      </Tengah>
    );
  }

  const dicari = scans.filter((s) => s.terluar).map((s) => s.root);
  const pindaiUlang = usang.map((s) => (
    <div key={s.root} className="flex shrink-0 items-center gap-3 rounded-card border border-line bg-raised px-4 py-2">
      <p className="min-w-0 flex-1 text-small text-text">
        Hasil pindaian {s.root} mungkin usang. Pindai ulang, lalu cari duplikat lagi. Sampai itu, tidak ada yang bisa dihapus dari daftar ini.
      </p>
      <Button size="sm" onClick={() => useApp.getState().requestScan(s.root)}>Pindai ulang</Button>
    </div>
  ));

  let isi: ReactNode;
  if (fasa === "awal") {
    isi = (
      <Tengah judul="Cari file dengan isi yang sama" ikon={Copy}>
        <p className="max-w-[480px] text-body text-sec">
          Lega membandingkan isi file berukuran <Num>{formatBytes(AMBANG_BAWAAN)}</Num> ke atas di hasil pindaian {dicari.join(", ")}.
          Area terlindungi dan hardlink dilewati. Mencari tidak mengubah file apa pun.
        </p>
        <Button kind="primary" icon={Search} className="mt-2" onClick={cari}>Cari duplikat</Button>
      </Tengah>
    );
  } else if (fasa === "dibatalkan") {
    isi = (
      <Tengah judul="Pencarian dibatalkan">
        <p className="max-w-[360px] text-body text-sec">Grup yang sempat ditemukan dibuang. Pencarian berikutnya mulai dari awal.</p>
        {tombolLagi}
      </Tengah>
    );
  } else if (fasa === "basi") {
    isi = (
      <Tengah judul="Hasil duplikat sudah usang">
        <p className="max-w-[360px] text-body text-sec">{pesan} Grup dan tandaan sebelumnya dibuang. Cari lagi dengan hasil pindaian terbaru.</p>
        {tombolLagi}
      </Tengah>
    );
  } else if (fasa === "gagal") {
    isi = (
      <Tengah judul="Pencarian duplikat gagal">
        <p role="alert" className="max-w-[360px] text-body text-sec">{pesan}</p>
        {tombolLagi}
      </Tengah>
    );
  } else if (fasa === "selesai" && grup.size === 0) {
    isi = menyelaraskan ? (
      <p className="text-body text-sec" role="status">Memuat daftar grup…</p>
    ) : (
      <>
        <GalatSelaras />
        <Tengah judul="Tidak ada duplikat">
          <p className="max-w-[360px] text-body text-sec">
            Tidak ada file <Num>{formatBytes(AMBANG_BAWAAN)}</Num> ke atas yang isinya sama. Pindai folder lain untuk mencari di tempat lain.
          </p>
          <Dilewati />
          {tombolLagi}
        </Tengah>
      </>
    );
  } else {
    isi = (
      <>
        {/* Tingginya tetap di semua keadaan: daftar tidak boleh bergeser di bawah penunjuk. Pemberitahuan ada di bawah daftar. */}
        <div data-testid="kepala-hasil" className="flex h-20 shrink-0 flex-col justify-center gap-1 overflow-hidden rounded-card border border-line bg-card px-4 pendek:h-16">
          {fasa === "berjalan" ? (
            <Progres total={total} jumlah={grup.size} onBatal={() => (jumlahTandai > 0 ? setBuang("batal") : useDup.getState().batal())} />
          ) : (
            <>
              <div className="flex items-center gap-3">
                <p data-testid="ringkasan-grup" className="mr-auto min-w-0 truncate text-body text-text">
                  <Num>{formatCount(grup.size)}</Num> grup · bisa dihemat <Num>{formatBytes(total)}</Num>
                </p>
                <Button size="sm" icon={Search} onClick={cariLagi}>Cari lagi</Button>
              </div>
              <Dilewati />
            </>
          )}
        </div>
        {grup.size > 0 ? (
          <Hasil daftar={daftar} gulir={gulir} />
        ) : (
          <p className="text-body text-sec">Grup yang isinya sudah pasti sama akan muncul di sini selagi pencarian berjalan.</p>
        )}
        <GalatSelaras />
        <Dilepas />
      </>
    );
  }

  return (
    <section className="flex h-full flex-col gap-3" aria-labelledby="judul-layar">
      <div className="flex shrink-0 flex-wrap items-center gap-3">
        <div className="mr-auto">
          <h1 id="judul-layar" className="text-panel font-semibold text-text">Duplikat</h1>
          <p className="text-small text-sec pendek:hidden">Isi identik menurut hash blake3. Tandai grup, lalu pilih satu salinan yang disimpan.</p>
        </div>
      </div>
      {isi}
      {daftarAda ? pindaiUlang : null}
      {daftarAda && galatDaftar ? (
        <p className="shrink-0 text-small text-text">
          <span role="alert">Daftar hasil pindaian gagal dibaca, jadi belum ada yang bisa dihapus. {galatDaftar.pesan} </span>
          <Button size="sm" onClick={() => void usePindai.getState().muat()}>Coba lagi</Button>
        </p>
      ) : null}
      <Bilah
        onLewati={() => {
          setGulir((n) => n + 1);
          // Fokus pindah ke daftar: pembaca layar membacakan grup yang baru dibuka.
          daftar.current?.querySelector<HTMLElement>('[role="grid"]')?.focus();
        }}
      />
      <ConfirmDialog
        // Keadaan yang berubah selagi dialog terbuka (mis. pencarian selesai) membatalkan pertanyaannya.
        open={buang === "batal" ? fasa === "berjalan" : buang === "ulang" && fasa === "selesai"}
        onClose={() => setBuang(null)}
        onConfirm={() => (buang === "batal" ? useDup.getState().batal() : cari())}
        tone="primary"
        icon={Search}
        title={buang === "batal" ? "Batalkan pencarian?" : "Cari lagi dari awal?"}
        summary={`${formatCount(jumlahTandai)} tandaan dan semua grup yang sudah ditemukan akan dibuang.`}
        confirmLabel={buang === "batal" ? "Buang dan batalkan" : "Buang dan cari lagi"}
        cancelLabel={buang === "batal" ? "Lanjut mencari" : "Batal"}
      />
    </section>
  );
}

function Tengah({ judul, ikon: Ikon, children }: { judul: string; ikon?: typeof Copy; children: ReactNode }) {
  return (
    <div className="flex min-h-0 flex-1 flex-col items-center justify-center gap-2 text-center">
      {Ikon ? <Ikon aria-hidden="true" size={32} className="text-sec" /> : null}
      <h2 className="text-panel font-semibold text-text">{judul}</h2>
      {children}
    </div>
  );
}

/** Jumlah file yang tidak terbaca. Angka akhirnya hanya pasti bila progres terakhir sampai; selain itu tidak ditulis 0. */
function Dilewati() {
  const fasa = useDup((s) => s.fasa);
  const progres = useDup((s) => s.progres);
  const akhir = useDup((s) => s.dilewati);
  const pasti = akhir !== null || (progres !== null && progres.fraction >= 1);
  const n = akhir ?? progres?.skipped ?? 0;
  let teks: string | null = null;
  if (pasti) teks = n > 0 ? `${formatCount(n)} file tidak bisa dibaca dan dilewati` : null;
  else if (n > 0) teks = `Sedikitnya ${formatCount(n)} file tidak bisa dibaca dan dilewati`;
  else if (fasa === "selesai") teks = "File yang tidak bisa dibaca: Tidak tersedia";
  return teks ? <p data-testid="dilewati" title={teks} className="min-w-0 truncate text-small text-sec">{teks}</p> : null;
}

function Progres({ total, jumlah, onBatal }: { total: number; jumlah: number; onBatal: () => void }) {
  const jeda = useDup((s) => s.jeda);
  const p = useDup((s) => s.progres);
  return (
    <>
      <div className="flex items-center gap-3">
        {jeda ? <Pause aria-hidden="true" size={16} className="shrink-0 text-sec" /> : <Spinner />}
        <p role="status" className="mr-auto min-w-0 truncate text-body font-medium text-text">{jeda ? "Dijeda" : p || jumlah > 0 ? "Membandingkan isi file" : "Menyiapkan daftar kandidat"}</p>
        {p ? <Num className="text-small text-sec">{`${formatCount(p.files_done)} / ${formatCount(p.files_total)}`}</Num> : null}
        <Button size="sm" icon={jeda ? Play : Pause} onClick={() => useDup.getState().jedaLanjut(!jeda)}>{jeda ? "Lanjutkan" : "Jeda"}</Button>
        <Button size="sm" onClick={onBatal}>Batalkan</Button>
      </div>
      <div className="flex items-center gap-3">
        <div className="min-w-24 flex-1">
          <Meter value={p ? p.fraction : null} label="Progres pencarian duplikat" />
        </div>
        <Num className="w-10 shrink-0 text-right text-small text-sec">{p ? `${Math.floor(p.fraction * 100 + 1e-6)}%` : ""}</Num>
        <p data-testid="ringkasan-grup" className="shrink-0 text-small text-sec">
          <Num>{formatCount(jumlah)}</Num> grup · bisa dihemat <Num>{formatBytes(total)}</Num>
        </p>
        <Dilewati />
      </div>
    </>
  );
}

function GalatSelaras() {
  const galat = useDup((s) => s.galatSelaras);
  return galat ? (
    <p role="alert" className="shrink-0 text-small text-text">
      Daftar grup gagal dibaca ulang, jadi belum ada yang bisa dihapus. {galat}{" "}
      <Button size="sm" onClick={() => void useDup.getState().selaraskan()}>Coba lagi</Button>
    </p>
  ) : null;
}

function Dilepas() {
  const n = useDup((s) => s.dilepas);
  return n > 0 ? (
    <p role="status" className="shrink-0 text-small text-text">
      <Num>{formatCount(n)}</Num> grup dilepas tandanya karena salinan yang dipilih untuk disimpan sudah tidak ada. Pilih lagi bila masih perlu.
    </p>
  ) : null;
}

/** Hapus salinan yang ditandai: hanya lewat `pilihanHapus`, dibekukan saat dialog dibuka (R-17, R-28). */
function hapusDuplikat(): void {
  const v = pilihanHapus();
  if (!v) return;
  const sidik = JSON.stringify(v);
  const revisi = usePindai.getState().revisi;
  const terlindungi = new Set(v.pilihan.flatMap((p) => useDup.getState().grup.get(p.group)?.files.filter((f) => f.protected && f.path !== p.keep).map((f) => f.path) ?? []));
  mintaHapus({
    perintah: { jenis: "duplikat", pilihan: v.pilihan },
    jumlah: v.berkas,
    satuan: "file",
    berkas: v.berkas,
    bytes: v.bytes,
    tidakLengkap: false,
    paths: v.paths,
    peringatan: terlindungi.size > 0 ? [`${formatCount(terlindungi.size)} file yang ditandai ada di area terlindungi, jadi Lega akan menolak seluruh penghapusan ini. Lepas tanda grupnya dulu.`] : [],
    catatan: "Satu salinan di setiap grup tetap disimpan.",
    masihSama: () => usePindai.getState().revisi === revisi && JSON.stringify(pilihanHapus()) === sidik,
  });
}

function Bilah({ onLewati }: { onLewati: () => void }) {
  const nilai = usePilihanHapus();
  useShortcut("Delete", hapusDuplikat);
  const tandai = useDup((s) => s.tandai.size);
  const grup = useDup((s) => s.grup);
  const fasa = useDup((s) => s.fasa);
  const menyelaraskan = useDup((s) => s.menyelaraskan);
  const buka = useDup((s) => s.buka);
  const urutan = useDup((s) => s.urutan);
  const [akhir, setAkhir] = useState<string | null>(null);
  if ((fasa !== "berjalan" && fasa !== "selesai") || grup.size === 0) return null;
  return (
    <BottomBar
      left={
        <p role="status" className="truncate">
          {nilai ? (
            <>
              <span className="font-semibold"><Num>{formatCount(nilai.berkas)}</Num> file ditandai</span>{" "}
              <Num className="text-small text-sec">{formatBytes(nilai.bytes)}</Num>
              <span className="text-small text-sec"> dari {formatCount(nilai.pilihan.length)} grup</span>
            </>
          ) : tandai === 0 ? (
            "Belum ada grup yang ditandai"
          ) : (
            <>
              <Num>{formatCount(tandai)}</Num> grup ditandai.{" "}
              <span className="text-small text-sec">{menyelaraskan ? "Memeriksa ulang daftar…" : "Jumlahnya ditahan sampai daftar pasti."}</span>
            </>
          )}
          {akhir !== null && akhir === buka ? <span className="ml-3 text-small text-sec">Ini grup terakhir.</span> : null}
        </p>
      }
      right={
        <>
          {buka !== null ? (
            <Button
              onClick={() => {
                setAkhir(urutan.indexOf(buka) === urutan.length - 1 ? buka : null);
                useDup.getState().lewati();
                onLewati();
              }}
            >
              Lewati grup
            </Button>
          ) : null}
          <TombolHapus
            alasan={nilai ? null : tandai === 0 ? "Tandai grup dulu" : "Tunggu sampai daftar pasti"}
            onHapus={hapusDuplikat}
          />
        </>
      }
    />
  );
}

/** Daftar grup di kiri dan panel salinan di kanan. */
function Hasil({ daftar, gulir }: { daftar: RefObject<HTMLDivElement | null>; gulir: number }) {
  const grup = useDup((s) => s.grup);
  const urutan = useDup((s) => s.urutan);
  const buka = useDup((s) => s.buka);
  const tandai = useDup((s) => s.tandai);
  const ditahan = useDup((s) => s.ditahan);
  const baru = useDup((s) => s.baru);
  const pakai = useRef({ kursor: false, fokus: false });
  const tahan = () => useDup.getState().tahanUrutan(pakai.current.kursor || pakai.current.fokus);

  useEffect(() => () => useDup.getState().tahanUrutan(false), []);

  const kunci = useCallback((i: number) => urutan[i] ?? null, [urutan]);
  const posisi = useMemo(() => (buka === null ? -1 : urutan.indexOf(buka)), [urutan, buka]);
  const terbuka = buka !== null ? grup.get(buka) : undefined;

  function onKeyDown(e: KeyboardEvent<HTMLDivElement>) {
    if (e.key !== " " || e.ctrlKey || e.altKey || (e.target as HTMLElement).getAttribute("role") !== "grid" || buka === null) return;
    e.preventDefault();
    useDup.getState().setTanda(buka, !tandai.has(buka));
  }

  return (
    <div className="grid min-h-60 flex-1 grid-cols-[224px_minmax(0,1fr)] lg:grid-cols-[minmax(264px,2fr)_minmax(0,3fr)] grid-rows-[minmax(0,1fr)] gap-3">
      <div
        ref={daftar}
        data-testid="daftar-grup"
        className="flex min-h-0 flex-col rounded-card border border-line bg-card"
        onKeyDown={onKeyDown}
        onPointerEnter={() => {
          pakai.current.kursor = true;
          tahan();
        }}
        onPointerLeave={() => {
          pakai.current.kursor = false;
          tahan();
        }}
        onFocus={() => {
          pakai.current.fokus = true;
          tahan();
        }}
        onBlur={(e: FocusEvent<HTMLDivElement>) => {
          if (e.currentTarget.contains(e.relatedTarget)) return;
          pakai.current.fokus = false;
          tahan();
        }}
      >
        <div className="min-h-0 flex-1">
          <VirtualList
            role="grid"
            label="Grup duplikat"
            columns={KOLOM}
            rowHeight={ROW_TWO_LINES}
            count={urutan.length}
            getKey={kunci}
            activeIndex={posisi < 0 ? null : posisi}
            onActiveKeyChange={(k) => useDup.getState().bukaGrup(String(k))}
            gulirKe={gulir || undefined}
            header={
              <>
                <ColumnHeader><span className="sr-only">Tandai</span></ColumnHeader>
                <ColumnHeader>Paling hemat dulu</ColumnHeader>
                <ColumnHeader className="justify-end">Hemat</ColumnHeader>
              </>
            }
            renderRow={(i) => {
              const g = grup.get(urutan[i]);
              if (!g) return null;
              const nama = namaGrup(g);
              const { jenis, ikon: Ikon } = jenisFile(nama);
              return (
                <>
                  <GridCell>
                    <Checkbox tabIndex={-1} checked={tandai.has(g.id)} ariaLabel={`Tandai grup ${nama}`} onChange={(v) => useDup.getState().setTanda(g.id, v)} />
                  </GridCell>
                  <GridCell className="gap-2 pr-2">
                    <span data-jenis={jenis} className="flex shrink-0 text-sec max-lg:hidden">
                      <Ikon aria-hidden="true" size={16} />
                    </span>
                    <span className="min-w-0">
                      <NamaTengah nama={nama} />
                      <Num className="block truncate text-meta text-sec">{`${formatCount(g.files_total)} × ${formatBytes(g.size)}`}</Num>
                    </span>
                  </GridCell>
                  <GridCell className="justify-end"><Num className="text-small whitespace-nowrap">{formatBytes(g.savings)}</Num></GridCell>
                </>
              );
            }}
          />
        </div>
        {ditahan && baru > 0 ? (
          <p role="status" className="shrink-0 border-t border-line px-4 py-2 text-meta text-text">
            Urutan ditahan selagi daftar dipakai. {formatCount(baru)} grup baru ada di bawah.
          </p>
        ) : null}
      </div>
      {terbuka ? (
        <Panel key={terbuka.id} g={terbuka} />
      ) : (
        <div className="flex items-center justify-center rounded-card border border-line bg-card p-4 text-center text-body text-sec">
          Pilih grup untuk melihat salinannya
        </div>
      )}
    </div>
  );
}

function Panel({ g }: { g: DupGroup }) {
  const tandai = useDup((s) => s.tandai.has(g.id));
  const keep = useDup((s) => simpanan(s, g));
  const [exif, setExif] = useState<Exif | null | undefined>(undefined);
  const aturan = useDup((s) => s.aturan.get(g.id));
  const [panel, setPanel] = useState<HTMLElement | null>(null);
  /** Salinan ke berapa yang dipakai untuk pratinjau isi; isinya sama, jadi boleh diganti bila gagal. */
  const [coba, setCoba] = useState(0);
  const [habis, setHabis] = useState(false);
  const [banding, setBanding] = useState(false);
  const [tanya, setTanya] = useState<Tanya | null>(null);
  const nama = namaGrup(g);
  const foto = isFoto(g);
  // Saran dihitung dari semua salinan, jadi bisa menunjuk yang di luar 500 yang dikirim. Semuanya ikut ditampilkan,
  // dan daftarnya tidak berubah saat pilihan berpindah (panah tidak melompat).
  const luar = [...new Set([g.keep.terlama, g.keep.terbaru, g.keep.path_terpendek, keep])].filter((p) => !g.files.some((f) => f.path === p));
  const kunciLuar = luar.join("\n");
  const salinan = useMemo<DupFile[]>(
    () => [...(kunciLuar ? kunciLuar.split("\n") : []).map((path) => ({ path, size: g.size, mtime: null, created: null, protected: false })), ...g.files],
    [g, kunciLuar],
  );
  const terpotong = g.files_total > g.files.length;

  async function buka(path: string) {
    try {
      await api.openPath({ path });
    } catch (e) {
      const galat = toAppError(e);
      if (galat.kode === "perlu_konfirmasi") setTanya({ path, pesan: galat.pesan });
      else toastGalat(e);
    }
  }
  const aksi = (path: string) => (
    <div className="flex shrink-0">
      <Button size="sm" kind="ghost" icon={ExternalLink} title="Buka" aria-label={`Buka ${path}`} onClick={() => void buka(path)} className="px-1!" />
      <Button size="sm" kind="ghost" icon={FolderOpen} title="Buka di Explorer" aria-label={`Buka di Explorer: ${path}`} onClick={() => api.revealPath({ path }).catch(toastGalat)} className="px-1!" />
    </div>
  );
  // Salinan mana pun yang terbaca memberi EXIF; kegagalan tidak pernah menimpa yang sudah didapat.
  const catatExif = (r: PreviewResult) => {
    const p = r.preview;
    const baru = p.kind === "Gambar" || p.kind === "Inline" ? p.exif : null;
    setExif((lama) => baru ?? lama ?? null);
  };
  const gagalExif = () => setExif((lama) => lama ?? null);
  const ke = Math.min(coba, g.files.length - 1);
  const terakhir = ke >= Math.min(g.files.length, 3) - 1;
  const samaDengan = aturan ? ATURAN.filter((a) => a.nilai !== aturan && g.keep[a.nilai] === keep).map((a) => a.nama) : [];

  return (
    <section ref={setPanel} aria-label={`Grup ${nama}`} className="relative flex min-h-0 min-w-0 flex-col gap-2 overflow-auto rounded-card border border-line bg-card p-3">
      <div className="flex shrink-0 items-center gap-2">
        <h2 className="mr-auto min-w-0 text-panel font-semibold text-text" title={nama}>
          <TeksPath teks={nama} />
        </h2>
        <p className="shrink-0 text-small text-sec"><Num>{formatCount(g.files_total)}</Num> salinan identik</p>
        {foto ? (
          <Button
            size="sm"
            icon={Columns2}
            onClick={(e) => {
              e.currentTarget.focus();
              setBanding(true);
            }}
          >
            Bandingkan besar
          </Button>
        ) : null}
      </div>
      <div className="flex flex-col gap-1">
        <Checkbox checked={tandai} onChange={(v) => useDup.getState().setTanda(g.id, v)} label="Tandai grup ini" />
        <p className="text-small text-sec pendek:text-meta">{kalimatTanda(tandai, g.files_total)}</p>
        {terpotong ? (
          <p className="text-small text-text pendek:text-meta">
            Menampilkan <Num>{formatCount(g.files.length)}</Num> dari <Num>{formatCount(g.files_total)}</Num> salinan. Semua selain yang disimpan, termasuk yang tidak tampil, ikut dihitung.
          </p>
        ) : null}
      </div>
      <div role="group" aria-label="Pilih otomatis yang disimpan" className="flex flex-wrap items-center gap-2">
        <span className="text-small text-sec pendek:sr-only">Pilih otomatis yang disimpan</span>
        {ATURAN.map((a) => {
          const aktif = aturan === a.nilai;
          return (
            <button
              key={a.nilai}
              type="button"
              aria-pressed={aktif}
              onClick={() => useDup.getState().pilihAturan(g.id, a.nilai)}
              className={cx("h-7 rounded-control border px-3 text-meta whitespace-nowrap", aktif ? "border-accent bg-raised font-semibold text-text" : "border-line text-sec hover:text-text")}
            >
              {a.nama}
            </button>
          );
        })}
        {samaDengan.length > 0 ? <p className="text-meta text-sec">{samaDengan.join(" dan ")} juga menunjuk salinan ini.</p> : null}
      </div>
      <DaftarSalinan g={g} salinan={salinan} keep={keep} tandai={tandai} gulir={panel} aksi={aksi} onHasil={catatExif} onGalat={gagalExif} />
      {foto ? (
        exif === undefined ? null : (
          <dl className="flex shrink-0 flex-wrap gap-x-4 gap-y-1 text-small">
            {[
              ["Resolusi", exif?.width != null && exif.height != null ? `${exif.width} × ${exif.height}` : "Tidak tersedia"],
              ["Diambil", formatExif(exif?.taken)],
              ["Kamera", exif?.camera ?? "Tidak tersedia"],
            ].map(([k, v]) => (
              <div key={k} className="flex gap-2">
                <dt className="text-sec">{k}</dt>
                <dd className="text-text">{k === "Kamera" ? v : <Num>{v}</Num>}</dd>
              </div>
            ))}
          </dl>
        )
      ) : (
        <div className="flex shrink-0 flex-col gap-1">
          <h3 className="text-small font-semibold text-text">Isi, sama di semua salinan</h3>
          <Preview key={ke} path={g.files[ke].path} onHasil={() => setHabis(false)} onGalat={() => (terakhir ? setHabis(true) : setCoba(ke + 1))} className="h-64 rounded-control border border-line" />
          {habis ? <p className="text-small text-sec">Pratinjau: Tidak tersedia</p> : null}
        </div>
      )}
      {banding && foto ? <Bandingkan g={g} salinan={salinan} keep={keep} tandai={tandai} onClose={() => setBanding(false)} /> : null}
      <ConfirmDialog
        open={tanya !== null}
        onClose={() => setTanya(null)}
        onConfirm={() => api.openPath({ path: tanya!.path, konfirmasi: true })}
        tone="primary"
        icon={ExternalLink}
        title="Buka file ini?"
        summary={tanya ? `${namaDanFolder(tanya.path).nama}: ${tanya.pesan}` : undefined}
        paths={tanya ? [tanya.path] : undefined}
        confirmLabel="Buka file"
      />
    </section>
  );
}
