import { useApp } from "../lib/store";
import { NA } from "../lib/format";
import { Notice } from "./Notice";

/**
 * Pemberitahuan tetap bila Riwayat tidak tersedia (R-33): setiap pindah, hapus, dan karantina ditolak karena
 * riwayat harus ditulis lebih dulu. Tanpa tombol tutup; hilang sendiri begitu status pulih.
 */
export function StatusNotice() {
  const status = useApp((s) => s.status);
  const galat = useApp((s) => s.statusError);
  if (status && !status.riwayat_tersedia) {
    return (
      <Notice tone="peringatan" title="Riwayat tidak tersedia">
        Pindah, hapus, karantina, dan urungkan ditolak sampai Riwayat bisa ditulis lagi, karena setiap operasi dicatat dulu sebelum berjalan.{" "}
        {status.riwayat_pesan?.trim() || `Alasan ${NA.toLowerCase()}.`}
      </Notice>
    );
  }
  if (galat) {
    return (
      <Notice tone="galat" title="Status aplikasi tidak terbaca">
        {status ? "Lega tidak bisa memperbarui status Riwayat, jadi keadaan terakhir yang terlihat mungkin sudah berubah." : "Lega tidak bisa memastikan Riwayat siap, jadi operasi berkas mungkin ditolak."} {galat.pesan}
      </Notice>
    );
  }
  return null;
}
