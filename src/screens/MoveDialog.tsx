/** Dialog pindah (R-23 sampai R-27): tujuan, rencana, progres, lalu satu ringkasan. */
import { useEffect, useId, useRef, useState } from "react";
import { FolderInput, FolderOpen } from "lucide-react";
import { Button } from "../components/Button";
import { Dialog } from "../components/Dialog";
import { Meter } from "../components/Meter";
import { Num } from "../components/Num";
import { Radio } from "../components/Radio";
import { TeksPath } from "../components/TeksPath";
import { api, toAppError } from "../lib/api";
import { formatBytes, formatCount } from "../lib/format";
import { cekNamaFolder } from "../lib/namaFolder";
import { gabungPath, namaDanFolder } from "../lib/path";
import { useRapikan, type Tujuan } from "../lib/rapikan";
import { useApp } from "../lib/store";
import type { Dest, MovePlan, OpReport } from "../lib/types";
import { useAlasanPindah } from "./Rapikan";

/** Daftar di ringkasan dibatasi; sisanya disebut jumlahnya. */
const MAKS_DAFTAR = 100;

/** Nama folder baru: yang diketik, atau kata kunci bila sah sebagai nama folder. */
const namaBaru = (t: Tujuan, kw: string): string => t.nama ?? (cekNamaFolder(kw) === null ? kw : "");

export function labelTujuan(t: Tujuan, kw: string): string | null {
  if (t.jenis === "ada") return t.path;
  const nama = namaBaru(t, kw);
  return t.induk && nama ? gabungPath(t.induk, nama) : null;
}

const lama = (detik: number): string => (detik < 60 ? `sekitar ${Math.max(detik, 1)} detik` : `sekitar ${formatCount(Math.ceil(detik / 60))} menit`);

type Rencana = { kunci: string; plan?: MovePlan; galat?: string };

function Isian({ paths, bytes, judul }: { paths: string[]; bytes: number; judul: string }) {
  const dibuka = useRapikan((s) => s.dialog)!;
  const tujuan = useRapikan((s) => s.tujuan);
  const kw = useRapikan((s) => s.kwHasil);
  const galatPindah = useRapikan((s) => s.galatPindah);
  const alasanLayar = useAlasanPindah(paths.length);
  const [terakhir, setTerakhir] = useState<string[]>([]);
  const [rencana, setRencana] = useState<Rencana | null>(null);
  const mengetik = useRef(false);
  const nama = namaBaru(tujuan, kw);
  const idAlasan = useId();
  const grupTujuan = useId();

  // Yang dipindahkan adalah yang tampil saat dialog dibuka; kalau daftarnya berubah, pengguna harus melihatnya dulu.
  const berubah = paths.length !== dibuka.length || paths.some((p, i) => p !== dibuka[i]);
  const salahNama = tujuan.jenis === "baru" ? cekNamaFolder(nama) : null;
  const dest: Dest | null =
    tujuan.jenis === "ada"
      ? tujuan.path ? { jenis: "ada", path: tujuan.path } : null
      : tujuan.induk && salahNama === null ? { jenis: "baru", induk: tujuan.induk, nama } : null;
  const kunci = dest ? JSON.stringify(dest) : null;

  useEffect(() => {
    api.recentDestinations().then(setTerakhir, () => setTerakhir([]));
  }, []);

  useEffect(() => {
    const jeda = mengetik.current ? 200 : 0;
    mengetik.current = false;
    if (!kunci) return;
    let hidup = true;
    const t = setTimeout(() => {
      api.planMove({ paths: dibuka, dest: JSON.parse(kunci) as Dest }).then(
        (plan) => hidup && setRencana({ kunci, plan }),
        (e) => hidup && setRencana({ kunci, galat: toAppError(e).pesan }),
      );
    }, jeda);
    return () => {
      hidup = false;
      clearTimeout(t);
    };
  }, [kunci, dibuka]);

  const kini = rencana && rencana.kunci === kunci ? rencana : null;
  const plan = kini?.plan;
  const jumlah = plan && !plan.blocked ? plan.instant + plan.copy : paths.length;
  const alasan = berubah
    ? "Daftar berubah. Tutup dialog ini dan periksa daftarnya dulu"
    : (alasanLayar ??
      (salahNama !== null && tujuan.jenis === "baru" && (tujuan.induk !== null || tujuan.nama !== null)
        ? salahNama
        : !dest
          ? tujuan.jenis === "baru" ? "Pilih folder induk dulu" : "Pilih folder tujuan dulu"
          : !kini
            ? "Menghitung rencana…"
            : (kini.galat ??
              plan!.blocked ??
              (jumlah === 0
                ? "Semua item sudah ada di folder tujuan"
                : plan!.copy > 0 && plan!.space_ok === false
                  ? "Ruang di drive tujuan tidak cukup"
                  : plan!.copy > 0 && plan!.space_ok === null
                    ? "Ruang kosong tujuan tidak bisa diukur, jadi pemindahan antar drive tidak dimulai"
                    : null))));
  const ruang = !plan || plan.blocked ? "Tidak tersedia" : plan.copy === 0 ? "Tidak perlu, drive sama" : plan.space_ok === null ? "Tidak diketahui" : plan.space_ok ? "Cukup" : "Tidak cukup";
  const sudahAda = plan && !plan.blocked ? paths.length - jumlah : 0;

  async function pilihFolder(untuk: "induk" | "path") {
    try {
      const p = await api.pickFolder({ judul: untuk === "induk" ? "Pilih folder induk" : "Pilih folder tujuan" });
      if (p) useRapikan.getState().setTujuan({ [untuk]: p });
    } catch (e) {
      useApp.getState().pushToast({ tone: "error", message: toAppError(e).pesan });
    }
  }

  return (
    <div className="flex flex-col gap-3">
      <h2 id={judul} className="text-panel font-semibold text-text">Pindahkan {formatCount(paths.length)} item</h2>
      <div role="radiogroup" aria-label="Tujuan" className="flex gap-4">
        <Radio name={grupTujuan} value="baru" checked={tujuan.jenis === "baru"} onChange={() => useRapikan.getState().setTujuan({ jenis: "baru" })} label="Folder baru" />
        <Radio name={grupTujuan} value="ada" checked={tujuan.jenis === "ada"} onChange={() => useRapikan.getState().setTujuan({ jenis: "ada" })} label="Folder yang sudah ada" />
      </div>
      {tujuan.jenis === "baru" ? (
        <div className="flex flex-col gap-2">
          <label className="flex flex-col gap-1 text-small text-sec">
            Nama folder baru
            <input
              type="text"
              value={nama}
              autoComplete="off"
              spellCheck={false}
              aria-invalid={salahNama !== null}
              aria-describedby={idAlasan}
              onChange={(e) => {
                mengetik.current = true;
                useRapikan.getState().setTujuan({ nama: e.target.value });
              }}
              className="h-9 rounded-control border border-line bg-card px-3 text-body text-text"
            />
          </label>
          <div className="flex items-center gap-2">
            <p className="min-w-0 flex-1 text-small text-sec">
              Di dalam: {tujuan.induk ? <span className="text-text"><TeksPath teks={tujuan.induk} /></span> : "belum dipilih"}
            </p>
            <Button size="sm" icon={FolderOpen} aria-label="Pilih folder induk" onClick={() => void pilihFolder("induk")}>Pilih…</Button>
          </div>
        </div>
      ) : (
        <div className="flex items-center gap-2">
          <p className="min-w-0 flex-1 text-small text-sec">
            {tujuan.path ? <span className="text-text"><TeksPath teks={tujuan.path} /></span> : "Folder tujuan belum dipilih"}
          </p>
          <Button size="sm" icon={FolderOpen} aria-label="Pilih folder tujuan" onClick={() => void pilihFolder("path")}>Pilih…</Button>
        </div>
      )}
      {terakhir.length > 0 ? (
        <div>
          <p className="text-small text-sec">Terakhir dipakai</p>
          <ul className="mt-1">
            {terakhir.map((p) => (
              <li key={p}>
                <button type="button" onClick={() => useRapikan.getState().setTujuan({ jenis: "ada", path: p })} className="w-full rounded-control px-2 py-1 text-left text-small text-text hover:bg-raised">
                  <TeksPath teks={p} />
                </button>
              </li>
            ))}
          </ul>
        </div>
      ) : null}
      <dl className="grid grid-cols-[auto_minmax(0,1fr)_auto_minmax(0,1fr)] gap-x-3 gap-y-1 border-t border-line pt-3 text-small">
        <dt className="text-sec">Ukuran</dt>
        <dd className="text-text"><Num>{formatBytes(bytes)}</Num></dd>
        <dt className="text-sec">Instan</dt>
        <dd className="text-text">{plan && !plan.blocked ? <><Num>{formatCount(plan.instant)}</Num> item</> : "Tidak tersedia"}</dd>
        <dt className="text-sec">Disalin</dt>
        <dd className="text-text">
          {plan && !plan.blocked ? <><Num>{formatCount(plan.copy)}</Num> item{plan.copy > 0 ? <> (<Num>{formatBytes(plan.copy_bytes)}</Num>)</> : null}</> : "Tidak tersedia"}
        </dd>
        {plan && plan.copy > 0 ? (
          <>
            <dt className="text-sec">Waktu</dt>
            <dd className="text-text">{lama(plan.est_secs)} (perkiraan)</dd>
          </>
        ) : null}
        <dt className="text-sec">Ruang di tujuan</dt>
        <dd className="text-text">{ruang}</dd>
      </dl>
      <p className="text-small text-sec">
        Nama yang sama tidak ditimpa, yang baru diberi akhiran (2). Bisa diurungkan dari Riwayat.
        {sudahAda > 0 ? <> <Num>{formatCount(sudahAda)}</Num> item sudah ada di tujuan dan dibiarkan.</> : null}
      </p>
      {galatPindah ? <p role="alert" className="text-small font-semibold text-text">{galatPindah.pesan}</p> : null}
      {/* Sebab dan tombol menempel di bawah supaya tetap terlihat saat dialog harus digulir. */}
      <div className="sticky -bottom-6 -mx-6 -mt-2 -mb-6 flex flex-col gap-2 border-t border-line bg-card px-6 pt-2 pb-6">
        <p id={idAlasan} role="status" className="min-h-5 text-small text-text">{alasan}</p>
        <div className="flex justify-end gap-2">
        <Button keycap="Esc" aria-label="Batal" onClick={() => useRapikan.getState().tutupDialog()}>Batal</Button>
        <Button kind="primary" icon={FolderInput} disabled={alasan !== null || !dest} onClick={() => void useRapikan.getState().pindahkan(dibuka, dest!)}>
          Pindahkan {formatCount(jumlah)} item
        </Button>
        </div>
      </div>
    </div>
  );
}

function Progres({ judul }: { judul: string }) {
  const pindah = useRapikan((s) => s.pindah)!;
  return (
    <div className="flex flex-col gap-3">
      <h2 id={judul} className="text-panel font-semibold text-text">Memindahkan item</h2>
      <p role="status" className="text-body text-text">
        <Num>{formatCount(pindah.selesai)}</Num> dari <Num>{formatCount(pindah.total)}</Num> item
      </p>
      <Meter value={pindah.total > 0 ? pindah.selesai / pindah.total : null} label="Pemindahan" />
      <div className="flex justify-end">
        <Button onClick={() => useRapikan.getState().batalPindah()}>Batalkan</Button>
      </div>
    </div>
  );
}

function Ringkasan({ r, judul }: { r: OpReport; judul: string }) {
  const berhasil = r.done.filter((d) => d.ok);
  const batal = r.skipped.filter((s) => s.pesan === "Dibatalkan").length;
  const gagal = [
    ...r.done.filter((d) => !d.ok).map((d) => ({ path: d.from, pesan: d.error ?? "Gagal dipindahkan" })),
    ...r.skipped.filter((s) => s.pesan !== "Dibatalkan"),
  ];
  const berakhiran = berhasil.filter((d) => d.to !== null && namaDanFolder(d.to).nama !== namaDanFolder(d.from).nama).length;
  return (
    <div className="flex flex-col gap-3">
      <h2 id={judul} className="text-panel font-semibold text-text">{r.dibatalkan ? "Pemindahan dibatalkan" : "Pemindahan selesai"}</h2>
      <div role="status" className="flex flex-col gap-1 text-body text-text">
        <p>
          <Num>{formatCount(berhasil.length)}</Num> item dipindahkan
          {berhasil.length > 0 ? <> (<Num>{formatBytes(r.bytes)}</Num>)</> : null}
        </p>
        {gagal.length > 0 ? <p><Num>{formatCount(gagal.length)}</Num> item tidak dipindahkan</p> : null}
        {batal > 0 ? <p><Num>{formatCount(batal)}</Num> item belum sempat dipindahkan</p> : null}
        {berakhiran > 0 ? <p><Num>{formatCount(berakhiran)}</Num> item diberi akhiran karena namanya sudah ada</p> : null}
      </div>
      {gagal.length > 0 ? (
        <ul aria-label="Tidak dipindahkan" tabIndex={0} className="max-h-48 overflow-auto rounded-control border border-line p-2 text-small">
          {gagal.slice(0, MAKS_DAFTAR).map((g, i) => (
            <li key={i} className="py-1">
              <span className="text-text"><TeksPath teks={g.path} /></span>
              <span className="block text-sec">{g.pesan}</span>
            </li>
          ))}
          {gagal.length > MAKS_DAFTAR ? <li className="py-1 text-sec">dan <Num>{formatCount(gagal.length - MAKS_DAFTAR)}</Num> lainnya</li> : null}
        </ul>
      ) : null}
      {r.journal_error ? <p role="alert" className="text-small font-semibold text-text">{r.journal_error}</p> : null}
      {r.perlu_pindai_ulang.length > 0 ? <p className="text-small text-sec">Pindai ulang {r.perlu_pindai_ulang.join(", ")} supaya angkanya benar lagi.</p> : null}
      <div className="flex justify-end gap-2">
        {berhasil.length > 0 ? <Button onClick={() => void useRapikan.getState().urungkan(r.op_id)}>Urungkan</Button> : null}
        <Button kind="primary" onClick={() => useRapikan.getState().tutupDialog()}>Selesai</Button>
      </div>
    </div>
  );
}

export function MoveDialog({ paths, bytes }: { paths: string[]; bytes: number }) {
  const buka = useRapikan((s) => s.dialog !== null);
  const sedang = useRapikan((s) => s.pindah !== null);
  const laporan = useRapikan((s) => s.laporan);
  const judul = useId();
  return (
    <Dialog open={buka} labelledBy={judul} dismissible={!sedang} onClose={() => useRapikan.getState().tutupDialog()}>
      {sedang ? <Progres judul={judul} /> : laporan ? <Ringkasan r={laporan} judul={judul} /> : <Isian paths={paths} bytes={bytes} judul={judul} />}
    </Dialog>
  );
}
