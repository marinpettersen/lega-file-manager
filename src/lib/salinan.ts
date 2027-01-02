/** Peringatan sebelum menghapus folder atau file di luar layar Duplikat: apakah semua salinan sebuah grup ikut? */
import { useDup } from "./dupes";
import { formatCount } from "./format";

/**
 * Hanya bicara bila pencarian duplikat yang masih berlaku tahu seluruh salinan grupnya. Tanpa itu diam: Lega tidak
 * mengaku tahu yang tidak diketahuinya.
 */
export function peringatanSalinan(paths: readonly string[]): string[] {
  const d = useDup.getState();
  if ((d.fasa !== "selesai" && d.fasa !== "berjalan") || d.menyelaraskan || d.galatSelaras !== null) return [];
  const dipilih = new Set(paths.map((p) => p.replace(/\\+$/, "").toLowerCase()));
  const tercakup = (path: string) => {
    const kecil = path.toLowerCase();
    if (dipilih.has(kecil)) return true;
    for (let i = kecil.lastIndexOf("\\"); i > 0; i = kecil.lastIndexOf("\\", i - 1)) if (dipilih.has(kecil.slice(0, i))) return true;
    return false;
  };
  let n = 0;
  for (const g of d.grup.values()) if (g.files.length === g.files_total && g.files.every((f) => tercakup(f.path))) n++;
  return n > 0 ? [`Semua salinan yang diketahui dari ${formatCount(n)} grup duplikat ikut terhapus, jadi tidak ada salinan yang tersisa.`] : [];
}
