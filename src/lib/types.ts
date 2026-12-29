/** Tipe kontrak backend (Tauri). Disalin dari "KONTRAK FINAL" Tugas 14; kode Rust di `src-tauri/src` yang berlaku. */

export type AppError = { kode: string; pesan: string };
export type Id = { id: number };

/** query_failed = true: size dan items (0) tidak bisa dipercaya, tampilkan "Tidak tersedia". max_bytes null = drive tanpa Recycle Bin. */
export type RecycleInfo = { supported: boolean; size: number; items: number; max_bytes: number | null; nuke_on_delete: boolean; query_failed: boolean };
export type DriveStatus = "siap" | "memeriksa" | "tidak_tersedia";
export type DriveDto = {
  root: string; // "D:\"
  status: DriveStatus; // memeriksa = belum menjawab; tidak_tersedia = macet / tak terbaca
  label: string | null;
  kind: "Lokal" | "Removable" | "Jaringan" | "Lainnya" | null;
  fs: string | null;
  total: number | null;
  free: number | null;
  recycle: RecycleInfo | null; // semua null bila status != "siap"
  /** Identitas media terpasang; dikirim balik saat mengosongkan Recycle Bin (R-31a). */
  volume: string | null;
};
export type ScanInfo = { root: string; files: number; bytes: number; perlu_pindai_ulang: boolean; terluar: boolean; tidak_terbaca: number; waktu: number; /** Versi pohon root ini; berubah tiap hasilnya diganti. */ versi: number };
export type Category = "app" | "doc" | "media" | "arsip" | "kode" | "lainnya";
export type Child = {
  id: number | null; name: string; is_dir: boolean; size: number; files: number; mtime: number | null; category: Category;
  share: number; other_count: number; link: boolean; unreadable: boolean; protected: boolean;
  /** Terbaca sebagian: ukurannya hanya mencakup bagian yang terbaca (R-4). */
  tidak_lengkap: boolean;
  /** Sebab `unreadable`. */
  alasan: string | null;
  /** Posisi di tabel menurut urutan yang diminta; null untuk "Lainnya". */
  indeks: number | null;
};
export type SortKey = "size" | "name" | "files" | "mtime";
export type ChildrenView = {
  root: string; crumbs: [number, string][]; node: number; total: number; unreadable: number; node_unreadable: boolean;
  sebab_tak_terbaca: string | null;
  /** `node` hanya berlaku bersama versi ini. */
  versi: number;
  /** Petak treemap: anak >= 0,5% menurut ukuran, lalu "Lainnya". */
  peta: Child[];
  /** Satu halaman tabel berisi semua anak, mulai dari `offset`. */
  items: Child[]; offset: number; items_total: number;
  /** Posisi nama yang diminta lewat `pilih`, bila masih ada. */
  pilih: number | null;
};
/** `items` paling banyak 1000; `total` = jumlah sebenarnya. */
export type UnreadableList = { total: number; items: { path: string; reason: string }[] };
export type BigKind = "video" | "arsip" | "imagedisk" | "installer" | "gambar" | "dokumen" | "teks" | "audio" | "lainnya";
export type BigFile = { root: string; id: number; path: string; size: number; kind: BigKind; mtime: number | null; protected: boolean };
export type TopFiles = { total: number; items: BigFile[] };
export type DupFile = { path: string; size: number; mtime: number | null; created: number | null; protected: boolean };
export type DupGroup = {
  id: string; size: number; savings: number; files_total: number; files: DupFile[];
  keep: { terlama: string; terbaru: string; path_terpendek: string };
};
/** `id` dan `dijeda` menyebut pekerjaan yang berjalan, untuk mengikutinya lagi sesudah halaman dimuat ulang. */
export type DupPage = { total: number; total_savings: number; berjalan: boolean; id: number | null; dijeda: boolean; groups: DupGroup[] };
export type SearchOpts = { fuzzy: boolean; archives: boolean; drives: string[] | null; kind: "semua" | "file" | "folder" };
export type Hit = {
  root: string; id: number; path: string; is_dir: boolean; size: number; group: "nama" | "mirip" | "arsip";
  score: number; archive_hits: number; archive_note: string | null; relevant: boolean; protected: boolean;
  /** Folder yang isinya tidak bisa dibaca, dan ukuran yang hanya mencakup bagian terbaca (R-4). */
  unreadable: boolean; tidak_lengkap: boolean;
};
/** `hasil` sama untuk halaman dari satu pencarian; berbeda berarti daftarnya dihitung ulang. */
export type SearchResult = { id: number; hasil: number; total: number; per_kelompok: { nama: number; mirip: number; arsip: number }; offset: number; hits: Hit[] };
export type Dest = { jenis: "ada"; path: string } | { jenis: "baru"; induk: string; nama: string };
export type MovePlan = { dest_dir: string; instant: number; copy: number; copy_bytes: number; est_secs: number; space_ok: boolean | null; blocked: string | null; dest_exists: boolean };
export type OpItem = { from: string; to: string | null; size: number; ok: boolean; error: string | null; dipulihkan: string | null };
export type SkipKode = "hilang" | "berubah" | "terlindungi" | "dipakai" | "terlalu_besar" | "gagal";
export type Skip = { path: string; kode: SkipKode; pesan: string };
export type OpReport = {
  op_id: number; done: OpItem[]; skipped: Skip[]; bytes: number; renamed: { asal: string; pulih: string }[];
  journal_error: string | null; dibatalkan: boolean;
  perlu_pindai_ulang: string[]; // root pindaian yang angkanya tak lagi bisa dipercaya: tawarkan "Pindai ulang"
  pohon_dibuang: string[]; // root pindaian bersarang yang isinya hilang seluruhnya
};
export type Freed = { freed: number | null; bytes: number | null; peringatan: string | null };
export type HistoryKind = "recycle" | "karantina" | "pindah";
export type HistoryStatus = "berjalan" | "selesai" | "tidak_selesai" | "diurungkan" | "tidak_bisa_diurungkan";
/** sampel: paling banyak 5 item pertama; sisanya lewat history_items. Untuk jenis "recycle", OpItem.to adalah id Recycle Bin, bukan path. */
export type HistoryRow = {
  id: number; time: number; jenis: HistoryKind; tujuan: string | null; status: HistoryStatus; alasan: string | null; size: number;
  item_total: number; item_ok: number; bisa_diurungkan: boolean; bisa_dikosongkan: boolean; sampel: OpItem[];
};
/** Item yang akan terkena bila entri Riwayat dikosongkan atau diurungkan sekarang (`operation_contents`). */
export type IsiOperasi = {
  jumlah: number;
  bytes: number;
  /** Karantina: file dan tautan yang benar-benar ada di disk. */
  berkas: number;
  sampel: OpItem[];
  sidik: string;
  /** Tidak ikut terhitung dan tidak akan dihapus. */
  tak_terbaca: string[];
  ditambah: number;
  hilang: number;
  ubah_di: string | null;
  ukuran_beda: boolean;
};
export type Exif = { width: number | null; height: number | null; taken: string | null; camera: string | null };
export type Listing = {
  status: "Ok" | "TerlaluBesar" | "Terkunci" | "Rusak" | "TidakDidukung" | "HanyaOnline" | "TidakBisaDibuka";
  entries: { path: string; size: number; is_dir: boolean }[];
  total: number;
};
export type InlineJenis = "gambar" | "pdf" | "video" | "audio";
export type PreviewInline = { kind: "Inline"; jenis: InlineJenis; mime: string; data: string; exif: Exif | null };
export type Preview =
  | { kind: "Gambar"; path: string; exif: Exif | null }
  | { kind: "Teks"; content: string; truncated: boolean; hits: number; ranges: [number, number][] }
  | { kind: "Docx"; paragraphs: string[]; hits: number; ranges: [number, number][][]; truncated: boolean }
  | { kind: "Sheet"; rows: string[][]; truncated: boolean }
  | { kind: "Pdf"; path: string }
  | { kind: "Media"; path: string }
  | { kind: "Arsip"; listing: Listing; truncated: boolean }
  | PreviewInline
  | { kind: "Thumbnail"; png: string }
  | { kind: "Meta"; note: string }; // foto/PDF > 32 MB juga datang sebagai Meta (tampilkan note)
export type PreviewResult = { preview: Preview; ukuran: number; mtime: number | null; jenis: string };
export type Status = { versi: string; riwayat_tersedia: boolean; riwayat_pesan: string | null };

/** Payload event backend. */
export type Events = {
  "scan://progress": { id: number; files: number; bytes: number; current: string; elapsed_ms: number };
  "scan://done": { id: number; ok: boolean; dibatalkan: boolean; pesan: string | null; root: string; files: number | null; bytes: number | null };
  "dupes://progress": { id: number; done: number; total: number; skipped: number; files_done: number; files_total: number; fraction: number };
  "dupes://group": { id: number; group: DupGroup };
  "dupes://done": { id: number; ok: boolean; dibatalkan: boolean; basi: boolean; groups: number; skipped: number | null; pesan: string | null };
  "archive://progress": { id: number; selesai: number; total: number };
  "archive://hit": { id: number; hits: Hit[] };
  "archive://done": { id: number; ok: boolean; dibatalkan: boolean; tidak_lengkap: boolean; total: number; pesan: string | null };
  /** `selesai` dan `total` dalam byte; `item_*` menghitung item. */
  "move://progress": { selesai: number; total: number; item_selesai: number; item_total: number };
  "drives://changed": DriveDto[];
};
