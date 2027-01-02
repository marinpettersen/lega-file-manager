/** Layar Rapikan (R-19 sampai R-27): cari lewat kata kunci, periksa isinya, pindahkan yang relevan ke satu folder. */
import { useCallback, useEffect, useId, useMemo, useState, type KeyboardEvent, type ReactNode } from "react";
import { Archive, ChevronDown, ExternalLink, File, Folder, FolderInput, FolderOpen, HardDrive, Play, Search } from "lucide-react";
import { Button } from "../components/Button";
import { Checkbox } from "../components/Checkbox";
import { ConfirmDialog } from "../components/ConfirmDialog";
import { Meter } from "../components/Meter";
import { Num } from "../components/Num";
import { Preview } from "../components/Preview";
import { Radio } from "../components/Radio";
import { BottomBar } from "../components/Shell";
import { mintaHapus, useAksi } from "../lib/actions";
import { peringatanSalinan } from "../lib/salinan";
import { useShortcut } from "../lib/shortcuts";
import { TombolHapus } from "../components/TombolHapus";
import { Switch } from "../components/Switch";
import { TeksPath } from "../components/TeksPath";
import { Sorot } from "../components/TextContent";
import { GridCell, VirtualList } from "../components/VirtualList";
import { api, toAppError } from "../lib/api";
import { pendekkan } from "../lib/bedaPath";
import { rentangCocok } from "../lib/cocok";
import { formatCount, formatWaktu, karakter, midTruncate } from "../lib/format";
import { ROW_TWO_LINES } from "../lib/layout";
import { driveRoot, namaDanFolder } from "../lib/path";
import { cariSekarang, pilihanRapikan, relevan, setKataKunci, setOpsiRapikan, useRapikan, MAKS_HASIL, type Baris, type Grup, type Pilihan } from "../lib/rapikan";
import { usePindai } from "../lib/scan";
import { useApp, useSelectedDrive } from "../lib/store";
import { TERLINDUNGI, ukuranTeks } from "../treemap/Treemap";
import type { Hit, SearchOpts } from "../lib/types";
import { labelTujuan, MoveDialog } from "./MoveDialog";

/** Apa yang terjadi pada hasil di luar batas muat (dipakai di layar dan di dialog pindah). */
export function CatatanBatas({ total }: { total: number }) {
  return (
    <>
      Menampilkan <Num>{formatCount(MAKS_HASIL)}</Num> dari <Num>{formatCount(total)}</Num> hasil. Yang dipindahkan hanya yang tercentang di daftar, beserta isi folder yang tercentang, termasuk hasil yang tidak ditampilkan.
    </>
  );
}

const KOLOM = "40px minmax(0,1fr) auto";
const EKOR = 12;

const judulGrup = (g: Grup, kw: string): string =>
  ({ nama: `Nama mengandung “${kw}”`, lain: "Tengah kata atau folder program", mirip: "Nama mirip", arsip: "Ditemukan di dalam arsip", belum: "Arsip yang belum diperiksa", tertutup: "Tidak bisa dibuka" })[g];

const toastGalat = (e: unknown) => useApp.getState().pushToast({ tone: "error", message: toAppError(e).pesan });

/** Nama dengan kata kunci tersorot; di kolom sempit awalnya yang menyusut, akhir dan ekstensinya tetap tampil. */
function NamaSorot({ nama, kw }: { nama: string; kw: string }) {
  const rentang = rentangCocok(nama, kw);
  const huruf = karakter(nama);
  const potong = huruf.slice(0, Math.max(huruf.length - EKOR, 0)).join("").length;
  const bagian = (a: number, b: number) => (
    <Sorot teks={nama.slice(a, b)} ranges={rentang.map(([x, y]): [number, number] => [Math.max(x - a, 0), Math.min(y, b) - a]).filter(([x, y]) => y > x)} />
  );
  return (
    <span data-nama className="flex min-w-0 whitespace-pre" title={nama}>
      {potong > 0 ? <span className="truncate whitespace-pre!">{bagian(0, potong)}</span> : null}
      <span className="shrink-0">{bagian(potong, nama.length)}</span>
    </span>
  );
}

/**
 * Folder tiap item. Yang namanya sama hanya bisa dibedakan dari foldernya, jadi dipendekkan bersama supaya dua path
 * berbeda tidak pernah tampil sama (AC-21).
 */
function useFolderPendek(hits: Hit[]): Map<string, string> {
  return useMemo(() => {
    const kelompok = new Map<string, string[]>();
    for (const h of hits) {
      const k = namaDanFolder(h.path).nama.toLowerCase();
      const l = kelompok.get(k);
      if (l) l.push(h.path);
      else kelompok.set(k, [h.path]);
    }
    const hasil = new Map<string, string>();
    for (const paths of kelompok.values()) {
      const folder = paths.map((p) => namaDanFolder(p).folder);
      const beda = [...new Set(folder)];
      const pendek = beda.length > 1 ? pendekkan(beda, 44) : [midTruncate(beda[0], 44)];
      paths.forEach((p, i) => hasil.set(p, pendek[beda.indexOf(folder[i])]));
    }
    return hasil;
  }, [hits]);
}

function ikonHit(h: Hit, grup: Grup) {
  if (h.is_dir) return Folder;
  return grup === "arsip" || grup === "belum" || grup === "tertutup" || /\.(zip|7z|tar|tgz|gz)$/i.test(h.path) ? Archive : File;
}

function BarisJudul({ b, p, kw }: { b: Extract<Baris, { jenis: "judul" }>; p: Pilihan; kw: string }) {
  const pilihan = useRapikan((s) => s.pilihan);
  const bisa = b.hits.filter((h) => !h.protected);
  const kena = bisa.filter((h) => p.ikut.has(h.path) || relevan(h, pilihan)).length;
  const judul = judulGrup(b.grup, kw);
  return (
    <>
      <GridCell className="justify-center">
        <Checkbox
          tabIndex={-1}
          disabled={bisa.length === 0}
          checked={bisa.length > 0 && kena === bisa.length}
          indeterminate={kena > 0 && kena < bisa.length}
          ariaLabel={`Tandai semua: ${judul}`}
          onChange={() => useRapikan.getState().tandai(bisa.map((h) => h.path), kena < bisa.length)}
        />
      </GridCell>
      <GridCell className="col-span-2 pr-4">
        <span className="min-w-0">
          <span className="flex min-w-0 items-baseline gap-2">
            <span className="truncate text-small font-semibold text-text">{judul}</span>
            <Num className="shrink-0 text-meta text-sec">{formatCount(b.hits.length)}</Num>
          </span>
          {b.grup === "tertutup" ? <span className="block truncate text-meta text-sec">Mungkin dipakai aplikasi lain: tutup lalu cari lagi</span> : null}
        </span>
      </GridCell>
    </>
  );
}

function BarisItem({ h, grup, p, kw, folder }: { h: Hit; grup: Grup; p: Pilihan; kw: string; folder: string }) {
  const dipilih = useRapikan((s) => relevan(h, s.pilihan));
  const induk = p.ikut.get(h.path);
  const nama = namaDanFolder(h.path).nama;
  const Ikon = ikonHit(h, grup);
  const sebab = h.protected
    ? "Area terlindungi"
    : induk !== undefined
      ? `Ikut folder ${midTruncate(namaDanFolder(induk).nama, 14)}`
      : grup !== "tertutup" && h.archive_note !== null
        ? h.archive_note === "Tidak bisa dibuka"
          ? "Tidak bisa dibuka: mungkin dipakai aplikasi lain"
          : h.archive_note
        : null;
  return (
    <>
      <GridCell className="justify-center">
        <Checkbox
          tabIndex={-1}
          checked={induk !== undefined || dipilih}
          disabled={h.protected || induk !== undefined}
          ariaLabel={`Relevan: ${h.path}`}
          onChange={(v) => useRapikan.getState().tandai([h.path], v)}
        />
      </GridCell>
      <GridCell className="gap-2 pr-2">
        <Ikon aria-hidden="true" size={16} className="shrink-0 text-sec" />
        <span className="min-w-0">
          <NamaSorot nama={nama} kw={kw} />
          {/* Sebabnya tetap terbaca utuh; yang menyusut foldernya. */}
          <span className="flex min-w-0 text-meta text-sec" title={h.path}>
            {sebab ? <span className="max-w-full shrink-0 truncate">{sebab}</span> : null}
            <span className="truncate whitespace-pre!">{sebab ? ` · ${folder}` : folder}</span>
          </span>
        </span>
      </GridCell>
      <GridCell className="justify-end pr-4">
        <span className="flex flex-col items-end">
          <Num className="text-small whitespace-nowrap">{ukuranTeks(h)}</Num>
          {h.archive_hits > 0 ? (
            <span className="text-meta whitespace-nowrap text-sec"><Num>{formatCount(h.archive_hits)}</Num> file cocok</span>
          ) : grup === "mirip" ? (
            <span className="text-meta whitespace-nowrap text-sec">mirip <Num>{`${Math.floor(h.score * 100)}%`}</Num></span>
          ) : null}
        </span>
      </GridCell>
    </>
  );
}

function Daftar({ p, kw }: { p: Pilihan; kw: string }) {
  const aktif = useRapikan((s) => s.aktif);
  const folder = useFolderPendek(p.hits);
  const { baris } = p;
  const kunci = useCallback((i: number) => baris[i]?.kunci ?? null, [baris]);
  const posisi = useMemo(() => (aktif === null ? -1 : baris.findIndex((b) => b.kunci === aktif)), [baris, aktif]);

  function onKeyDown(e: KeyboardEvent<HTMLDivElement>) {
    if (e.key !== " " || e.ctrlKey || e.altKey || (e.target as HTMLElement).getAttribute("role") !== "grid") return;
    const b = baris[posisi];
    if (!b) return;
    e.preventDefault();
    const { pilihan, tandai } = useRapikan.getState();
    if (b.jenis === "item") {
      if (!b.hit.protected && !p.ikut.has(b.hit.path)) tandai([b.hit.path], !relevan(b.hit, pilihan));
      return;
    }
    const bisa = b.hits.filter((h) => !h.protected);
    tandai(bisa.map((h) => h.path), !bisa.every((h) => p.ikut.has(h.path) || relevan(h, pilihan)));
  }

  return (
    <div className="h-full min-h-0" onKeyDown={onKeyDown}>
      <VirtualList
        role="grid"
        label="Hasil pencarian"
        columns={KOLOM}
        rowHeight={ROW_TWO_LINES}
        count={baris.length}
        getKey={kunci}
        activeIndex={posisi < 0 ? null : posisi}
        onActiveKeyChange={(k) => useRapikan.getState().pilihBaris(String(k))}
        renderRow={(i) => {
          const b = baris[i];
          if (!b) return null;
          return b.jenis === "judul" ? <BarisJudul b={b} p={p} kw={kw} /> : <BarisItem h={b.hit} grup={b.grup} p={p} kw={kw} folder={folder.get(b.hit.path) ?? ""} />;
        }}
      />
    </div>
  );
}

function PanelPratinjau({ h, p, kw }: { h: Hit; p: Pilihan; kw: string }) {
  const dipilih = useRapikan((s) => relevan(h, s.pilihan));
  const [entri, setEntri] = useState<string | null>(null);
  const [mtime, setMtime] = useState<number | null>(null);
  const [tanya, setTanya] = useState<string | null>(null);
  const nama = namaDanFolder(h.path).nama;
  const induk = p.ikut.get(h.path);
  const radio = useId();
  const ya = induk !== undefined || dipilih;
  const mati = h.protected || induk !== undefined;

  async function buka() {
    try {
      await api.openPath({ path: h.path });
    } catch (e) {
      const galat = toAppError(e);
      if (galat.kode === "perlu_konfirmasi") setTanya(galat.pesan);
      else toastGalat(e);
    }
  }
  const tandai = (v: string) => useRapikan.getState().tandai([h.path], v === "ya");

  return (
    <>
      <div className="shrink-0">
        <h2 className="line-clamp-2 text-panel font-semibold break-words text-text" title={nama}>{nama}</h2>
        <dl className="mt-1 flex flex-wrap gap-x-3 text-meta text-sec">
          <div className="flex w-full min-w-0 gap-2">
            <dt>Lokasi</dt>
            <dd className="min-w-0 text-text"><TeksPath teks={namaDanFolder(h.path).folder} /></dd>
          </div>
          <div className="flex gap-2">
            <dt>Ukuran</dt>
            <dd className="text-text">
              <Num>{ukuranTeks(h)}</Num>
              {h.is_dir ? " · Folder" : null}
            </dd>
          </div>
          {h.is_dir ? null : (
            <div className="flex gap-2">
              <dt>Diubah</dt>
              <dd className="text-text"><Num>{formatWaktu(mtime)}</Num></dd>
            </div>
          )}
        </dl>
      </div>
      <div role="radiogroup" aria-label="Relevansi" className="flex shrink-0 flex-wrap items-center gap-x-4 gap-y-1">
        <Radio name={radio} value="ya" checked={ya} disabled={mati} onChange={tandai} label="Relevan" />
        <Radio name={radio} value="bukan" checked={!ya} disabled={mati} onChange={tandai} label="Bukan" />
        {mati ? <span className="text-meta text-sec">{h.protected ? TERLINDUNGI : `Ikut folder ${namaDanFolder(induk!).nama}`}</span> : null}
      </div>
      {h.archive_note === "Tidak bisa dibuka" || h.is_dir ? (
        <div className="min-h-0 flex-1 overflow-auto">
          <p className="text-small text-sec">
            {h.archive_note === "Tidak bisa dibuka"
              ? "Arsip ini mungkin sedang dipakai aplikasi lain. Tutup aplikasinya lalu cari lagi."
              : "Isi folder tidak ditampilkan di sini. Folder dipindahkan beserta isinya. Antar drive, tautan dan file yang hanya tersimpan online tetap di tempat asal."}
          </p>
        </div>
      ) : entri !== null ? (
        <>
          <div className="flex shrink-0 items-center gap-2">
            <Button size="sm" onClick={() => setEntri(null)}>Kembali ke isi arsip</Button>
            <span className="min-w-0 truncate text-meta text-sec" title={entri}>{midTruncate(entri, 48)}</span>
          </div>
          <Preview key={entri} path={h.path} kw={kw} entry={entri} className="min-h-0 flex-1 overflow-hidden rounded-control border border-line" />
        </>
      ) : (
        <Preview
          path={h.path}
          kw={kw}
          onPilihEntri={setEntri}
          onHasil={(r) => setMtime(r.mtime)}
          className="min-h-0 flex-1 overflow-hidden rounded-control border border-line"
        />
      )}
      <div className="mt-auto flex shrink-0 gap-2">
        <Button size="sm" icon={ExternalLink} onClick={() => void buka()}>Buka</Button>
        <Button size="sm" icon={FolderOpen} onClick={() => api.revealPath({ path: h.path }).catch(toastGalat)}>Buka di Explorer</Button>
      </div>
      <ConfirmDialog
        open={tanya !== null}
        onClose={() => setTanya(null)}
        onConfirm={() => api.openPath({ path: h.path, konfirmasi: true })}
        tone="primary"
        icon={ExternalLink}
        title="Buka file ini?"
        summary={tanya !== null ? `${nama}: ${tanya}` : undefined}
        paths={tanya !== null ? [h.path] : undefined}
        confirmLabel="Buka file"
      />
    </>
  );
}

/** Keadaan pemeriksaan arsip dan pemuatan; di bawah daftar supaya kemunculannya tidak menggeser baris. */
function StripStatus() {
  const fasa = useRapikan((s) => s.fasa);
  const arsip = useRapikan((s) => s.arsip);
  const dimuat = useRapikan((s) => s.dimuat);
  const total = useRapikan((s) => s.total);
  const adaNama = useRapikan((s) => s.nama.length > 0);
  let isi: ReactNode = null;
  if (fasa === "mencari" && (adaNama || dimuat > 0)) {
    isi = <p className="text-meta text-sec">Mencari… {dimuat > 0 ? <><Num>{formatCount(dimuat)}</Num> dari <Num>{formatCount(total)}</Num> dimuat</> : null}</p>;
  } else if (arsip.status === "jalan") {
    isi = (
      <div className="flex items-center gap-3">
        <div className="min-w-0 flex-1">
          <p className="text-meta text-text">
            Memeriksa isi arsip{arsip.total > 0 ? <> <Num>{formatCount(arsip.selesai)}</Num> dari <Num>{formatCount(arsip.total)}</Num></> : "…"}
          </p>
          <Meter value={arsip.total > 0 ? arsip.selesai / arsip.total : null} label="Pemeriksaan arsip" />
        </div>
        <Button size="sm" onClick={() => useRapikan.getState().batalArsip()}>Batalkan pemeriksaan</Button>
      </div>
    );
  } else if (arsip.status === "dibatalkan" || arsip.status === "gagal") {
    isi = (
      <div className="flex items-center gap-3">
        <p className="min-w-0 flex-1 text-meta text-text">
          {arsip.status === "dibatalkan" ? "Pemeriksaan arsip dibatalkan. Hasil arsip belum lengkap" : `${arsip.pesan ?? "Pemeriksaan arsip gagal"}. Hasil arsip belum lengkap`}
        </p>
        <Button size="sm" onClick={() => void cariSekarang()}>Periksa lagi</Button>
      </div>
    );
  }
  const terpotong = fasa === "siap" && total > MAKS_HASIL;
  return (
    // Tetap terpasang (juga saat kosong) supaya isinya diumumkan.
    <div role="status" className={isi || terpotong ? "shrink-0 border-t border-line px-4 py-2" : "sr-only"}>
      {isi}
      {terpotong ? <p className="text-meta text-text"><CatatanBatas total={total} /> Persempit kata kunci untuk melihat semuanya.</p> : null}
    </div>
  );
}

function Kosong() {
  const fasa = useRapikan((s) => s.fasa);
  const kw = useRapikan((s) => s.kwHasil);
  const galat = useRapikan((s) => s.galat);
  const fuzzy = useRapikan((s) => s.fuzzy);
  const arsipOn = useRapikan((s) => s.arsipOn);
  const arsip = useRapikan((s) => s.arsip);
  let isi: ReactNode;
  if (fasa === "kosong") isi = <p className="text-body text-sec">Ketik kata kunci untuk mencari nama file dan folder</p>;
  else if (fasa === "gagal") {
    isi = (
      <>
        <p role="alert" className="text-body text-sec">{galat}</p>
        <Button onClick={() => void cariSekarang()}>Coba lagi</Button>
      </>
    );
  } else if (fasa === "mencari") isi = <p className="text-body text-sec">Mencari…</p>;
  else if (arsip.status === "jalan") isi = <p className="text-body text-sec">Belum ada nama yang cocok. Isi arsip masih diperiksa.</p>;
  else {
    const saran = [fuzzy ? null : "“Termasuk nama mirip”", arsipOn ? null : "“Periksa isi arsip”"].filter(Boolean);
    isi = (
      <>
        <p className="text-body text-text">Tidak ada yang cocok dengan “{kw}”</p>
        <p className="text-small text-sec">{saran.length ? `Nyalakan ${saran.join(" atau ")}, atau coba kata lain` : "Coba kata yang lebih pendek, atau pindai drive lain"}</p>
      </>
    );
  }
  return <div className="flex h-full flex-col items-center justify-center gap-2 p-4 text-center">{isi}</div>;
}

/** Sebab pemindahan dimatikan, atau null. */
export function useAlasanPindah(jumlah: number): string | null {
  const berjalan = usePindai((s) => s.berjalan !== null);
  const memuat = usePindai((s) => s.memuatDaftar);
  const sibuk = useAksi((s) => s.sibuk);
  return useRapikan((s) => {
    if (s.pindah) return "Pemindahan sedang berjalan";
    if (sibuk) return "Operasi lain sedang berjalan";
    if (berjalan) return "Pemindaian sedang berjalan. Tunggu sampai selesai";
    if (s.fasa === "gagal") return "Pencarian gagal. Cari lagi dulu";
    if (s.usang || memuat || s.fasa === "mencari") return "Daftar sedang diperbarui";
    if (s.arsip.status === "jalan") return "Isi arsip masih diperiksa. Tunggu atau batalkan pemeriksaan";
    if (jumlah === 0) return "Belum ada item yang ditandai relevan";
    return null;
  });
}

export const ukuranPilihan = (p: Pilihan): string => ukuranTeks({ size: p.bytes, unreadable: false, tidak_lengkap: p.tidakLengkap });

/** Hapus item yang ditandai relevan, persis daftar yang akan dipindahkan, lewat dialog konfirmasi (R-28). */
function hapusRelevan(): void {
  const s = useRapikan.getState();
  const p = pilihanRapikan();
  if (s.pindah || s.usang || s.fasa !== "siap" || s.arsip.status === "jalan" || s.kw.trim() !== s.kwHasil || p.paths.length === 0) return;
  const scan = usePindai.getState();
  if (scan.berjalan !== null || scan.memuatDaftar) return;
  const paths = [...p.paths];
  const sidik = JSON.stringify(paths);
  const kw = s.kwHasil;
  const revisi = scan.revisi;
  const hit = new Map(p.hits.map((h) => [h.path, h]));
  const adaFolder = paths.some((x) => hit.get(x)?.is_dir);
  const otomatis = paths.filter((x) => !s.pilihan.has(x)).length;
  const bukan = p.ikut.size > 0 ? p.hits.reduce((n, h) => n + (p.ikut.has(h.path) && !relevan(h, s.pilihan) ? 1 : 0), 0) : 0;
  mintaHapus({
    perintah: { jenis: "item", paths },
    jumlah: paths.length,
    satuan: "item",
    berkas: adaFolder ? null : paths.length,
    bytes: p.tidakLengkap && p.bytes === 0 ? null : p.bytes,
    tidakLengkap: p.tidakLengkap,
    paths,
    peringatan: [
      ...(bukan > 0 ? [`Ikut terhapus di dalam folder: ${formatCount(bukan)} hasil yang tidak dicentang.`] : []),
      ...(otomatis > 0 ? [`${formatCount(otomatis)} item dicentang otomatis karena namanya cocok. Periksa daftarnya sebelum menghapus.`] : []),
      ...peringatanSalinan(paths),
    ],
    masihSama: () => {
      const k = useRapikan.getState();
      return !k.usang && k.kwHasil === kw && k.kw.trim() === kw && usePindai.getState().revisi === revisi && JSON.stringify(pilihanRapikan().paths) === sidik;
    },
  });
}

function BilahPindah({ p }: { p: Pilihan }) {
  const alasan = useAlasanPindah(p.paths.length);
  useShortcut("Delete", hapusRelevan);
  const tujuan = useRapikan((s) => s.tujuan);
  const kw = useRapikan((s) => s.kwHasil);
  const n = formatCount(p.paths.length);
  const label = labelTujuan(tujuan, kw);
  return (
    <BottomBar
      left={
        <div className="min-w-0">
          <p className="truncate">
            <span className="font-semibold">{n} item relevan</span> · <Num className="text-sec">{ukuranPilihan(p)}</Num>
            {p.ikut.size > 0 ? <span className="text-small text-sec"> (<Num>{formatCount(p.ikut.size)}</Num> lagi ikut di dalam folder)</span> : null}
          </p>
          <p role="status" className={alasan ? "truncate text-meta text-sec" : "sr-only"} title={alasan ?? undefined}>{alasan}</p>
        </div>
      }
      right={
        <>
          <Button disabled={alasan !== null} title={label ?? undefined} onClick={() => useRapikan.getState().bukaDialog()} className="max-w-56">
            <span className="truncate">Pindahkan ke: {label ? midTruncate(label, 24) : "pilih tujuan"}</span>
          </Button>
          <Button kind="primary" icon={FolderInput} disabled={alasan !== null} onClick={() => useRapikan.getState().bukaDialog()}>
            Pindahkan {n} item
          </Button>
          <TombolHapus alasan={alasan} onHapus={hapusRelevan} />
        </>
      }
    />
  );
}

const PILIH = "h-9 appearance-none rounded-control border border-line bg-card pr-9 pl-3 text-small text-text";

function Pilih({ label, nilai, onChange, children }: { label: string; nilai: string; onChange: (v: string) => void; children: ReactNode }) {
  return (
    <span className="relative inline-flex shrink-0 items-center">
      <select aria-label={label} value={nilai} onChange={(e) => onChange(e.target.value)} className={PILIH}>
        {children}
      </select>
      <ChevronDown aria-hidden="true" size={16} className="pointer-events-none absolute right-3 text-sec" />
    </span>
  );
}

/** Label pendek di jendela sempit supaya kontrol tetap satu baris; nama lengkapnya tetap dipakai pembaca layar. */
function LabelSakelar({ penuh, pendek }: { penuh: string; pendek: string }) {
  return (
    <>
      <span className="text-small whitespace-nowrap lg:hidden">{pendek}</span>
      <span className="hidden text-small lg:inline">{penuh}</span>
    </>
  );
}

export function Rapikan() {
  const scans = usePindai((s) => s.scans);
  const galatDaftar = usePindai((s) => s.galatDaftar);
  const { drive: driveTerpilih } = useSelectedDrive();
  const kw = useRapikan((s) => s.kw);
  const kwHasil = useRapikan((s) => s.kwHasil);
  const fasa = useRapikan((s) => s.fasa);
  const fuzzy = useRapikan((s) => s.fuzzy);
  const arsipOn = useRapikan((s) => s.arsipOn);
  const jenis = useRapikan((s) => s.jenis);
  const drive = useRapikan((s) => s.drive);
  const nama = useRapikan((s) => s.nama);
  const arsipHits = useRapikan((s) => s.arsipHits);
  const pilihan = useRapikan((s) => s.pilihan);
  const aktif = useRapikan((s) => s.aktif);
  const p = pilihanRapikan({ nama, arsipHits, pilihan });
  const terbuka = p.hits.find((h) => h.path === aktif);
  const drives = useMemo(() => [...new Set((scans ?? []).map((s) => driveRoot(s.root)).filter((d): d is string => d !== null))].sort(), [scans]);
  // Cakupan yang drive-nya tidak lagi punya hasil pindaian kembali ke semua drive.
  useEffect(() => {
    if (scans && drive !== null && !drives.includes(drive)) setOpsiRapikan({ drive: null });
  }, [scans, drive, drives]);

  if (scans === null) {
    return galatDaftar ? (
      <div className="flex h-full flex-col items-center justify-center gap-2 text-center">
        <p role="alert" className="text-body text-sec">{galatDaftar.pesan}</p>
        <Button onClick={() => void usePindai.getState().muat()}>Coba lagi</Button>
      </div>
    ) : (
      <p className="text-body text-sec">Memuat…</p>
    );
  }
  if (scans.length === 0) {
    return (
      <div className="flex h-full flex-col items-center justify-center gap-2 text-center">
        <HardDrive aria-hidden="true" size={32} className="text-sec" />
        <h2 className="text-panel font-semibold text-text">Belum ada hasil pindaian</h2>
        <p className="max-w-[360px] text-body text-sec">Kata kunci dicari di hasil pindaian. Pindai drive atau folder dulu.</p>
        {driveTerpilih?.status === "siap" ? (
          <Button kind="primary" icon={Play} className="mt-2" onClick={() => useApp.getState().requestScan(driveTerpilih.root)}>Pindai {driveTerpilih.root.slice(0, 2)}</Button>
        ) : null}
      </div>
    );
  }

  const jumlahKena = p.hits.reduce((n, h) => n + (p.ikut.has(h.path) || relevan(h, pilihan) ? 1 : 0), 0);
  return (
    <section aria-labelledby="judul-rapikan" className="flex h-full min-h-0 flex-col gap-3">
      <div className="flex flex-wrap items-baseline gap-x-3">
        <h1 id="judul-rapikan" className="text-panel font-semibold text-text">Rapikan</h1>
        <p className="min-w-0 flex-1 truncate text-small text-sec [@media(max-height:700px)]:invisible">Cari lewat kata kunci, periksa isinya, lalu pindahkan yang relevan ke satu folder</p>
        <p role="status" className="text-small text-sec">
          {p.hits.length > 0 ? <><Num>{formatCount(p.hits.length)}</Num> hasil, <Num>{formatCount(jumlahKena)}</Num> ditandai relevan</> : null}
        </p>
      </div>
      <div className="flex flex-wrap items-center gap-x-2 gap-y-2 lg:gap-x-3">
        <label className="relative flex h-9 min-w-24 flex-1 items-center lg:min-w-48">
          <Search aria-hidden="true" size={16} className="pointer-events-none absolute left-3 text-sec" />
          <input
            type="search"
            aria-label="Kata kunci"
            placeholder="Kata kunci"
            value={kw}
            autoComplete="off"
            spellCheck={false}
            onChange={(e) => setKataKunci(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === "Enter") void cariSekarang();
            }}
            className="h-full w-full rounded-control border border-line bg-card pr-3 pl-9 text-body text-text placeholder:text-sec"
          />
        </label>
        <Pilih label="Cakupan drive" nilai={drive ?? ""} onChange={(v) => setOpsiRapikan({ drive: v || null })}>
          <option value="">Semua drive</option>
          {drives.map((d) => (
            <option key={d} value={d}>{d.slice(0, 2)}</option>
          ))}
        </Pilih>
        <Pilih label="Jenis item" nilai={jenis} onChange={(v) => setOpsiRapikan({ jenis: v as SearchOpts["kind"] })}>
          <option value="semua">File dan folder</option>
          <option value="file">File saja</option>
          <option value="folder">Folder saja</option>
        </Pilih>
        <Switch checked={fuzzy} onChange={(v) => setOpsiRapikan({ fuzzy: v })} ariaLabel="Termasuk nama mirip" label={<LabelSakelar penuh="Termasuk nama mirip" pendek="Nama mirip" />} />
        <Switch
          checked={arsipOn}
          disabled={jenis === "folder"}
          onChange={(v) => setOpsiRapikan({ arsipOn: v })}
          ariaLabel="Periksa isi arsip (zip, tar, 7z)"
          label={<LabelSakelar penuh="Periksa isi arsip (zip, tar, 7z)" pendek="Isi arsip" />}
        />
      </div>
      {scans.filter((s) => s.perlu_pindai_ulang).map((s) => (
        <div key={s.root} className="flex shrink-0 items-center gap-3 rounded-card border border-line bg-raised px-4 py-2">
          <p className="min-w-0 flex-1 text-small break-words text-text">Isi {s.root} berubah sejak dipindai, jadi sebagian file bisa tidak muncul di sini.</p>
          <Button size="sm" onClick={() => useApp.getState().requestScan(s.root)}>Pindai ulang</Button>
        </div>
      ))}
      <div className="grid min-h-60 flex-1 grid-cols-[minmax(0,1fr)_minmax(0,1fr)] grid-rows-[minmax(0,1fr)] gap-3 lg:grid-cols-[minmax(0,3fr)_minmax(0,2fr)]">
        <div className="flex min-h-0 flex-col rounded-card border border-line bg-card">
          {p.hits.length > 0 ? <div className="min-h-0 flex-1"><Daftar p={p} kw={kwHasil} /></div> : null}
          {/* Tetap terpasang supaya "tidak ada yang cocok" dan "mencari" diumumkan. */}
          <div role="status" className={p.hits.length > 0 ? "sr-only" : "min-h-0 flex-1"}>{p.hits.length > 0 ? null : <Kosong />}</div>
          <StripStatus />
        </div>
        <section aria-label="Pratinjau" className="flex min-h-0 flex-col gap-2 overflow-hidden rounded-card border border-line bg-card p-4">
          {terbuka ? (
            <PanelPratinjau key={terbuka.path} h={terbuka} p={p} kw={kwHasil} />
          ) : (
            <p className="m-auto text-center text-body text-sec">{p.hits.length > 0 ? "Pilih item untuk melihat isinya" : "Pratinjau item tampil di sini"}</p>
          )}
        </section>
      </div>
      {kwHasil && fasa !== "gagal" ? <BilahPindah p={p} /> : null}
      <MoveDialog p={p} />
    </section>
  );
}
