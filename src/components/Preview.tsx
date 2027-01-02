/**
 * Pratinjau satu file atau satu entri arsip (R-36, R-37). Dipakai layar Duplikat dan, nanti, Rapikan.
 *
 * - Teks, paragraf, sel, dan nama entri selalu dirender sebagai teks, tidak pernah sebagai HTML.
 * - Paling banyak dua permintaan pratinjau dan dua foto didekode sekaligus; yang belum mendapat giliran dan sudah
 *   dilepas tidak pernah diminta. Permintaan yang lama memberi keterangan dan melepas gilirannya.
 * - Jawaban hanya ditampilkan untuk file yang memintanya.
 */
import { useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { useVirtualizer } from "@tanstack/react-virtual";
import { File, Folder, RotateCw } from "lucide-react";
import { api, fileSrc, inlineToBlobUrl, toAppError } from "../lib/api";
import { rentangCocok } from "../lib/cocok";
import { cx } from "../lib/cx";
import { formatBytes, formatCount, formatWaktu, midTruncate } from "../lib/format";
import { ROW } from "../lib/layout";
import { namaDanFolder } from "../lib/path";
import type { Listing, Preview as Isi, PreviewInline, PreviewResult } from "../lib/types";
import { Button } from "./Button";
import { Num } from "./Num";
import { Spinner } from "./Spinner";
import { Sorot, TextContent } from "./TextContent";

/** Sesudah ini permintaan dianggap lambat: diberi keterangan dan gilirannya diberikan ke yang lain. */
const LAMBAT_MS = 8000;

function antrian(maks: number) {
  let aktif = 0;
  let tunggu: (() => void)[] = [];
  const jalankan = () => {
    while (aktif < maks && tunggu.length > 0) {
      aktif++;
      tunggu.shift()!();
    }
  };
  return {
    /** `mulai` dipanggil saat mendapat giliran. Pelepas yang dikembalikan aman dipanggil berulang. */
    minta(mulai: () => void): () => void {
      let jalan = false;
      let lepas = false;
      const tugas = () => {
        jalan = true;
        mulai();
      };
      tunggu.push(tugas);
      jalankan();
      return () => {
        if (lepas) return;
        lepas = true;
        if (jalan) aktif--;
        else tunggu = tunggu.filter((t) => t !== tugas);
        jalankan();
      };
    },
    kosongkan() {
      aktif = 0;
      tunggu = [];
    },
  };
}

const antrePermintaan = antrian(2);
const antreFoto = antrian(2);

/** Hanya untuk test. */
export function resetPratinjau(): void {
  antrePermintaan.kosongkan();
  antreFoto.kosongkan();
}

/** `kartu` untuk kisi salinan, `penuh` untuk panel, `besar` untuk "Bandingkan besar" (R-18). */
export type ModePratinjau = "kartu" | "penuh" | "besar";
/** Sisi terpanjang kanvas: foto 30 MB tidak disimpan penuh di memori untuk kartu kecil. */
const SISI: Record<ModePratinjau, number> = { kartu: 512, penuh: 1024, besar: 2560 };

export interface PreviewProps {
  /** File di hasil pindaian (atau arsipnya, bila `entry` diisi). */
  path: string;
  /** Kata kunci yang disorot di teks dan dokumen. */
  kw?: string | null;
  /** Nama entri di dalam arsip `path`. */
  entry?: string | null;
  mode?: ModePratinjau;
  /** Jawaban yang diterima, mis. untuk menampilkan EXIF di luar pratinjau. */
  onHasil?: (r: PreviewResult) => void;
  /** Permintaan pratinjau gagal, mis. untuk mencoba salinan lain yang isinya sama. */
  onGalat?: () => void;
  /** Bila diisi, entri file di daftar arsip bisa dipilih. */
  onPilihEntri?: (entry: string) => void;
  className?: string;
}

type Status = { kunci: string; hasil?: PreviewResult; galat?: string; lambat?: boolean };

export function Preview({ path, kw, entry, mode = "penuh", onHasil, onGalat, onPilihEntri, className }: PreviewProps) {
  const [ulang, setUlang] = useState(0);
  const kunci = JSON.stringify([path, entry ?? null, kw ?? null, ulang]);
  const [status, setStatus] = useState<Status>({ kunci });
  const terima = useRef(onHasil);
  terima.current = onHasil;
  const tolak = useRef(onGalat);
  tolak.current = onGalat;

  useEffect(() => {
    let hidup = true;
    let dimulai = false;
    let pewaktu: ReturnType<typeof setTimeout> | undefined;
    const lepas = antrePermintaan.minta(() => {
      dimulai = true;
      pewaktu = setTimeout(() => {
        if (hidup) setStatus({ kunci, lambat: true });
        lepas();
      }, LAMBAT_MS);
      // Giliran bisa datang serentak di dalam `minta`, sebelum `lepas` ada.
      void Promise.resolve()
        .then(() => api.preview({ path, ...(kw ? { kw } : null), ...(entry ? { entry } : null) }))
        .then(
          (hasil) => {
            if (!hidup) return;
            setStatus({ kunci, hasil });
            terima.current?.(hasil);
          },
          (e) => {
            if (!hidup) return;
            setStatus({ kunci, galat: toAppError(e).pesan });
            tolak.current?.();
          },
        )
        .finally(() => {
          clearTimeout(pewaktu);
          lepas();
        });
    });
    return () => {
      hidup = false;
      clearTimeout(pewaktu);
      // Yang sudah berjalan memegang gilirannya sampai selesai (atau dianggap lambat), supaya backend tidak ditumpuk.
      if (dimulai) setTimeout(lepas, LAMBAT_MS);
      else lepas();
    };
  }, [kunci, path, kw, entry]);

  const kini = status.kunci === kunci ? status : { kunci };
  let isi: ReactNode;
  if (kini.hasil) isi = <IsiPratinjau key={kunci} r={kini.hasil} path={path} kw={kw} entry={entry} mode={mode} onPilihEntri={onPilihEntri} />;
  else if (kini.galat) {
    isi = mode === "kartu" ? (
      <div className="flex h-full flex-col items-center justify-center" title={kini.galat}>
        <span role="alert" className="sr-only">{kini.galat}</span>
        <button type="button" aria-label="Coba lagi" title={`Coba lagi. ${kini.galat}`} onClick={() => setUlang((n) => n + 1)} className="rounded-control p-2 text-sec hover:text-text">
          <RotateCw aria-hidden="true" size={16} />
        </button>
      </div>
    ) : (
      <Catatan>
        <span role="alert">{kini.galat}</span>
        <Button size="sm" onClick={() => setUlang((n) => n + 1)}>Coba lagi</Button>
      </Catatan>
    );
  } else {
    isi = (
      <Catatan>
        <Spinner />
        <span role="status">{kini.lambat ? "Pratinjau belum selesai dibuat. Anda tetap bisa memakai layar ini." : "Memuat pratinjau…"}</span>
      </Catatan>
    );
  }
  return <div className={cx("flex min-h-0 min-w-0 flex-col", className)}>{isi}</div>;
}

function Catatan({ children }: { children: ReactNode }) {
  return <div className="flex h-full min-h-20 flex-col items-center justify-center gap-2 p-3 text-center text-small text-sec">{children}</div>;
}

const NAMA_JENIS: Record<string, string> = {
  video: "Video", arsip: "Arsip", imagedisk: "Image disk", installer: "Installer", gambar: "Gambar",
  dokumen: "Dokumen", teks: "Teks", audio: "Audio", lainnya: "Lainnya",
};

function IsiPratinjau({ r, path, kw, entry, mode, onPilihEntri }: { r: PreviewResult; path: string; kw?: string | null; entry?: string | null; mode: ModePratinjau; onPilihEntri?: (e: string) => void }) {
  const p: Isi = r.preview;
  const nama = entry ? entry.slice(entry.lastIndexOf("/") + 1) : namaDanFolder(path).nama;
  switch (p.kind) {
    case "Gambar":
      return <Foto src={fileSrc(p.path)} nama={nama} mode={mode} />;
    case "Pdf":
      return <Dokumen src={fileSrc(p.path)} nama={nama} />;
    case "Media":
      return <Media src={fileSrc(p.path)} nama={nama} video={/\.(mp4|webm)$/i.test(p.path)} />;
    case "Inline":
      return <DalamArsip isi={p} nama={nama} mode={mode} />;
    case "Teks":
      return (
        <Berketerangan kata={p.hits} dipotong={p.truncated ? "Hanya bagian awal yang ditampilkan." : null}>
          <TextContent label={`Isi ${nama}`} teks={p.content} ranges={p.ranges} />
        </Berketerangan>
      );
    case "Docx":
      return (
        <Berketerangan kata={p.hits} dipotong={p.truncated ? "Hanya bagian awal yang ditampilkan." : null}>
          <div className="min-h-0 flex-1 overflow-auto p-3 text-small text-text" tabIndex={0} aria-label={`Isi ${nama}`}>
            {p.paragraphs.map((t, i) => (
              <p key={i} data-paragraf className="mb-2 break-words">
                <Sorot teks={t} ranges={p.ranges[i] ?? []} />
              </p>
            ))}
          </div>
        </Berketerangan>
      );
    case "Sheet":
      return (
        <Berketerangan dipotong={p.truncated ? "Hanya sebagian baris yang ditampilkan." : null}>
          <div className="min-h-0 flex-1 overflow-auto p-3" tabIndex={0} aria-label={`Isi ${nama}`}>
            <table className="border-collapse text-meta text-text">
              <tbody>
                {p.rows.map((baris, i) => (
                  <tr key={i}>
                    {baris.map((sel, k) => (
                      <td key={k} className="max-w-[240px] truncate border border-line px-2 py-1">{sel}</td>
                    ))}
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        </Berketerangan>
      );
    case "Arsip":
      return <Arsip listing={p.listing} dipotong={p.truncated} kw={kw} onPilih={onPilihEntri} />;
    case "Thumbnail":
      return <img src={`data:image/png;base64,${p.png}`} alt={`Gambar kecil ${nama}`} className="min-h-0 w-full flex-1 object-contain p-2" />;
    case "Meta":
      return (
        <Catatan>
          <File aria-hidden="true" size={24} />
          <p className="text-text">{p.note}</p>
          <dl className="grid grid-cols-[auto_auto] gap-x-3 text-left text-meta">
            <dt>Ukuran</dt>
            <dd><Num>{formatBytes(r.ukuran)}</Num></dd>
            <dt>Jenis</dt>
            <dd>{NAMA_JENIS[r.jenis] ?? "Lainnya"}</dd>
            <dt>Diubah</dt>
            <dd><Num>{formatWaktu(r.mtime)}</Num></dd>
          </dl>
        </Catatan>
      );
  }
}

function Berketerangan({ kata = 0, dipotong, children }: { kata?: number; dipotong: string | null; children: ReactNode }) {
  return (
    <div className="flex h-full min-h-0 flex-col">
      {kata > 0 ? <p className="px-3 pt-2 text-meta text-sec"><Num>{formatCount(kata)}</Num> kemunculan kata kunci</p> : null}
      {children}
      {dipotong ? <p className="px-3 pb-2 text-meta text-sec">{dipotong}</p> : null}
    </div>
  );
}

/**
 * Foto diperkecil ke kanvas lalu elemen `<img>` aslinya dibuang, jadi yang tinggal di memori hanya ukuran tampilnya.
 * Skema `lega` tanpa CORS: kanvasnya "tercemar", yang tidak masalah karena pikselnya tidak pernah dibaca.
 */
function Foto({ src, nama, mode }: { src: string; nama: string; mode: ModePratinjau }) {
  const kanvas = useRef<HTMLCanvasElement>(null);
  const lepas = useRef<() => void>(() => {});
  const [giliran, setGiliran] = useState(false);
  const [keadaan, setKeadaan] = useState<"muat" | "kanvas" | "asli" | "gagal">("muat");

  useEffect(() => {
    lepas.current = antreFoto.minta(() => setGiliran(true));
    return () => lepas.current();
  }, []);

  function gambar(img: HTMLImageElement) {
    const k = kanvas.current;
    const skala = Math.min(1, SISI[mode] / Math.max(img.naturalWidth, img.naturalHeight, 1));
    const ctx = k?.getContext("2d");
    if (k && ctx && img.naturalWidth > 0) {
      k.width = Math.max(1, Math.round(img.naturalWidth * skala));
      k.height = Math.max(1, Math.round(img.naturalHeight * skala));
      ctx.drawImage(img, 0, 0, k.width, k.height);
      setKeadaan("kanvas");
    } else setKeadaan("asli");
    lepas.current();
  }

  if (keadaan === "gagal") return <Catatan>Gambar tidak bisa dimuat. File mungkin rusak, terlalu besar, atau sedang dipakai.</Catatan>;
  return (
    <div className={cx("relative flex h-full w-full items-center justify-center", mode !== "kartu" && "min-h-20")}>
      <canvas ref={kanvas} role="img" aria-label={`Foto ${nama}`} className={keadaan === "kanvas" ? "h-full w-full object-contain" : "hidden"} />
      {giliran && keadaan !== "kanvas" ? (
        <img
          src={src}
          alt={`Foto ${nama}`}
          decoding="async"
          className={keadaan === "asli" ? "h-full w-full object-contain" : "hidden"}
          onLoad={(e) => keadaan === "muat" && gambar(e.currentTarget)}
          onError={() => {
            setKeadaan("gagal");
            lepas.current();
          }}
        />
      ) : null}
      {keadaan === "muat" ? <Spinner /> : null}
    </div>
  );
}

function Dokumen({ src, nama }: { src: string; nama: string }) {
  return (
    <div className="flex h-full min-h-0 flex-col">
      <iframe src={src} title={`Pratinjau PDF ${nama}`} className="min-h-60 w-full flex-1 border-0" />
      <p className="px-3 py-1 text-meta text-sec">Bila PDF tidak tampil, buka lewat tombol Buka.</p>
    </div>
  );
}

function Media({ src, nama, video }: { src: string; nama: string; video: boolean }) {
  const ref = useRef<HTMLVideoElement & HTMLAudioElement>(null);
  const [gagal, setGagal] = useState(false);
  // `src` dipasang dan dicabut di sini supaya pemutaran dan unduhannya benar-benar berhenti saat ditinggalkan.
  useEffect(() => {
    const el = ref.current;
    if (!el) return;
    el.src = src;
    return () => {
      el.pause();
      el.removeAttribute("src");
      el.load();
    };
  }, [src]);
  if (gagal) return <Catatan>{video ? "Video" : "Audio"} tidak bisa diputar di sini. Coba tombol Buka.</Catatan>;
  const props = { ref, controls: true, preload: "metadata", "aria-label": `Pemutar ${nama}`, onError: () => setGagal(true) } as const;
  return video ? <video {...props} className="h-full min-h-0 w-full" /> : <audio {...props} className="w-full p-3" />;
}

function DalamArsip({ isi, nama, mode }: { isi: PreviewInline; nama: string; mode: ModePratinjau }) {
  const [url, setUrl] = useState<string | null>(null);
  const [galat, setGalat] = useState(false);
  useEffect(() => {
    let blob;
    try {
      blob = inlineToBlobUrl(isi);
    } catch {
      setGalat(true);
      return;
    }
    setUrl(blob.url);
    return blob.revoke;
  }, [isi]);
  if (galat) return <Catatan>Isi entri arsip tidak bisa dibaca.</Catatan>;
  if (!url) return <Catatan><Spinner /></Catatan>;
  if (isi.jenis === "gambar") return <Foto key={url} src={url} nama={nama} mode={mode} />;
  if (isi.jenis === "pdf") return <Dokumen src={url} nama={nama} />;
  return <Media src={url} nama={nama} video={isi.jenis === "video"} />;
}

const STATUS_ARSIP: Record<Exclude<Listing["status"], "Ok">, string> = {
  TerlaluBesar: "Arsip terlalu besar untuk dibaca isinya.",
  Terkunci: "Terkunci: arsip ini meminta kata sandi.",
  Rusak: "Rusak: daftar isi arsip tidak bisa dibaca.",
  TidakDidukung: "Jenis arsip ini tidak didukung.",
  HanyaOnline: "File ini hanya tersimpan online. Unduh dulu untuk melihat isinya.",
  TidakBisaDibuka: "Tidak bisa dibuka. Mungkin sedang dipakai program lain.",
};

function Arsip({ listing, dipotong, kw, onPilih }: { listing: Listing; dipotong: boolean; kw?: string | null; onPilih?: (e: string) => void }) {
  const induk = useRef<HTMLDivElement>(null);
  // File yang cocok dengan kata kunci dinaikkan ke atas; urutan selebihnya tetap (R-37).
  const entri = useMemo(() => {
    if (!kw) return listing.entries;
    const cocok = listing.entries.filter((e) => !e.is_dir && rentangCocok(e.path, kw).length > 0);
    const atas = new Set(cocok);
    return [...cocok, ...listing.entries.filter((e) => !atas.has(e))];
  }, [listing, kw]);
  const v = useVirtualizer({ count: entri.length, getScrollElement: () => induk.current, estimateSize: () => ROW, overscan: 6 });
  if (listing.status !== "Ok") return <Catatan>{STATUS_ARSIP[listing.status]}</Catatan>;
  return (
    <div className="flex h-full min-h-0 flex-col">
      <p className="px-3 py-2 text-meta text-sec">
        <Num>{formatCount(listing.total)}</Num> item di dalam arsip
        {dipotong || listing.total > entri.length ? <>, menampilkan <Num>{formatCount(entri.length)}</Num> pertama</> : null}
      </p>
      <div ref={induk} className="min-h-40 flex-1 overflow-auto" tabIndex={0}>
        <ul aria-label="Isi arsip" className="relative" style={{ height: v.getTotalSize() }}>
          {v.getVirtualItems().map((x) => {
            const e = entri[x.index];
            const pendek = midTruncate(e.path, 56);
            const baris = (
              <>
                {e.is_dir ? <Folder aria-hidden="true" size={16} className="shrink-0 text-sec" /> : <File aria-hidden="true" size={16} className="shrink-0 text-sec" />}
                <span className="min-w-0 flex-1 truncate text-left" title={e.path}>
                  <Sorot teks={pendek} ranges={kw && !e.is_dir ? rentangCocok(pendek, kw) : []} />
                </span>
                {e.is_dir ? null : <Num className="shrink-0 text-meta text-sec">{formatBytes(e.size)}</Num>}
              </>
            );
            return (
              <li
                key={x.key}
                aria-posinset={x.index + 1}
                aria-setsize={entri.length}
                className="absolute top-0 left-0 w-full"
                style={{ height: ROW, transform: `translateY(${x.start}px)` }}
              >
                {onPilih && !e.is_dir ? (
                  <button type="button" onClick={() => onPilih(e.path)} className="flex h-full w-full items-center gap-2 px-3 text-small text-text hover:bg-raised">
                    {baris}
                  </button>
                ) : (
                  <div className="flex h-full items-center gap-2 px-3 text-small text-text">{baris}</div>
                )}
              </li>
            );
          })}
        </ul>
      </div>
    </div>
  );
}
